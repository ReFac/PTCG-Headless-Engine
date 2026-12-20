//! Allocate several basic Energy across attackers. Only the currently
//! searchable cards are available. Each physical copy participates once.
use super::super::features;
use crate::{
    cards::{Card, Effect, Element, Kind},
    game::{
        techniques::{
            commands::{Command, Destination, Filter, Source},
            Technique,
        },
        Observation, Pending,
    },
    special, Action,
};

#[derive(Clone, Copy, Default)]
struct Allocation {
    gain: f32,
    first: Option<usize>,
}

// The objective values completed attacks over several incomplete ones.
// It is a ranking hint only. Printed damage can't certify a knockout.
fn utility(cards: &[Card], o: &Observation<'_>, slot: usize, paid: &[usize]) -> f32 {
    let unit = &o.boards[o.actor].field[slot];
    let holder = features::holder(cards, o, o.actor, unit);
    let mut best = 0f32;
    for m in &cards[unit.top()].stats().attacks {
        let missing = special::missing_for(cards, paid, &m.cost, holder);
        let bonus = if m.effect == Effect::ExtraPrize {
            100.
        } else {
            0.
        };
        let value = (f32::from(m.damage) + bonus).clamp(25., 300.);
        best = best.max(
            value
                * match missing {
                    0 => 1.,
                    1 => 0.52,
                    2 => 0.20,
                    _ => 0.05,
                },
        );
    }
    best
}

/// Resolve actions encode the recipient and the energy card id. Restrict
/// planning to searches whose future recipients do not depend on earlier
/// choices. Other effects, including ordered peeks, retain the usual policy.
pub(super) fn preferred(cards: &[Card], o: &Observation<'_>) -> Option<usize> {
    let Some(Pending::Process(Technique::Execute(Command::Take(
        Source::Deck,
        filter,
        Destination::Field | Destination::Rear,
        count @ 1..=4,
        _,
    )))) = o.pending
    else {
        return None;
    };
    let mut quota = match filter {
        Filter::Paired(g, l) => [g, l],
        Filter::Printed(_) | Filter::BasicEnergy => [4, 4],
        _ => return None,
    };
    let mut pool = Vec::with_capacity(4);
    for &id in &o.searchable {
        let Kind::Energy(element) = cards[id].kind else {
            continue;
        };
        if !o
            .actions
            .iter()
            .any(|a| matches!(a, Action::Resolve{index, ..} if *index == id))
        {
            continue;
        }
        let color = usize::from(element == Element::Lightning);
        if matches!(filter, Filter::Paired(..)) {
            if quota[color] == 0 {
                continue;
            }
            quota[color] -= 1;
        }
        if pool.len() == 4 {
            // Never privilege the first ids of a large searchable pool.
            if pool.iter().all(|&x| x == id) {
                continue;
            }
            return None;
        }
        pool.push(id);
    }
    // Break ties identically for equivalent searchable multisets, including
    // observations supplied by replay tools. Native observations are sorted.
    pool.sort_unstable();
    if pool.is_empty() {
        return None;
    }
    // dp[mask] is the best total gain attainable with at most this subset
    // on the recipients processed so far. The old layer is immutable.
    let mut dp = [Allocation::default(); 16];
    let limit = 1usize << pool.len();
    for (slot, unit) in o.boards[o.actor].field.iter().enumerate() {
        let mut paid = unit.energy.clone();
        let before = utility(cards, o, slot, &paid);
        let mut options = [None; 4];
        for (bit, &index) in pool.iter().enumerate() {
            options[bit] = o
                .actions
                .iter()
                .position(|a| *a == Action::Resolve { slot, index });
        }
        let prev = dp;
        for subset in 1..limit {
            if subset.count_ones() as usize > count {
                continue;
            }
            paid.truncate(unit.energy.len());
            for (bit, &id) in pool.iter().enumerate() {
                if subset & (1 << bit) != 0 && options[bit].is_some() {
                    paid.push(id);
                }
            }
            if paid.len() != unit.energy.len() + subset.count_ones() as usize {
                continue;
            }
            let gain = utility(cards, o, slot, &paid) - before;
            if gain <= 0. {
                continue;
            }
            for (mask, choice) in dp[..limit].iter_mut().enumerate() {
                if mask & subset != subset || mask.count_ones() as usize > count {
                    continue;
                }
                let earlier = prev[mask ^ subset];
                if gain + earlier.gain > choice.gain {
                    *choice = Allocation {
                        gain: gain + earlier.gain,
                        first: earlier.first.or(options[subset.trailing_zeros() as usize]),
                    };
                }
            }
        }
    }
    dp[..limit]
        .iter()
        .max_by(|a, b| a.gain.total_cmp(&b.gain))?
        .first
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{tests::zh_catalog, Phase},
        Deck, Game,
    };

    fn pending(g: u8, l: u8, count: usize) -> Option<Pending> {
        Some(Pending::Process(Technique::Execute(Command::Take(
            Source::Deck,
            Filter::Paired(g, l),
            Destination::Field,
            count,
            true,
        ))))
    }

    #[test]
    fn charge_plans_complete_costs_and_recompute_from_each_legal_menu() {
        let c = zh_catalog();
        let cards = &c.cards;
        let id = |key: &str| {
            cards
                .iter()
                .position(|c| c.id == key || c.name == key)
                .unwrap()
        };
        let deck: Deck =
            serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(c, [&deck; 2], 57, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let grass = id("基本草能量");
        let bolt = id("基本雷能量");
        let mut field = vec![g.observe().boards[g.actor()].field[0].clone(); 2];
        field[0].stack = vec![id("cn-7a36954b519cca63")];
        field[0].energy = vec![grass];
        field[1].stack = vec![id("cn-ec9ed8b4df198dc7")];
        field[1].energy.clear();
        let mut left = [2, 2];
        let mut deck = vec![grass, grass, grass, bolt, bolt, bolt];
        for n in (1..=4).rev() {
            let mut o = g.observe();
            o.phase = Phase::Resolve;
            o.boards[o.actor].field = &field;
            o.pending = pending(left[0], left[1], n);
            o.searchable.clone_from(&deck);
            o.actions.clear();
            for (k, index) in [grass, bolt].into_iter().enumerate() {
                if left[k] > 0 {
                    for slot in 0..2 {
                        o.actions.push(Action::Resolve { slot, index });
                    }
                }
            }
            o.actions.push(Action::Skip);
            let i = preferred(cards, &o).unwrap();
            o.searchable.reverse();
            assert_eq!(preferred(cards, &o), Some(i));
            o.searchable.clear();
            assert_eq!(preferred(cards, &o), None);
            o.searchable.clone_from(&deck);
            o.pending = None;
            assert_eq!(preferred(cards, &o), None);
            let Action::Resolve { slot: 1, index } = o.actions[i] else {
                panic!("wasted attachment")
            };
            left[usize::from(index == bolt)] -= 1;
            deck.remove(deck.iter().position(|&id| id == index).unwrap());
            field[1].energy.push(index);
        }
        assert_eq!(left, [0, 0]);
        let unit = &field[1];
        let attack = &cards[unit.top()].stats().attacks[1];
        assert_eq!(attack.effect, Effect::ExtraPrize);
        assert_eq!(special::missing(cards, &unit.energy, &attack.cost), 0);
    }
}
