//! Alphamon §4.2 and Fig. 5. Each world has its own tree, fixed hidden
//! zones and tree RNG. Only completed batches contribute to the vote.
use super::{
    frontier_tactics, paced_budget, public_plans, puct, strategy, DeckBelief, DeckPlan, Frontier,
    Game, Observation,
};
use crate::{game::Reason, neural::TurnGuard, Action};
use rand::Rng;
use serde::Serialize;
use std::time::{Duration, Instant};

const K: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PimcStop {
    Budget,
    Forced,
    Proven,
    Unsupported,
    Deadline,
    Truncated,
    Loop,
}

/// Visits follow the root's legal order. They can be normalized to a policy
/// target without exporting any private information from a sampled world.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PimcDecision {
    pub choice: usize,
    pub visits: Vec<u32>,
    pub per_world: [Vec<u32>; K],
    pub max_depth: u32,
    pub stop: PimcStop,
}

impl PimcDecision {
    fn fallback(choice: usize, stop: PimcStop) -> Self {
        Self {
            choice,
            visits: vec![],
            per_world: Default::default(),
            max_depth: 0,
            stop,
        }
    }
}

// Current physical copies are additive. Historical reveals can be the same
// cards, so they only impose lower bounds on each printing's multiplicity.
fn revealed(g: &Game<'_>, o: &Observation<'_>) -> Vec<usize> {
    let seat = 1 - o.actor;
    let p = &o.boards[seat];
    let mut ids = p.discard.to_vec();
    for unit in p.field {
        ids.extend(&unit.stack);
        ids.extend(&unit.energy);
        ids.extend(unit.tools());
    }
    if let Some((owner, id)) = o.stadium {
        if owner == seat {
            ids.push(id);
            ids.extend(o.stadium_partner);
        }
    }
    ids.extend(g.pimc_foe_top());
    ids.extend(p.face_up_prizes.iter().map(|&(_, id)| id));
    ids.extend(if o.inspected_hand.is_empty() {
        g.revealed_hand()
    } else {
        &o.inspected_hand
    });
    for group in p.reveals.iter().map(Vec::as_slice).chain([p.judge_reveal]) {
        for (i, &id) in group.iter().enumerate() {
            if group[..=i].iter().filter(|&&x| x == id).count()
                > ids.iter().filter(|&&x| x == id).count()
            {
                ids.push(id);
            }
        }
    }
    // Search and return logs survive a shuffle. Entries can describe
    // the same physical copy many times, even across the two logs.
    for &id in p.public_picks.iter().chain(p.revealed_returns) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.sort_unstable();
    ids
}

fn vote(counts: &[u32], prior: &[f32]) -> usize {
    let mut best = 0;
    for i in 1..counts.len() {
        if counts[i] > counts[best] || (counts[i] == counts[best] && prior[i] > prior[best]) {
            best = i;
        }
    }
    best
}

impl Frontier {
    pub fn is_pimc(&self) -> bool {
        matches!(self.variant, 11..=13)
    }

    /// Supply a training-only deck posterior for a hidden-list experiment.
    /// None uses the project's ordinary open lists. The optional clock is
    /// (remaining time, turn limit), as in choose_paced.
    pub fn pimc_decision(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        maximum: usize,
        clock: Option<(Duration, Duration)>,
        belief: Option<&DeckBelief>,
    ) -> Result<PimcDecision, String> {
        if !self.is_pimc()
            || g.outcome().is_some()
            || belief.is_some_and(|b| !b.compatible(g.catalog()))
        {
            return Err(
                "PIMC requires a live decision, variant 11, 12 or 13 and a matching catalog".into(),
            );
        }
        let (budget, deadline) = clock.map_or((maximum, None), |(left, limit)| {
            let left = left.min(limit);
            (
                paced_budget(maximum, left, limit),
                Instant::now().checked_add(left / 4),
            )
        });
        Ok(self.pimc_search(g, rng, budget, deadline, belief))
    }

