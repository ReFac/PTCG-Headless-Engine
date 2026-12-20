//! Select completed self-play demonstrations by exposure to an assigned
//! card. The teacher never receives the target, game seed or selection score.
use super::{
    pool::focus,
    replay::{Replay, LIMIT},
};
use cardlab::{
    cards::{Kind, Trainer},
    game::{Observation, Reason},
    library::region_name,
    neural::Master,
    Action, Catalog, Game,
};
use rand::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::thread;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Exposure {
    Absent,
    Hand,
    Legal,
    Deployed,
    Played,
}

// Switching from a deck by an ability can put a card on the field
// without any legal action playing it from hand.
pub(super) fn in_play(o: &Observation<'_>, id: usize) -> bool {
    o.boards
        .iter()
        .any(|board| board.field.iter().any(|u| u.top() == id))
}

// Only played cards count. Discards, search targets and energy payments
// can also have hand indices, but they are not plays of that card.
pub(super) fn plays(c: &Catalog, hand: &[usize], action: &Action, id: usize) -> bool {
    use Action::*;
    match *action {
        Place { hand: i }
        | Attach { hand: i, .. }
        | Stadium { hand: i }
        | Ultra { hand: i, .. }
        | Equip { hand: i, .. }
        | Evolve { hand: i, .. } => hand[i] == id,
        PairStadium { left, right } => hand[left] == id || hand[right] == id,
        Play {
            hand: i, source, ..
        } => {
            hand[i] == id
                || (matches!(c.cards[hand[i]].kind, Kind::Trainer(Trainer::Candy))
                    && hand[source + usize::from(source >= i)] == id)
        }
        _ => false,
    }
}

fn probe(c: &Catalog, mut g: Game<'_>, id: usize) -> Result<(Exposure, Vec<usize>), String> {
    let mut exposure = Exposure::Absent;
    let mut deployed = false;
    let mut choices = Vec::new();
    while g.outcome().is_none() {
        let pick = Master::demonstrate(&g);
        if exposure < Exposure::Played {
            let o = g.observe();
            deployed |= in_play(&o, id);
            if o.hand.contains(&id) {
                let uses = |action: &Action| plays(c, o.hand, action, id);
                exposure = if o.actions.get(pick).is_some_and(uses) {
                    Exposure::Played
                } else if exposure == Exposure::Legal || o.actions.iter().any(uses) {
                    Exposure::Legal
                } else {
                    Exposure::Hand
                };
            }
        }
        g.step(pick)?;
        choices.push(pick);
    }
    if g.outcome()
        .is_some_and(|out| out.reason == Reason::StepLimit)
    {
        exposure = Exposure::Absent;
    } else if deployed && exposure >= Exposure::Hand {
        exposure = exposure.max(Exposure::Deployed);
    }
    Ok((exposure, choices))
}

fn one(c: &Catalog, region: &str, round: usize, id: usize) -> Result<Replay, String> {
    let deck = focus(c, id)?;
    let decks = [deck.clone(), deck];
    let deal = Game::prepare(c, decks.each_ref(), LIMIT)?;
    let mut rng = ChaCha8Rng::seed_from_u64(0x4254_4355_5252_4943 ^ round as u64);
    rng.set_stream(2 * id as u64 + u64::from(region == "en"));
    let mut best = Exposure::Absent;
    let mut selected = None;
    // Unusual prerequisites can make a card unplayable in a mirror. Keep
    // the first genuine decision in a tie. Never rank by the winner.
    for _ in 0..64 {
        let seed = rng.next_u64();
        let (exposure, actions) =
            probe(c, deal(seed), id).map_err(|e| format!("seed {seed}: {e}"))?;
        if exposure > best {
            best = exposure;
            selected = Some((seed, actions));
            if best == Exposure::Played {
                break;
            }
        }
    }
    let (seed, actions) = selected.ok_or("no complete game with focus card in hand in 64 deals")?;
    // Replay the selected indices with inventory checks and state digests.
    let replay = Replay::record(
        format!("bot:tactics:{}", c.cards[id].id),
        region.to_owned(),
        decks,
        seed,
        [true, true],
        c,
        |g| {
            actions
                .get(g.steps() as usize)
                .copied()
                .unwrap_or(usize::MAX)
        },
    )?;
    if replay.actions != actions {
        return Err("replayed actions differ from self-play".into());
    }
    Ok(replay)
}

/// Work is striped across a bounded number of threads. Seeds and output order
/// depend on the local catalog, never on which thread finished first.
pub fn generate(c: &Catalog, region: &str, round: usize) -> Result<Vec<Replay>, String> {
    let region = region_name(region)?;
    c.verify_snapshot_region(region)?;
    let n = c.cards.len();
    if n == 0 {
        return Err("empty training catalog".into());
    }
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(24)
        .min(n);
    thread::scope(|scope| {
        let tasks: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    (worker..n)
                        .step_by(workers)
                        .map(|id| {
                            let game = one(c, region, round, id)
                                .map_err(|e| format!("{region} {}: {e}", c.cards[id].id));
                            (id, game)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut rows = Vec::with_capacity(n);
        for task in tasks {
            rows.extend(task.join().map_err(|_| "self-play worker panicked")?);
        }
        rows.sort_unstable_by_key(|&(id, _)| id);
        rows.into_iter().map(|(_, game)| game).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_plays_distinguish_discard_costs_and_effects() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let candy = c
            .cards
            .iter()
            .position(|card| matches!(card.kind, Kind::Trainer(Trainer::Candy)))
            .unwrap();
        let stage = c
            .cards
            .iter()
            .position(|card| matches!(&card.kind,Kind::Pokemon(s) if s.stage2))
            .unwrap();
        let ball = c
            .cards
            .iter()
            .position(|card| matches!(card.kind, Kind::Trainer(Trainer::UltraBall)))
            .unwrap();
        let hand = [ball, candy, stage];
        let evolve = Action::Play {
            hand: 1,
            target: 0,
            source: 1,
            energy: 0,
        };
        assert!(plays(&c, &hand, &evolve, candy));
        assert!(plays(&c, &hand, &evolve, stage));
        let discard = Action::Ultra {
            hand: 0,
            discard: [1, 2],
        };
        assert!(plays(&c, &hand, &discard, ball));
        assert!(!plays(&c, &hand, &discard, candy));
        assert!(!plays(&c, &hand, &discard, stage));
    }

    #[test]
    fn mirrored_teacher_reproduces_real_deployment() {
        use cardlab::{links::Link, mechanics::Power};
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let id=c.cards.iter().position(|card|matches!(&card.kind,Kind::Pokemon(s) if s.power==Some(Power::Link(Link::HeroSpirit)))).unwrap();
        let r = one(&c, "zh-CN", 0, id).unwrap();
        assert_eq!(r.source, format!("bot:tactics:{}", c.cards[id].id));
        let mut seen = false;
        let mut deployed = false;
        r.play(&c, |g, k| {
            let o = g.observe();
            seen |= o.hand.contains(&id);
            deployed |= in_play(&o, id);
            assert_eq!(Master::demonstrate(g), k);
            assert!(!plays(&c, o.hand, &o.actions[k], id));
        })
        .unwrap();
        assert!(seen && deployed);
        let second = one(&c, "zh-CN", 0, id).unwrap();
        assert_eq!(r.seed, second.seed);
        assert_eq!(r.actions, second.actions);
    }
}
