//! Estimate the next prize exchange from public units. This never replaces
//! an engine result. In particular a simulated attack is not a proof of a KO.
use super::super::features;
use crate::{
    cards::{Card, Condition, Effect},
    game::{Observation, Phase},
    links::Link,
    mechanics::Power,
    special, Action,
};

// Score legal active attacks, or attacks a single attachment or pivot away.
// The sampled actor can see its own legal actions. For the other seat only
// attached energy, printed costs, field powers and public counts are used.
fn attack(cards: &[Card], o: &Observation<'_>, a: usize, slot: usize, index: usize) -> f32 {
    let p = &o.boards[a];
    let q = &o.boards[1 - a];
    let u = &p.field[slot];
    let defender = &q.field[0];
    let s = cards[u.top()].stats();
    let foe = cards[defender.top()].stats();
    let m = &s.attacks[index];
    let turn = o.turn + u32::from(a != o.actor);
    let protected = defender.status.shield_until >= turn
        || defender.status.damage_shield_until >= turn
        || match q.active_powers[0] {
            Some(Power::Link(Link::PreventEx)) => s.prizes > 1,
            Some(Power::Guard) => p.active_powers[slot].is_some(),
            _ => false,
        };
    if (protected && m.effect != Effect::Pierce)
        || (slot == 0
            && (u.status.no_attack_until >= turn
                || matches!(
                    u.status.special,
                    Some(Condition::Asleep | Condition::Paralyzed)
                )))
    {
        return 0.;
    }
    let active = slot == 0 && a == o.actor;
    let info = o.attack_info.get(index).filter(|_| active);
    let need = info.map_or_else(
        || special::missing_for(cards, &u.energy, &m.cost, features::holder(cards, o, a, u)),
        |i| i.missing,
    );
    let ready = match need {
        0 if !active
            || o.actions
                .iter()
                .any(|x| matches!(x, Action::Attack{attack,..} if *attack==index)) =>
        {
            1.
        }
        0 => 0.2,
        1 if p.hand_count > 0 && (a != o.actor || !o.attached) => 0.48,
        1 => 0.18,
        _ => 0.,
    };
    let hp = o.max_hp[1 - a][0].saturating_sub(defender.damage);
    if ready == 0. || hp == 0 {
        return 0.;
    }
    let base = info
        .and_then(|quote| quote.scaled_damage)
        .unwrap_or(m.damage) as f32;
    let damage = match m.effect {
        Effect::Storm => base + 50. * 6usize.saturating_sub(q.prize_count) as f32,
        Effect::BenchScale(k) => k as f32 * p.field.len().saturating_sub(1) as f32,
        Effect::EnergyBoth => base + 30. * (defender.energy.len() + u.energy.len()) as f32,
        Effect::EnergyFoe => base + 20. * defender.energy.len() as f32,
        Effect::NeedsStadium if o.stadium.is_none() => 0.,
        _ => base,
    };
    let d = if foe.weakness == Some(s.element) && defender.status.no_weakness_until < turn {
        2. * damage
    } else if foe.resistance == Some(s.element) && m.effect != Effect::IgnoreResistance {
        (damage - foe.resistance_amount as f32).max(0.)
    } else {
        damage
    };
    let mut score = 0.09 * (d / hp as f32).min(1.);
    if d >= hp as f32 {
        score += 0.16 * foe.prizes.min(p.prize_count) as f32
            + 0.03 * defender.energy.len().min(3) as f32;
    }
    if m.effect == Effect::Spread {
        score += 0.055;
    }
    if m.effect == Effect::ItemLock && o.turn < 5 {
        score += 0.10;
    }
    ready * score
}

fn pressure(cards: &[Card], o: &Observation<'_>, a: usize) -> f32 {
    let p = &o.boards[a];
    let mut front = 0.;
    let mut backup = 0f32;
    for (i, u) in p.field.iter().enumerate() {
        let best = (0..cards[u.top()].stats().attacks.len())
            .map(|j| attack(cards, o, a, i, j))
            .fold(0., f32::max);
        if i == 0 {
            front = best;
        } else {
            backup = backup.max(best);
        }
    }
    // A backup may perform a revenge knockout even without an immediate pivot.
    let mobility = if p.retreat_cost == Some(0) {
        0.87
    } else {
        0.48
    };
    front.max(backup * mobility) + 0.36 * backup
}

pub(super) fn margin(cards: &[Card], o: &Observation<'_>, root: usize) -> f32 {
    if o.phase != Phase::Main || o.boards.iter().any(|p| p.field.is_empty()) {
        return 0.;
    }
    let a = o.actor;
    let delta = pressure(cards, o, a) - 0.66 * pressure(cards, o, 1 - a);
    if a == root {
        delta
    } else {
        -delta
    }
}

// When a rollout can take prizes now, demote exchanges that waste the attack.
// Other development moves are still allowed. Root search remains unrestricted.
pub(super) fn convert(cards: &[Card], o: &Observation<'_>, scores: &mut [f32]) {
    if o.phase != Phase::Main || o.boards.iter().any(|p| p.field.is_empty()) {
        return;
    }
    let mut best = 0f32;
    for (act, s) in o.actions.iter().zip(scores.iter_mut()) {
        if let Action::Attack { attack: i, .. } = *act {
            let value = attack(cards, o, o.actor, 0, i);
            best = best.max(value);
            *s += value * 14.;
        }
    }
    if best >= 0.24 {
        for (act, s) in o.actions.iter().zip(scores) {
            if matches!(act, Action::End | Action::Retreat { .. }) {
                *s -= 5.;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::tests::catalog, Deck, Game};

    #[test]
    fn projected_knockout_depends_on_energy_protection_and_perspective() {
        let d: Deck = [("sv6-128".to_owned(), 4), ("sve-5".to_owned(), 56)].into();
        let mut g = Game::new(catalog(), [&d; 2], 9133, 1024).unwrap();
        while g.turn() == 0 {
            let i = g
                .legal()
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(i).unwrap();
        }
        let mut o = g.observe();
        let cards = &catalog().cards;
        let a = o.actor;
        // Same public attacker and target, vary only the attack quote, available
        // action and current shield, without mutating live game state.
        o.turn = 3;
        o.actions = vec![
            Action::Attack {
                attack: 0,
                discard: vec![],
            },
            Action::End,
        ];
        o.attack_info[0].missing = 0;
        o.attack_info[0].scaled_damage = Some(200);
        let ready = attack(cards, &o, a, 0, 0);
        assert!(ready >= 0.24);
        let delta = margin(cards, &o, a);
        assert_eq!(delta, -margin(cards, &o, 1 - a));
        let mut scores = [0., 0.];
        convert(cards, &o, &mut scores);
        assert!(scores[0] > 0. && scores[1] < 0.);
        o.attack_info[0].missing = 1;
        assert!(attack(cards, &o, a, 0, 0) < ready);
        o.attack_info[0].missing = 0;
        let mut line = o.boards[1 - a].field.to_vec();
        line[0].status.shield_until = o.turn;
        o.boards[1 - a].field = &line;
        assert_eq!(attack(cards, &o, a, 0, 0), 0.);
        assert!(margin(cards, &o, a) < delta);
    }
}