    // The regional planner reranks at most twelve options. Keep the base
    // network's tail so that every legal action has support in PUCT.
    fn pimc_prior(&self, g: &Game<'_>) -> Vec<f32> {
        let o = g.observe();
        if o.actions.len() == 1 {
            return vec![1.];
        }
        if self.variant == 13 {
            let mut logits = self.paired_logits(g, &o, &public_plans(g));
            // The tree applies temperature 2. Retain the planner's original
            // scale for plausible choices and a small tail for all others.
            let peak = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            for x in &mut logits {
                *x = 2. * (*x - peak).max(-12.);
            }
            return super::super::search::softmax(logits);
        }
        let mut p = self.master.actor_prediction(g, &o);
        let base: Vec<_> = p.moves.iter().map(|m| m.p).collect();
        self.master.rerank(g, &o, &mut p);
        let mass = p
            .moves
            .iter()
            .zip(&base)
            .filter(|(m, _)| m.p > 0.)
            .map(|(_, p)| *p)
            .sum::<f32>();
        p.moves
            .iter()
            .zip(base)
            .map(|(m, b)| if m.p > 0. { m.p * mass } else { b })
            .map(|p| p.max(1e-9))
            .collect()
    }

    pub(super) fn pimc_search(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        budget: usize,
        deadline: Option<Instant>,
        belief: Option<&DeckBelief>,
    ) -> PimcDecision {
        let o = g.observe();
        if o.actions.len() == 1 {
            return PimcDecision::fallback(0, PimcStop::Forced);
        }
        let fallback = |stop| {
            let choice = if belief.is_some() {
                // Never query a network conditioned on the real opposing list.
                super::best(
                    strategy::scores(&g.catalog().cards, &o, &DeckPlan::for_actor(g)).into_iter(),
                )
            } else {
                self.master.policy(g)
            };
            PimcDecision::fallback(choice, stop)
        };
        if budget < K {
            return fallback(PimcStop::Budget);
        }
        if self.variant == 13 {
            if let Some(choice) = g.proven_win(budget.clamp(12, 512)) {
                return PimcDecision::fallback(choice, PimcStop::Proven);
            }
        }
        let hand = self.master.hand_network().expect("validated hand model");
        let prior = belief.is_none().then(|| hand.prepare(g));
        let known = belief.map(|_| revealed(g, &o));
        let mut worlds = Vec::with_capacity(K);
        let mut mean_prior = vec![0.; o.actions.len()];
        let mut open_prior = None;
        let expired = || deadline.is_some_and(|t| Instant::now() >= t);
        for _ in 0..K {
            if expired() {
                return fallback(PimcStop::Deadline);
            }
            let sample = if let Some(b) = belief {
                b.draw(known.as_deref().unwrap(), rng)
                    .and_then(|list| g.pimc_hypothesis(list, hand, rng))
            } else {
                g.pimc_world(prior.as_ref().unwrap(), rng)
            };
            let Some(world) = sample.filter(|w| w.actor() == o.actor) else {
                return fallback(PimcStop::Unsupported);
            };
            let priors = if belief.is_some() {
                self.pimc_prior(&world)
            } else {
                open_prior.get_or_insert_with(|| self.pimc_prior(g)).clone()
            };
            for (s, p) in mean_prior.iter_mut().zip(&priors) {
                *s += p / K as f32;
            }
            worlds.push((public_plans(&world), world, puct::Tree::new(&priors)));
        }
        let mut report = PimcDecision::fallback(0, PimcStop::Budget);
        report.visits = vec![0; mean_prior.len()];
        report.per_world = std::array::from_fn(|_| vec![0; mean_prior.len()]);
        // A timeout in the middle of a batch must not overrepresent the
        // first world. Snapshot only the last complete set of root counts.
        'batches: for _ in 0..(budget.min(u32::MAX as usize) / K) {
            let mut depth = report.max_depth;
            for (plans, world, tree) in &mut worlds {
                let mut sim = Simulation {
                    net: self,
                    game: world.clone(),
                    plans,
                    root: o.actor,
                    deadline,
                    depth: 0,
                    rollout_seed: rng.gen(),
                    failure: PimcStop::Truncated,
                };
                if !tree.simulate(&mut sim) {
                    report.stop = sim.failure;
                    break 'batches;
                }
                depth = depth.max(sim.depth);
            }
            report.max_depth = depth;
            report.visits.fill(0);
            for (k, (_, _, tree)) in worlds.iter().enumerate() {
                for (i, n) in tree.visits().enumerate() {
                    report.per_world[k][i] = n;
                    report.visits[i] += n;
                }
            }
        }
        report.choice = vote(&report.visits, &mean_prior);
        report
    }
}

