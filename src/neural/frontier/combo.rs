//! Academy lets a player prepare a known attack from hand. Never infer the
//! top card from a sampled deck, or even from the stadium_used flag alone.
use super::super::features;
use crate::{
    cards::{Attack, Card, Condition, Effect, Kind},
    game::{
        borrow::{Invocation, Selection as Borrow},
        calculation::{Resource, Rule},
        items::{program::Stage, Selection as Item},
        techniques::{
            commands::{Area, Command, Filter, Follow, Hit, Intl},
            Technique,
        },
        Observation, Pending, Phase,
    },
    mechanics::{Power, Stadium},
    special, Action,
};

const COPY: Effect = Effect::Calculated(Rule::Invoke(Invocation::TopOne));

/// Used only on the immediate next decision after selecting the donor.
pub(super) fn follow_up(cards: &[Card], o: &Observation<'_>) -> Option<usize> {
    let moves = &cards[o.boards[o.actor].field.first()?.top()]
        .stats()
        .attacks;
    o.actions
        .iter()
        .position(|a| matches!(a, Action::Attack { attack, .. } if moves[*attack].effect == COPY))
}

// Rank a conservative subset of copyable effects. Value damage only up to
// remaining HP, and prize-taking over spreading the same damage around.
fn value(cards: &[Card], o: &Observation<'_>, m: &Attack) -> usize {
    let a = o.actor;
    let p = &o.boards[a];
    let q = &o.boards[1 - a];
    let user = &p.field[0];
    let hit = |slot: usize, mut d: u16, counters: bool| {
        let target = &q.field[slot];
        let t = cards[target.top()].stats();
        let hp = o.max_hp[1 - a][slot].saturating_sub(target.damage);
        if hp == 0 {
            return 0;
        }
        if !counters && slot > 0 {
            if t.tera || (t.prizes == 1 && q.active_powers.contains(&Some(Power::Flower))) {
                return 0;
            }
        } else if slot == 0 {
            let s = target.status;
            let element = cards[user.top()].stats().element;
            if m.effect != Effect::Pierce
                && (s.shield_until >= o.turn
                    || s.damage_shield_until >= o.turn
                    || (q.active_powers[0] == Some(Power::Guard) && p.active_powers[0].is_some()))
            {
                return 0;
            }
            if t.weakness == Some(element) && s.no_weakness_until < o.turn {
                d = d.saturating_mul(2);
            } else if t.resistance == Some(element) && m.effect != Effect::IgnoreResistance {
                d = d.saturating_sub(t.resistance_amount);
            }
            if s.reduce_until >= o.turn && m.effect != Effect::Pierce {
                d = d.saturating_sub(s.reduction);
            }
        }
        usize::from(d.min(hp))
            + if d >= hp {
                200 * t.prizes.min(p.prize_count)
            } else {
                0
            }
    };
    let direct = hit(0, m.damage, false);
    match m.effect {
        Effect::Plain
        | Effect::Pierce
        | Effect::IgnoreResistance
        | Effect::NoAttack
        | Effect::NoRetreat
        | Effect::Draw(_)
        | Effect::Heal(_)
        | Effect::Reduce(_)
        | Effect::Calculated(Rule::Spend(Resource::TripleMetal, ..)) => direct,
        Effect::Discard(_) | Effect::DiscardAll => direct.saturating_sub(30),
        Effect::Process(Technique::Execute(cmd)) => match cmd {
            Command::Pay(false, Filter::Energy, _, Follow::Aim(d, n), false) => {
                let mut values: Vec<_> = (0..q.field.len()).map(|i| hit(i, d, false)).collect();
                values.sort_unstable_by(|a, b| b.cmp(a));
                values.iter().take(n).sum::<usize>().saturating_sub(40)
            }
            Command::Pay(false, Filter::Energy, _, Follow::ArcEx, false) => (1..q.field.len())
                .filter(|&i| cards[q.field[i].top()].name.ends_with("ex"))
                .map(|i| hit(i, 210, false))
                .max()
                .unwrap_or(0)
                .saturating_sub(40),
            Command::Strike(Area::Bench, Hit::Counters(n), 1, 0) => {
                direct
                    + (1..q.field.len())
                        .map(|i| hit(i, 10 * n, true))
                        .max()
                        .unwrap_or(0)
            }
            Command::International(Intl::HazardousTail)
                if direct > 0 && o.max_hp[a][0].saturating_sub(user.damage) > 70 =>
            {
                direct + 35
            }
            _ => 0,
        },
        _ => 0,
    }
}

