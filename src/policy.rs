//! Baselines receive exactly the same public information as remote agents.
mod greedy;
mod watchdog;
pub use watchdog::Watchdog;

use crate::{
    cards::{Card, Catalog},
    game::{Game, Observation, Outcome},
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::thread;

#[derive(Copy, Clone, Debug)]
pub enum Policy {
    Random,
    Greedy,
    Trained(crate::learned::Weights),
    Zero(crate::zero::Weights),
}
impl std::str::FromStr for Policy {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "random" => Ok(Self::Random),
            "greedy" => Ok(Self::Greedy),
            "trained" => Ok(Self::Trained(crate::learned::Weights::load(
                crate::library::project_root().join("models/battle.json"),
            )?)),
            "zero" => {
                let path = std::env::var_os("PTCG_ZERO_MODEL")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| crate::library::project_root().join("models/zero.json"));
                crate::zero::Weights::load(&path)
                    .map(Self::Zero)
                    .map_err(|error| format!("{}: {error}", path.display()))
            }
            _ => Err("expected greedy, random, trained or zero".into()),
        }
    }
}
impl Serialize for Policy {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::Random => "random",
            Self::Greedy => "greedy",
            Self::Trained(_) => "trained",
            Self::Zero(_) => "zero",
        })
    }
}
impl<'de> Deserialize<'de> for Policy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

// A repeatable transfer must make progress under a stateless policy.
// Move Energy toward the Active and damage away from it. The simulator
// and external learners keep every legal direction.
pub(crate) fn reverse_transfer(
    power: Option<crate::mechanics::Power>,
    slot: usize,
    source: usize,
    target: usize,
    index: usize,
) -> bool {
    use crate::{links::Link, mechanics::Power};
    match power {
        Some(Power::Link(Link::SolarTransfer)) => source < target,
        Some(Power::Link(Link::BubbleGathering)) => target < slot,
        // Counter transfers encode the damaged Pokémon's slot in index.
        Some(Power::Link(Link::RocketBrain | Link::StrangeBehavior)) => target < index,
        _ => false,
    }
}
impl Policy {
    pub fn choose(self, catalog: &Catalog, obs: &Observation<'_>, rng: &mut impl Rng) -> usize {
        self.choose_cards(&catalog.cards, obs, rng)
    }

    fn choose_cards(self, cards: &[Card], obs: &Observation<'_>, rng: &mut impl Rng) -> usize {
        match self {
            Self::Zero(w) => w.choose(cards, obs, rng),
            Self::Trained(w) => w.choose(cards, obs, rng),
            Self::Random => rng.gen_range(0..obs.actions.len()),
            Self::Greedy => greedy::choose(cards, obs, rng),
        }
    }
}
fn workers() -> usize {
    thread::available_parallelism()
        .map_or(1, usize::from)
        .min(16)
}

/// Run independent groups of games in parallel. Joining in input order keeps
/// tie breaking and report order stable, even on machines with fewer cores.
pub fn parallel_map<T: Send, R: Send>(
    jobs: impl IntoIterator<Item = T>,
    run: impl Fn(T) -> R + Sync,
) -> Vec<R> {
    let mut jobs = jobs.into_iter();
    let mut results = Vec::new();
    let limit = workers();
    thread::scope(|scope| {
        let run = &run;
        while let Some(first) = jobs.next() {
            let tasks: Vec<_> = jobs
                .by_ref()
                .take(limit - 1)
                .map(|job| scope.spawn(move || run(job)))
                .collect();
            results.push(run(first));
            results.extend(tasks.into_iter().map(|t| t.join().unwrap()));
        }
    });
    results
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub games: u32,
    pub wins: [u32; 2],
    pub draws: u32,
    pub truncated: u32,
    pub steps: u64,
    pub turns: u64,
    #[serde(skip_serializing_if = "no_timeouts")]
    pub ai_timeouts: [u64; 2],
}
fn no_timeouts(counts: &[u64; 2]) -> bool {
    *counts == [0; 2]
}
pub fn play(catalog: &Catalog, game: &mut Game<'_>, policies: [Policy; 2], seed: u64) -> Outcome {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xda92efc6733e435b);
    let mut watchdog = Watchdog::new(catalog);
    while game.outcome().is_none() {
        watchdog
            .step(game, policies[game.actor()], &mut rng)
            .expect("self-play is controlled by policies only");
    }
    game.outcome().unwrap()
}
pub fn batch(
    catalog: &Catalog,
    decks: [&crate::Deck; 2],
    policies: [Policy; 2],
    seed: u64,
    limit: u32,
    games: u32,
) -> Result<Summary, String> {
    if games == 0 {
        return Err("games must be positive".into());
    }
    let deal = Game::prepare(catalog, decks, limit)?;
    let lanes = games.min(workers() as u32);
    let mut total = Summary {
        games,
        ..Summary::default()
    };
    for part in parallel_map(0..lanes, |lane| {
        let mut s = Summary::default();
        for n in (lane..games).step_by(lanes as usize) {
            let seed = seed.wrapping_add(u64::from(n));
            let mut g = deal(seed);
            let outcome = play(catalog, &mut g, policies, seed);
            match outcome.winner {
                Some(i) => s.wins[i] += 1,
                None if outcome.reason == crate::game::Reason::StepLimit => s.truncated += 1,
                None => s.draws += 1,
            }
            s.steps += u64::from(g.steps());
            s.turns += u64::from(g.turn());
            for (sum, n) in s.ai_timeouts.iter_mut().zip(g.ai_timeouts()) {
                *sum += u64::from(n);
            }
        }
        s
    }) {
        for i in 0..2 {
            total.wins[i] += part.wins[i];
            total.ai_timeouts[i] += part.ai_timeouts[i];
        }
        total.draws += part.draws;
        total.truncated += part.truncated;
        total.steps += part.steps;
        total.turns += part.turns;
    }
    Ok(total)
}