struct Simulation<'m, 'c> {
    net: &'m Frontier,
    game: Game<'c>,
    plans: &'m [DeckPlan; 2],
    root: usize,
    deadline: Option<Instant>,
    depth: u32,
    rollout_seed: u64,
    failure: PimcStop,
}

impl Simulation<'_, '_> {
    fn running(&mut self) -> bool {
        if self.deadline.is_some_and(|t| Instant::now() >= t) {
            self.failure = PimcStop::Deadline;
            return false;
        }
        if self.game.outcome().is_some_and(|r| {
            matches!(
                r.reason,
                Reason::StepLimit | Reason::JudgeRequired | Reason::TiebreakRequired
            )
        }) {
            self.failure = PimcStop::Truncated;
            return false;
        }
        true
    }

    fn playout(&mut self) -> Option<f32> {
        self.game.rollout_rng(self.rollout_seed);
        let mut guard = TurnGuard::default();
        while self.running() {
            if let Some(outcome) = self.game.outcome() {
                return Some(f32::from(outcome.reward()[self.root]));
            }
            let mut o = self.game.observe();
            let i = if o.actions.len() == 1 {
                0
            } else {
                let cards = &self.game.catalog().cards;
                let plan = &self.plans[o.actor];
                let mut scores = strategy::scores(cards, &o, plan);
                frontier_tactics::adjust(cards, &o, plan, &mut scores, false, false);
                super::best(scores.into_iter())
            };
            let i = if matches!(
                o.actions[i],
                Action::UseStadium | Action::Power { .. } | Action::End
            ) {
                match guard.check_match(&self.game, i) {
                    Ok(j) => j,
                    Err(_) => {
                        self.failure = PimcStop::Loop;
                        return None;
                    }
                }
            } else {
                i
            };
            self.game.apply(o.actions.swap_remove(i));
        }
        None
    }
}

impl puct::Simulator for Simulation<'_, '_> {
    fn step(&mut self, action: usize) -> bool {
        self.depth += 1;
        self.running() && self.game.step(action).is_ok() && self.running()
    }
    fn terminal(&self) -> Option<f32> {
        self.game
            .outcome()
            .map(|out| f32::from(out.reward()[self.root]))
    }
    fn root_to_play(&self) -> bool {
        self.game.actor() == self.root
    }
    fn priors(&self) -> Vec<f32> {
        self.net.pimc_prior(&self.game)
    }
    fn leaf(&mut self) -> Option<f32> {
        if !self.running() {
            return None;
        }
        // Eq. 3, deployed lambda = 1. No call to the value head on this path.
        if self.net.variant != 12 {
            return self.playout();
        }
        let o = self.game.observe();
        let sign = if o.actor == self.root { 1. } else { -1. };
        let v = sign
            * self
                .net
                .value
                .value(&self.game.catalog().cards, &o, self.plans);
        self.playout().map(|z| 0.5 * (v + z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, Catalog, Deck};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    use std::sync::OnceLock;

    fn catalog() -> &'static Catalog {
        static C: OnceLock<Catalog> = OnceLock::new();
        C.get_or_init(|| Catalog::standard("en", Default::default()).unwrap())
    }

    fn model() -> Frontier {
        Frontier::load(
            catalog(),
            "en",
            &project_root().join("models/registered/planning-en.json"),
        )
        .unwrap()
        .with_search_variant(11)
        .unwrap()
    }

    fn game(limit: u32) -> Game<'static> {
        let deck: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        Game::new(catalog(), [&deck; 2], 42, limit).unwrap()
    }