fn donor(cards: &[Card], o: &Observation<'_>, id: usize) -> usize {
    let Kind::Pokemon(s) = &cards[id].kind else {
        return 0;
    };
    if s.has_rule_box {
        return 0;
    }
    s.attacks
        .iter()
        .map(|m| value(cards, o, m))
        .max()
        .unwrap_or(0)
}

pub(super) fn choose(cards: &[Card], o: &Observation<'_>) -> Option<usize> {
    let p = &o.boards[o.actor];
    if o.turn <= 1 || o.boards[1 - o.actor].field.is_empty() {
        return None;
    }
    let u = p.field.first()?;
    let moves = &cards[u.top()].stats().attacks;
    let index = moves.iter().position(|m| m.effect == COPY)?;
    match (o.phase, o.pending) {
        (Phase::Resolve, Some(Pending::Borrow(Borrow::Source(Invocation::TopOne)))) => {
            // Resolve.slot is the public card ID here, not a hand position.
            o.actions
                .iter()
                .enumerate()
                .filter_map(|(i, action)| {
                    let &Action::Resolve { slot, index } = action else {
                        return None;
                    };
                    let Kind::Pokemon(s) = &cards[slot].kind else {
                        return None;
                    };
                    let score = value(cards, o, s.attacks.get(index)?);
                    (!s.has_rule_box && score >= 120).then_some((score, i))
                })
                .max()
                .map(|(_, i)| i)
        }
        (
            Phase::Resolve,
            Some(Pending::Item(Item::Program(Stage::Venue(Stadium::Academy, None)))),
        ) => {
            // Attack quotes are only present in Main. Recheck the visible
            // energy and status before steering a pending venue choice.
            let s = u.status;
            if s.no_attack_until >= o.turn
                || s.spent_attack == Some(index)
                || matches!(s.special, Some(Condition::Asleep | Condition::Paralyzed))
                || [s.disabled, s.cooldown]
                    .into_iter()
                    .flatten()
                    .any(|(i, t)| i == index && t >= o.turn)
                || special::missing_for(
                    cards,
                    &u.energy,
                    &moves[index].cost,
                    features::holder(cards, o, o.actor, u),
                ) > 0
            {
                return None;
            }
            o.actions
                .iter()
                .enumerate()
                .filter_map(|(i, action)| {
                    let &Action::Resolve { slot: 0, index } = action else {
                        return None;
                    };
                    let score = donor(cards, o, *o.hand.get(index)?);
                    (score >= 120).then_some((score, i))
                })
                .max()
                .map(|(_, i)| i)
        }
        (Phase::Main, None) if !o.stadium_used && p.deck_count > 0 => {
            follow_up(cards, o)?;
            let academy = |id: usize| matches!(cards[id].kind, Kind::Stadium(Stadium::Academy));
            let play = o.actions.iter().position(|action| match *action {
                Action::UseStadium => o.stadium.is_some_and(|(_, id)| academy(id)),
                Action::Stadium { hand } => academy(o.hand[hand]),
                _ => false,
            })?;
            let best = o.hand.iter().map(|&id| donor(cards, o, id)).max()?;
            // Save the donor if the regular attack already wins the exchange.
            let regular = o
                .actions
                .iter()
                .filter_map(|action| match *action {
                    Action::Attack { attack, .. } if attack != index => {
                        Some(value(cards, o, &moves[attack]))
                    }
                    _ => None,
                })
                .max()
                .unwrap_or(0);
            (best >= 120 && best > regular).then_some(play)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::tests::catalog, Deck, Game};

    fn ready() -> Game<'static> {
        let deck: Deck = [
            ("sv7-57", 4),
            ("sv7-58", 4),
            ("sv6pt5-54", 4),
            ("me4-61", 4),
            ("sve-5", 44),
        ]
        .into_iter()
        .map(|(id, n)| (id.to_owned(), n))
        .collect();
        let mut g = Game::new(catalog(), [&deck; 2], 9133, 1024).unwrap();
        for _ in 0..128 {
            let o = g.observe();
            if choose(&catalog().cards, &o).is_some() {
                return g;
            }
            let i = o
                .actions
                .iter()
                .position(|a| match a {
                    Action::Ready | Action::Evolve { slot: 0, .. } => true,
                    Action::Attach { slot: 0, .. } => o.boards[o.actor].field[0].energy.len() < 2,
                    _ => false,
                })
                .or_else(|| o.actions.iter().position(|a| *a == Action::End))
                .unwrap_or(0);
            g.step(i).unwrap();
        }
        panic!("failed to assemble combo");
    }

    #[test]
    fn plays_academy_and_copies_the_stronger_move_through_engine_actions() {
        let cards = &catalog().cards;
        let mut g = ready();
        let mut line = super::super::Line::default();
        for _ in 0..3 {
            let i = line.choose(&g, &g.observe()).unwrap();
            g.step(i).unwrap();
        }
        let o = g.observe();
        assert_eq!(o.phase, Phase::Main);
        assert!(o.visible_top.is_empty());
        assert_eq!(choose(cards, &o), None);
        for stale in [
            (1 - o.actor, o.turn, o.steps),
            (o.actor, o.turn + 2, o.steps),
            (o.actor, o.turn, o.steps - 1),
        ] {
            let mut stale = super::super::Line(Some(stale));
            assert_eq!(stale.choose(&g, &o), None);
            assert!(stale.0.is_none());
        }
        let i = line.choose(&g, &o).unwrap();
        assert_eq!(line.choose(&g, &o), None);
        g.step(i).unwrap();
        let o = g.observe();
        let i = choose(cards, &o).unwrap();
        assert!(
            matches!(o.actions[i], Action::Resolve { slot, index: 1 } if cards[slot].id == "me4-61")
        );
        let actor = o.actor;
        g.step(i).unwrap();
        assert_eq!(g.outcome().unwrap().winner, Some(actor));
    }

    #[test]
    fn stadium_resolution_checks_energy_and_scores_actual_target_count() {
        let cards = &catalog().cards;
        let mut g = ready();
        for _ in 0..2 {
            g.step(choose(cards, &g.observe()).unwrap()).unwrap();
        }
        let mut o = g.observe();
        let mut own = o.boards[o.actor].field.to_vec();
        own[0].energy.clear();
        o.boards[o.actor].field = &own;
        assert_eq!(choose(cards, &o), None);

        let mut o = g.observe();
        let b = 1 - o.actor;
        let mut targets = vec![o.boards[b].field[0].clone(); 3];
        targets[0].status.shield_until = o.turn;
        let hand =
            ["me4-61", "sv6pt5-47"].map(|code| cards.iter().position(|c| c.id == code).unwrap());
        o.hand = &hand;
        o.actions = vec![
            Action::Resolve { slot: 0, index: 1 },
            Action::Resolve { slot: 0, index: 0 },
        ];
        o.max_hp[b] = vec![130; 3];
        o.boards[b].field = &targets[..1];
        assert_eq!(choose(cards, &o), None);
        o.boards[b].field = &targets;
        assert_eq!(choose(cards, &o), Some(0));
    }

    #[test]
    fn declines_rule_boxes_weak_donors_and_unavailable_attacks() {
        let cards = &catalog().cards;
        let g = ready();
        let mut o = g.observe();
        let hand = ["sv8-76", "sv7-57", "sv6pt5-54"]
            .map(|code| cards.iter().position(|c| c.id == code).unwrap());
        o.hand = &hand;
        o.actions.retain(|a| !matches!(a, Action::Stadium { .. }));
        o.actions.push(Action::Stadium { hand: 2 });
        assert_eq!(choose(cards, &o), None);
        let mut o = g.observe();
        o.actions.retain(|a| !matches!(a, Action::Attack { .. }));
        assert_eq!(choose(cards, &o), None);
    }
}
