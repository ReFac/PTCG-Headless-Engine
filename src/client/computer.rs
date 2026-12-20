//! Private desktop profiles. Only immutable inference data is shared between seats.
use crate::{
    neural::{Frontier, TurnGuard},
    Catalog, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::{
    path::Path,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

pub struct Computer {
    network: Frontier,
    budget: usize,
}

impl Computer {
    pub fn load(root: &Path, catalog: &Catalog, version: &str) -> Result<Self, String> {
        let (variant, budget, mentor, relations, folder) = match version {
            "v27" => (26, 4096, 1.5, 2.0, "v27-zh-CN"),
            _ => return Err(format!("Unknown search profile {version}")),
        };
        let models = root.join("models");
        let exp = models.join("experimental");
        let profile = exp.join(folder);
        let network = Frontier::load_with_value(
            catalog,
            "zh-CN",
            &models.join("registered/planning-zh-CN.json"),
            &profile.join("context.json"),
        )?
        .with_search_variant(variant)?
        .with_mentor(&exp.join("mentor-zh-CN/policy.json"), mentor)?
        .with_long_range(6)?
        .with_relations(&profile.join("relations.json"), relations)?
        .with_valuation(&profile.join("stratified.json"))?;
        Ok(Self { network, budget })
    }
}

const LIMIT: Duration = Duration::from_secs(10);
struct Decision {
    index: usize,
    rng: ChaCha8Rng,
    elapsed: Duration,
}

pub(super) struct Search {
    pub model: Arc<Computer>,
    guard: TurnGuard,
    clock: (u32, Duration),
    rng: ChaCha8Rng,
    pending: Arc<OnceLock<Decision>>,
}
impl Search {
    pub fn new(model: Arc<Computer>, seed: u64) -> Self {
        Self {
            model,
            guard: Default::default(),
            clock: (0, Duration::ZERO),
            rng: ChaCha8Rng::seed_from_u64(seed),
            pending: Default::default(),
        }
    }

    pub(super) fn snapshot(&self) -> Self {
        Self {
            model: self.model.clone(),
            guard: Default::default(),
            clock: self.clock,
            rng: self.rng.clone(),
            pending: Default::default(),
        }
    }

    // A worker owns a snapshot and its own RNG. Leaving a match or rewinding
    // cannot apply its result to another position, session or seat.
    pub fn task<'a>(&self, game: &Game<'a>) -> Box<dyn FnOnce() + Send + 'a> {
        let model = self.model.clone();
        let pending = self.pending.clone();
        let mut rng = self.rng.clone();
        let snapshot = game.clone();
        let left = if game.turn() == self.clock.0 {
            LIMIT.saturating_sub(self.clock.1)
        } else {
            LIMIT
        };
        Box::new(move || {
            pending.get_or_init(|| {
                let start = Instant::now();
                let index =
                    snapshot.frontier_choice(&model.network, &mut rng, model.budget, left, LIMIT);
                Decision {
                    index,
                    rng,
                    elapsed: start.elapsed(),
                }
            });
        })
    }

    pub fn choose(&mut self, game: &Game<'_>) -> usize {
        if self.pending.get().is_none() {
            self.task(game)();
        }
        let pending = std::mem::take(&mut self.pending);
        let decision = pending.get().unwrap();
        if self.clock.0 != game.turn() {
            self.clock = (game.turn(), Duration::ZERO);
        }
        self.clock.1 += decision.elapsed;
        self.rng = decision.rng.clone();
        self.guard
            .check_frontier(game, decision.index, &self.model.network)
    }
}