    #[test]
    fn public_history_preserves_evidence_without_counting_returned_copies_twice() {
        let g = game(1024);
        let mut o = g.observe();
        let foe = &mut o.boards[1 - o.actor];
        foe.public_picks = &[1, 1, 2];
        foe.revealed_returns = &[2, 3];
        foe.discard = &[1, 1];
        foe.reveals = &[];
        assert_eq!(revealed(&g, &o), [1, 1, 2, 3]);
    }

    #[test]
    fn student_cannot_cross_regions_or_enable_the_old_teacher_leaf() {
        let plans = project_root().join("models/registered");
        assert!(model()
            .with_pimc_policy(&plans.join("planning-zh-CN.json"), "en")
            .is_err());
        let net = model()
            .with_pimc_policy(&plans.join("planning-en.json"), "en")
            .unwrap();
        assert!(net.with_search_variant(0).is_err());
    }

    #[test]
    fn aggregate_counts_not_world_winners_or_action_values() {
        // Two trees prefer action zero by one vote each. The third
        // strongly prefers one, which wins on total visits.
        assert_eq!(vote(&[3 + 3, 2 + 2 + 5], &[0.9, 0.1]), 1);
        assert_eq!(vote(&[4, 4], &[0.1, 0.9]), 1);
        assert_eq!(vote(&[4, 4], &[0.5, 0.5]), 0);
    }

    #[test]
    fn native_tree_visits_are_balanced_and_only_use_search_rng() {
        let net = model();
        let mut g = game(1024);
        let mut control = g.clone();
        let mut rng = ChaCha8Rng::seed_from_u64(582);
        let mut copy = rng.clone();
        let d = net.pimc_decision(&g, &mut rng, 50, None, None).unwrap();
        assert_eq!(d.stop, PimcStop::Budget);
        assert!(d.max_depth >= 3);
        assert_eq!(d.visits.iter().sum::<u32>(), 48);
        for w in &d.per_world {
            assert_eq!(w.iter().sum::<u32>(), 16);
        }
        for (i, v) in d.visits.iter().enumerate() {
            assert_eq!(*v, d.per_world.iter().map(|w| w[i]).sum::<u32>());
        }
        assert_eq!(d.choice, net.choose(&g, &mut copy, 48));
        assert_eq!(rng, copy);
        g.step(d.choice).unwrap();
        control.step(d.choice).unwrap();
        assert_eq!(
            serde_json::to_vec(&g.observe()).unwrap(),
            serde_json::to_vec(&control.observe()).unwrap()
        );
    }

    #[test]
    fn hidden_list_changes_cannot_affect_posterior_or_fallback_choices() {
        let net = model();
        let g = game(1024);
        let fire: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        let water: Deck =
            serde_json::from_str(include_str!("../../../decks/en-water.json")).unwrap();
        let mut lists = [&fire; 2];
        lists[1 - g.actor()] = &water;
        let other = Game::new(catalog(), lists, 42, 1024).unwrap();
        let pool = DeckBelief::new(catalog(), &[water, fire]).unwrap();
        for budget in [0, 24] {
            let mut rng = ChaCha8Rng::seed_from_u64(184);
            let mut copy = rng.clone();
            let a = net
                .pimc_decision(&g, &mut rng, budget, None, Some(&pool))
                .unwrap();
            let b = net
                .pimc_decision(&other, &mut copy, budget, None, Some(&pool))
                .unwrap();
            assert_eq!(a, b);
            assert_eq!(a.visits.iter().sum::<u32>(), budget as u32);
            assert_eq!(rng, copy);
        }
    }

    #[test]
    fn interrupted_or_capped_simulations_never_create_training_targets() {
        let net = model();
        let mut rng = ChaCha8Rng::seed_from_u64(582);
        let d = net.pimc_search(&game(1024), &mut rng, 48, Some(Instant::now()), None);
        assert_eq!(d.stop, PimcStop::Deadline);
        assert!(d.visits.is_empty());
        let d = net.pimc_search(&game(1), &mut rng, 48, None, None);
        assert_eq!(d.stop, PimcStop::Truncated);
        assert_eq!(d.visits.iter().sum::<u32>(), 0);
    }
}
