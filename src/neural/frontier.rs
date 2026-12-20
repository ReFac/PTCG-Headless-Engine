//! Paired, open-list policy improvement with a shared, role-based value head.
//! Root actions are compared under the same hand, future draws, horizon and
//! opponent policy. A branch sees only the observation of its current actor.
mod action_value;
mod adaptive;
mod belief;
mod pimc;
mod puct;
pub use belief::DeckBelief;
pub use pimc::{PimcDecision, PimcStop};
mod charge;
mod combo;
pub mod continuation;
mod conversion;
pub(super) mod damage;
mod development;
mod initiative;
mod long_range;
mod racing;
pub(super) mod repetition;
mod router;
mod strong_rollout;
mod tempo;
mod valuation;
use router::Route;

use super::{
    frontier_tactics,
    frontier_value::{public_plans, FrontierValue},
    response,
    search::best,
    strategy, DeckPlan, Master,
};
use crate::{
    game::{Observation, Phase},
    Catalog, Game,
};
use rand::Rng;
use std::{
    path::Path,
    time::{Duration, Instant},
};

// Leave room for mandatory continuations of an unusually long combo.
// Below 5% use the policy directly. Never extend the caller's clock.
fn paced_budget(maximum: usize, left: Duration, limit: Duration) -> usize {
    let pct = 100 * left.as_nanos() / limit.as_nanos().max(1);
    match pct {
        0..=4 => 0,
        5..=14 => maximum.min(32),
        15..=29 => maximum.min(80),
        30..=49 => maximum.min(160),
        50..=69 => maximum.min(256),
        _ => maximum,
    }
}

pub struct Frontier {
    master: Master,
    preview: Option<crate::environment::Preview>,
    value: FrontierValue,
    valuation: Option<valuation::Valuation>,
    router: Option<Box<router::Router>>,
    action_value: Option<Box<action_value::ActionValue>>,
    variant: u8,
    custom_policy: bool,
    mentor: Option<(Box<super::mentor::Mentor>, f32)>,
    relations: Option<(Box<super::relations::Relations>, f32)>,
    long_range: Option<usize>,
    rerank: Option<Box<super::relations::Relations>>,
}

/// Remember only the immediate continuation of the acting bot's own
/// selection. A timeout, extra action or change of player cancels the plan.
#[derive(Default)]
pub(super) struct Line(Option<(usize, u32, u32)>);

impl Line {
    fn choose(&mut self, g: &Game<'_>, o: &Observation<'_>) -> Option<usize> {
        let cards = &g.catalog().cards;
        if self.0.take() == Some((o.actor, o.turn, o.steps)) && o.phase == Phase::Main {
            return combo::follow_up(cards, o);
        }
        let i = combo::choose(cards, o)?;
        if matches!(o.pending, Some(crate::game::Pending::Item(_))) {
            self.0 = Some((o.actor, o.turn, o.steps + 1));
        }
        Some(i)
    }
}

impl Frontier {
    /// Load all dependencies from the same checkpoint directory. The old
    /// actors have separate loaders and never consult the new checkpoint.
    pub fn load(c: &Catalog, region: &str, planning: &Path) -> Result<Self, String> {
        Self::load_with_value(
            c,
            region,
            planning,
            &planning.with_file_name("frontier.json"),
        )
    }

    pub(crate) fn load_with_value(
        c: &Catalog,
        region: &str,
        planning: &Path,
        value_path: &Path,
    ) -> Result<Self, String> {
        if c.standard_region() != Some(region) {
            return Err("frontier catalog mismatch".into());
        }
        let sibling = |role: &str| planning.with_file_name(format!("{role}-{region}.json"));
        let mut master = Master::load_league(
            c,
            &planning.with_file_name("transfer.bin"),
            planning,
            &sibling("hand"),
        )?;
        master.install_leaf(&sibling("leaf"))?;
        master.install_response(&sibling("rival"))?;
        let value = FrontierValue::load(value_path, region)?;
        let preview = c.environment().preview;
        value.check_environment(preview)?;
        Ok(Self {
            master,
            preview,
            value,
            valuation: None,
            router: None,
            action_value: None,
            variant: 0,
            custom_policy: false,
            mentor: None,
            relations: None,
            long_range: None,
            rerank: None,
        })
    }

    /// Early development is well represented in demonstration data. Later
    /// board states are more diverse, so defer increasingly to direct search.
    fn mentor_weights(&self, o: &Observation<'_>) -> (f32, f32) {
        let Some((_, base)) = &self.mentor else {
            return (0., 0.);
        };
        let own = &o.boards[o.actor];
        let scale = if o.turn <= 2 {
            1.
        } else if o.turn <= 4 {
            0.55
        } else if own.prize_count <= 2 || o.boards[1 - o.actor].prize_count <= 2 {
            0.05
        } else {
            0.20
        };
        // A stronger mentor changes candidate generation. Don't let it also
        // drown out the evidence from the paired comparisons.
        let prior = if self.variant == 21 {
            base.min(1.5)
        } else {
            *base
        };
        (*base * scale, prior * scale)
    }

    /// Opt into the Chinese demonstration network and development heuristics.
    /// Strength zero leaves only the development heuristics enabled.
    pub fn with_mentor(mut self, path: &Path, strength: f32) -> Result<Self, String> {
        let region = self
            .master
            .hand_network()
            .and_then(|h| h.region())
            .ok_or("missing region")?;
        if !(0.0..=8.0).contains(&strength) || matches!(self.variant, 1 | 2 | 11..=13) {
            return Err("mentor requires paired search with strength 0..8".into());
        }
        self.mentor = Some((
            Box::new(super::mentor::Mentor::load(path, region)?),
            strength,
        ));
        Ok(self)
    }

    /// Screen root actions at normal depth, then compare the finalists
    /// through up to `turns` turns of our own and the opponent's replies.
    pub fn with_long_range(mut self, turns: usize) -> Result<Self, String> {
        if !(5..=10).contains(&turns) || matches!(self.variant, 1 | 2 | 11..=13) {
            return Err("long-range search requires paired search and 5..10 turns".into());
        }
        self.long_range = Some(turns);
        Ok(self)
    }

    /// Add a relation-aware policy prior before root candidate elimination.
    pub fn with_relations(mut self, path: &Path, strength: f32) -> Result<Self, String> {
        if !(0.0..=8.0).contains(&strength) || self.is_pimc() {
            return Err("relations require non-PIMC search with strength 0..8".into());
        }
        let region = self
            .master
            .hand_network()
            .and_then(|h| h.region())
            .ok_or("missing region")?;
        self.relations = Some((
            Box::new(super::relations::Relations::load(path, region)?),
            strength,
        ));
        Ok(self)
    }

    /// Keep the search prior frozen. Apply the learned change only to
    /// completed finalist comparisons, without duplicating the policy prior.
    pub fn with_reranker(mut self, path: &Path) -> Result<Self, String> {
        if self.router.is_some() || self.action_value.is_some() {
            return Err("decision router and action values exclude finalist reranking".into());
        }
        if self.long_range.is_none() || self.relations.is_none() {
            return Err("finalist policy requires long-range search and an anchor policy".into());
        }
        let region = self
            .master
            .hand_network()
            .and_then(|h| h.region())
            .ok_or("missing region")?;
        self.rerank = Some(Box::new(super::relations::Relations::load(path, region)?));
        Ok(self)
    }

    /// Replace only the value head, keeping the regional networks frozen.
    pub fn with_value(mut self, path: &Path, region: &str) -> Result<Self, String> {
        if self.master.hand_network().and_then(|h| h.region()) != Some(region) {
            return Err("frontier planner and value region mismatch".into());
        }
        self.value = FrontierValue::load(path, region)?;
        self.value.check_environment(self.preview)?;
        Ok(self)
    }

    /// A search student replaces the regional planner. install_league
    /// deliberately drops the old teacher's leaf and response networks.
    /// Never allow that actor to switch back to the paired controller.
    pub fn with_pimc_policy(mut self, path: &Path, region: &str) -> Result<Self, String> {
        if !self.is_pimc() {
            return Err("a PIMC policy requires search variant 11, 12 or 13".into());
        }
        let net = super::league::League::load_for(path, region)?;
        let teacher = self.master.league.as_ref().ok_or("missing base planner")?;
        if !net.has_planning() || net.registered != teacher.registered {
            return Err("PIMC policy requires matching registered components".into());
        }
        self.master.install_league(net)?;
        self.custom_policy = true;
        Ok(self)
    }

    /// 0 is the original controller, 1 uses paired racing, and 2 also
    /// follows endgames further and checks terminal tactics at the leaf.
    /// 3 and 4 use the original paired controller with exchange-aware
    /// valuation. 4 also favors converting available knockouts in rollouts.
    /// 5 combines 3 with a per-seat repetition guard in check_frontier.
    /// 6 uses the original positional evaluator with complete tactical
    /// certificates at rollout nodes and the same per-seat guard as 5.
    /// 7 adds ordered peeks and effect choices to the original planner with
    /// the repetition guard. 8 combines these changes with 6.
    /// 9 diversifies the root player's continuations. 10 uses 7 and
    /// coordinates Academy, a donor card and the following copy attack.
    /// 11 uses three independent PUCT trees with terminal rollouts.
    /// 12 mixes their rollouts equally with the shared value network.
    /// 13 tests the same terminal-rollout tree with the tactical action
    /// prior and proven-win check from the local planner.
    /// 14 alternates valuation before and after our next turn. 15 averages
    /// observations across a complete exchange, with tactical rollouts.
    /// 16 uses 14 in mainland play and 15 in English play.
    /// 17 uses separate rival turns in the two rollout styles, avoiding
    /// correlated style switches on both sides of the same sampled deal.
    /// 18 estimates variable damage during play, diversifies payments
    /// and reserves extended forecasts for attacks and prize races.
    /// 19 accounts for energy shared across the board when choosing
    /// attachments, pivots and targets, including in short forecasts.
    /// 20 conditions resolution samples on the inferred hand, diversifies
    /// short comparisons and honors tactical certificates at short leaves.
    /// 21 also checks setup into fuel attacks and revisits the best lines
    /// across a fresh information window or a forced change of Active.
    /// 24 starts from 20, adds the combo proof and values evolution
    /// readiness and energy reserves for attacks paid from hand.
    /// 26 can also use a distilled policy on sampled continuations.
    pub fn with_search_variant(mut self, variant: u8) -> Result<Self, String> {
        if (variant > 21 && !matches!(variant, 24 | 26))
            || (self.valuation.is_some() && variant < 20)
            || (self.continuation().is_some() && variant != 26)
            || (self.router.is_some() && variant != 21)
            || (self.action_value.is_some() && variant != 20)
            || (self.relations.is_some() && matches!(variant, 11..=13))
            || ((self.mentor.is_some() || self.long_range.is_some())
                && matches!(variant, 1 | 2 | 11..=13))
        {
            return Err(format!("unknown Frontier search variant {variant}"));
        }
        if self.custom_policy && !(11..=13).contains(&variant) {
            return Err("a PIMC policy cannot be used with paired search".into());
        }
        self.variant = if variant == 16 {
            match self.master.hand_network().and_then(|hand| hand.region()) {
                Some("zh-CN") => 14,
                Some("en") => 15,
                _ => return Err("missing regional search profile".into()),
            }
        } else {
            variant
        };
        Ok(self)
    }

    pub(super) fn guards_repetition(&self) -> bool {
        self.variant >= 5
    }

    pub(super) fn planned(&self, g: &Game<'_>, line: &mut Line) -> Option<usize> {
        if !matches!(self.variant, 10 | 15) {
            return None;
        }
        let i = line.choose(g, &g.observe())?;
        if let Some(win) = g.proven_win(512) {
            line.0 = None;
            return Some(win);
        }
        Some(i)
    }

    pub fn base(&self) -> &Master {
        &self.master
    }

    pub fn choose(&self, g: &Game<'_>, rng: &mut impl Rng, budget: usize) -> usize {
        self.search(g, rng, budget, None, None, None)
    }

    /// Training only. Both seats use the rollout controller between sampled
    /// roots. At a selected root, run the full planner, including long-range
    /// screening during development. A proven win is never randomized.
    pub fn league_move(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        budget: usize,
        explore: bool,
    ) -> (usize, Vec<(usize, f32)>) {
        if budget == 0 {
            let o = g.observe();
            if o.actions.len() <= 1 {
                return (0, vec![]);
            }
            let cards = &g.catalog().cards;
            let plan = &public_plans(g)[o.actor];
            if let Some(net) = self.continuation() {
                if o.turn > 0 && o.actions.len() <= 48 {
                    return (net.choose(cards, &o, plan), vec![]);
                }
            }
            let mut v = strategy::scores(cards, &o, plan);
            frontier_tactics::adjust(cards, &o, plan, &mut v, false, false);
            if self.mentor.is_some() {
                strong_rollout::choose(cards, &o, plan, &mut v, self.variant >= 18, false);
                development::adjust(cards, &o, plan, &mut v, false);
                conversion::adjust(cards, &o, plan, &mut v, false);
            }
            if matches!(self.variant, 24 | 26) {
                tempo::adjust(cards, &o, plan, &mut v, false);
            }
            return (best(v.into_iter()), vec![]);
        }
        let mut finalists = vec![];
        let leader = self.search(g, rng, budget, None, Some(&mut finalists), None);
        if !explore {
            finalists.clear();
        }
        (leader, finalists)
    }

    /// Optional time-aware play. Budget and remaining time are per policy.
    /// Finish the current set of paired evaluations before reconsidering time.
    /// The caller still owns the hard timeout and any forfeited turn.
    pub fn choose_paced(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        maximum: usize,
        left: Duration,
        limit: Duration,
    ) -> usize {
        let budget = if self.continuation().is_some_and(|p| p.adaptive) {
            let pct = 100 * left.min(limit).as_nanos() / limit.as_nanos().max(1);
            // Preserve enough time for a late payment, gust or promotion.
            // The hard limit and the deadline for a single choice are unchanged.
            maximum.min(match pct {
                0..=4 => 0,
                5..=11 => 48,
                12..=19 => 192,
                20..=34 => 448,
                35..=49 => 896,
                50..=64 => 1536,
                65..=79 => 2304,
                _ => 4096,
            })
        } else {
            paced_budget(maximum, left.min(limit), limit)
        };
        self.search(
            g,
            rng,
            budget,
            Instant::now().checked_add(left.min(limit) / 4),
            None,
            None,
        )
    }

    fn paired_logits(&self, g: &Game<'_>, o: &Observation<'_>, plans: &[DeckPlan; 2]) -> Vec<f32> {
        let cards = &g.catalog().cards;
        let root = o.actor;
        let mut pred = self.master.actor_prediction(g, o);
        self.master.rerank(g, o, &mut pred);
        let peak = pred.moves.iter().map(|m| m.p).fold(0., f32::max);
        let mut scores: Vec<_> = pred
            .moves
            .iter()
            .map(|m| {
                if m.p == 0. {
                    -100.
                } else {
                    (m.p / peak).max(1e-6).ln()
                }
            })
            .collect();
        if o.turn > 0 {
            strategy::adjust(cards, o, &plans[root], &mut scores);
        }
        frontier_tactics::adjust(
            cards,
            o,
            &plans[root],
            &mut scores,
            true,
            matches!(self.variant, 19 | 26),
        );
        if o.phase == Phase::Bonus || (o.phase == Phase::Setup && !o.boards[root].field.is_empty())
        {
            return scores;
        }
        // Add tactical alternatives missed by the frozen 12-option policy,
        // without treating all other discard permutations as distinct plans.
        if o.turn > 0 && scores.len() > 12 {
            let mut extra = strategy::scores(cards, o, &plans[root]);
            frontier_tactics::adjust(
                cards,
                o,
                &plans[root],
                &mut extra,
                false,
                matches!(self.variant, 19 | 26),
            );
            if self.mentor.is_some() {
                development::adjust(cards, o, &plans[root], &mut extra, false);
                conversion::adjust(cards, o, &plans[root], &mut extra, false);
            }
            let high = extra.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let mut added = 0;
            for i in super::league::diverse(&extra, &o.actions, 12) {
                if scores[i] < -90. && extra[i] >= high - 12. && added < 3 {
                    scores[i] = -3.5 + 0.35 * (extra[i] - high);
                    added += 1;
                }
            }
        }
        let top = scores[best(scores.iter().copied())];
        for x in &mut scores {
            if *x > -90. {
                *x = (*x - top).clamp(-18., 0.) * if o.turn == 0 { 0.25 } else { 0.42 };
            }
        }
        scores
    }

    fn root_scores(
        &self,
        g: &Game<'_>,
        o: &Observation<'_>,
        plans: &[DeckPlan; 2],
        route: Route,
    ) -> (Vec<f32>, f32) {
        let mut scores = self.paired_logits(g, o, plans);
        let (mut weight, prior_weight) = self.mentor_weights(o);
        if route == Route::Legacy {
            weight = prior_weight;
        }
        if let Some((net, _)) = &self.mentor {
            net.blend(&g.catalog().cards, o, plans, &mut scores, weight);
            development::adjust(&g.catalog().cards, o, &plans[o.actor], &mut scores, true);
            conversion::adjust(&g.catalog().cards, o, &plans[o.actor], &mut scores, true);
        }
        if let Some((net, strength)) = &self.relations {
            let strength = if route == Route::Legacy {
                strength.min(2.)
            } else {
                *strength
            };
            net.blend(&g.catalog().cards, o, plans, &mut scores, strength);
        }
        if matches!(self.variant, 19 | 26) {
            if let Some(i) = charge::preferred(&g.catalog().cards, o) {
                scores[i] = scores[best(scores.iter().copied())] + 1.;
            }
        }
        if matches!(self.variant, 24 | 26) {
            tempo::adjust(&g.catalog().cards, o, &plans[o.actor], &mut scores, true);
        }
        // The student also ranks payments or targets outside the frozen
        // policy's top twelve. Only restore legal choices in this observation.
        if let Some(net) = self
            .continuation()
            .filter(|p| p.plan_depth > 0 && o.turn > 0 && o.actions.len() <= 128)
        {
            let policy: Vec<_> = net.logits(&g.catalog().cards, o, &plans[o.actor]).collect();
            let peak = policy[best(policy.iter().copied())];
            let top = scores[best(scores.iter().copied())];
            for (v, z) in scores.iter_mut().zip(policy) {
                let dist = (z - peak).max(-8.);
                if *v > -90. {
                    *v = top + 0.60 * (*v - top).max(-9.) + 0.55 * dist;
                } else if dist >= -1.2 {
                    *v = top - 2. + dist;
                }
            }
        }
        (scores, prior_weight)
    }

    fn search(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        budget: usize,
        deadline: Option<Instant>,
        finalists: Option<&mut Vec<(usize, f32)>>,
        forced: Option<Route>,
    ) -> usize {
        let o = g.observe();
        if o.actions.len() == 1 {
            return 0;
        }
        if budget == 0 {
            return self.master.policy(g);
        }
        if self.is_pimc() {
            return self.pimc_search(g, rng, budget, deadline, None).choice;
        }
        let proof_budget = if self.mentor.is_some() && o.boards[o.actor].prize_count <= 2 {
            (budget * 3).clamp(96, 1536)
        } else {
            budget.clamp(12, 512)
        };
        if self.variant >= 18 {
            if let Some(i) = g.proven_resource_win_for(&o.actions, proof_budget.min(24)) {
                return i;
            }
        }
        let proof = if matches!(self.variant, 21 | 24 | 26) {
            g.proven_combo_win(proof_budget)
        } else {
            g.proven_win(proof_budget)
        };
        if let Some(i) = proof {
            return i;
        }
        let plans = public_plans(g);
        let route = match (&self.router, forced) {
            (_, Some(mode)) => mode,
            (Some(router), None) if o.turn > 0 => router.select(&self.router_input(g, &o, &plans)),
            _ => Route::Static,
        };
        if forced.is_none() && finalists.is_none() && matches!(route, Route::Value | Route::Expand)
        {
            if let Some(router) = self.router.as_ref().filter(|r| r.review) {
                return self.review_action(g, rng, budget, deadline, route, router);
            }
        }
        // The paired treatment experiment found a broad first-turn advantage.
        if self.variant == 26 && o.phase == Phase::ChooseFirst {
            if let Some(i) = o
                .actions
                .iter()
                .position(|a| matches!(a, crate::Action::First { go_first: true }))
            {
                return i;
            }
        }
        let (scores, prior_weight) = self.root_scores(g, &o, &plans, route);
        let budget = route.budget(budget);
        if o.phase == Phase::Bonus
            || (self.variant != 26
                && o.phase == Phase::Setup
                && !o.boards[o.actor].field.is_empty())
        {
            return best(scores.into_iter());
        }
        let prior = self
            .continuation()
            .and_then(|net| net.hand.as_ref())
            .or_else(|| self.master.hand_network())
            .expect("validated hand model")
            .prepare(g);
        let mut strata = self
            .continuation()
            .filter(|p| p.stratified)
            .map(|_| super::hand::Strata::default());
        let mut batch = 0;
        let sample = || {
            if deadline.is_some_and(|end| Instant::now() >= end) {
                return None;
            }
            let w = match o.phase {
                _ if matches!(self.variant, 15 | 17) => g.pimc_world(&prior, rng),
                Phase::Resolve if self.variant >= 20 => g.forecast_resolution_world(&prior, rng),
                Phase::Setup if self.variant == 26 => g.pimc_world(&prior, rng),
                Phase::ChooseFirst | Phase::Setup => g.opening_world(rng),
                Phase::Resolve if self.variant >= 7 => g.extended_resolution_world(rng),
                Phase::Resolve => g.resolution_world(rng),
                _ => match strata.as_mut() {
                    Some(group) => prior.stratified(g, rng, group),
                    None => prior.sample(g, rng),
                },
            }?;
            if w.legal() != o.actions {
                return None;
            }
            batch += 1;
            Some((w, batch))
        };
        // The response controller spends a fixed maximum number of complete
        // branch evaluations. Branch length depends on the decision, not score.
        let q = self.action_value.as_deref().filter(|net| {
            net.enabled()
                && o.turn > 0
                && finalists.is_none()
                && budget >= 160 + action_value::RESERVE
        });
        let reserved = if q.is_some() {
            action_value::RESERVE
        } else {
            0
        };
        let mut probes = q.map(|_| vec![action_value::Probe::default(); scores.len()]);
        let nested = self
            .continuation()
            .filter(|net| net.adaptive && budget >= 384 && o.turn > 0 && finalists.is_none());
        let relative = self.continuation().is_some_and(|p| p.relative);
        let allocate = self.continuation().is_some_and(|p| p.allocation);
        let mut pending = adaptive::PairedBackup::default();
        let mut branches = std::collections::HashMap::<adaptive::Edge, adaptive::Follow>::new();
        let mut node_ids = std::collections::HashMap::<(usize, usize), usize>::new();
        let mut rollout = |(world, n): &(Game<'_>, usize), i: usize, turns, stop| {
            let mut b = world.clone();
            b.apply(o.actions[i].clone());
            // Grow one same-turn line per sampled world. Each (parent, action)
            // has an independent observation guard. Never merge hands, private
            // reveals, changed menus or a reply made by the other seat.
            if relative {
                pending.begin(*n, &mut branches);
            }
            let mut path: adaptive::Path = [((0, 0), 0); 6];
            let mut len = 0;
            if let Some(net) = nested.filter(|_| turns == 0) {
                let mut edge = (0, i);
                let max_depth = net.plan_depth.max(1);
                for _ in 0..max_depth + if allocate { 4 } else { 0 } {
                    if b.outcome().is_some() || b.turn() != o.turn || b.actor() != o.actor {
                        break;
                    }
                    if len >= max_depth {
                        break;
                    }
                    let mut next = b.observe();
                    // An obligatory continuation does not require a bandit arm.
                    // Respect seat/turn transitions and cap forced chains too.
                    if allocate && next.actions.len() == 1 {
                        b.apply(next.actions.pop().unwrap());
                        continue;
                    }
                    let Some((index, action)) = branches
                        .entry(edge)
                        .or_default()
                        .choice(&b, &next, net, &plans)
                    else {
                        break;
                    };
                    if b.proven_resource_win_for(&next.actions, 16).is_some()
                        || ((next.boards[o.actor].prize_count <= 2
                            || next.boards[1 - o.actor].field.len() == 1)
                            && b.proven_win(16).is_some())
                    {
                        break;
                    }
                    b.apply(next.actions[action].clone());
                    path[len] = (edge, index);
                    len += 1;
                    if net.plan_depth > 1 {
                        let id = node_ids.len() + 1;
                        edge = (*node_ids.entry(edge).or_insert(id), action);
                    }
                }
            }
            let v = self.forecast(&mut b, &o, &plans, (*n, turns, route), stop)?;
            if relative && turns == 0 {
                pending.record(&path[..len], v);
            } else {
                for &(edge, j) in &path[..len] {
                    branches.get_mut(&edge).unwrap().back_up(j, v);
                }
            }
            if turns == 0 {
                if let Some(rows) = probes.as_mut() {
                    rows[i].add(v);
                }
            }
            Some(v)
        };
        // Rebuild the shortlist from this observation. Never replay a target
        // or payment chosen under a hypothetical draw in an earlier search.
        let horizon = self.long_range.filter(|_| {
            (o.phase == Phase::Main
                && (finalists.is_some() || self.variant < 18 || long_range::critical(&o)))
                || (matches!(self.variant, 21 | 26)
                    && route != Route::Legacy
                    && long_range::reconsider(&o))
                || route == Route::Expand
        });
        if budget >= 192
            && self.continuation().is_some_and(|p| p.adaptive)
            && finalists.is_none()
            && self.rerank.is_none()
        {
            return adaptive::select(
                &scores,
                &o.actions,
                budget,
                horizon,
                (
                    if relative {
                        0.005 + prior_weight * 0.010
                    } else if self.continuation().is_some_and(|p| p.plan_depth > 0) {
                        0.003 + prior_weight * 0.005
                    } else {
                        0.004 + prior_weight * 0.012
                    },
                    allocate,
                ),
                sample,
                |w, i, depth| rollout(w, i, depth, deadline),
            );
        }
        if let Some(turns) = horizon {
            let mut shortlist = Vec::new();
            let actor = self.rerank.as_ref().filter(|_| finalists.is_none());
            let record =
                finalists.or_else(|| (actor.is_some() || q.is_some()).then_some(&mut shortlist));
            let leader = long_range::select(
                &scores,
                long_range::Menu::new(&o.actions, self.variant >= 18)
                    .record(record)
                    .reserve(reserved),
                budget,
                turns,
                if relative {
                    0.005 + prior_weight * 0.010
                } else if self.continuation().is_some_and(|p| p.plan_depth > 0) {
                    0.003 + prior_weight * 0.005
                } else {
                    0.004 + prior_weight * 0.012
                },
                sample,
                |w, i, depth| {
                    let value = rollout(w, i, depth, deadline)?;
                    (!deadline.is_some_and(|end| Instant::now() >= end)).then_some(value)
                },
            );
            if let (Some(actor), Some((anchor, _))) = (actor, &self.relations) {
                if shortlist.len() >= 2 && !deadline.is_some_and(|end| Instant::now() >= end) {
                    return long_range::rerank(g, leader, &shortlist, anchor, actor);
                }
            }
            if let (Some(net), Some(probes)) = (q, &probes) {
                return net.choose(self, rng, g, leader, &shortlist, &scores, probes, deadline);
            }
            return leader;
        }
        if self.mentor.is_some() {
            let mut shortlist = Vec::new();
            let stop = q.and(deadline);
            let leader = response::weighted_recorded(
                &scores,
                (budget, reserved),
                if relative {
                    0.005 + prior_weight * 0.010
                } else if self.continuation().is_some_and(|p| p.plan_depth > 0) {
                    0.003 + prior_weight * 0.005
                } else {
                    0.004 + prior_weight * 0.012
                },
                |order, width| {
                    if self.variant >= 20 {
                        long_range::Menu::new(&o.actions, true).finalists(order, width);
                    } else {
                        order.truncate(width);
                    }
                },
                sample,
                |w, i| rollout(w, i, 0, stop),
                q.map(|_| &mut shortlist),
            );
            if let (Some(net), Some(probes)) = (q, &probes) {
                return net.choose(self, rng, g, leader, &shortlist, &scores, probes, deadline);
            }
            return leader;
        }
        let eval = |w: &(Game<'_>, usize), i| {
            rollout(w, i, 0, None).expect("uninterrupted short forecast")
        };
        if self.variant == 0 || self.variant >= 3 {
            response::select(&scores, budget, sample, eval)
        } else {
            racing::select(&scores, budget, sample, eval)
        }
    }

    fn forecast(
        &self,
        g: &mut Game<'_>,
        initial: &Observation<'_>,
        plans: &[DeckPlan; 2],
        (n, turns, route): (usize, usize, Route),
        stop: Option<Instant>,
    ) -> Option<f32> {
        let root = initial.actor;
        let start = initial.turn;
        let deep = turns != 0;
        let relative = self.continuation().is_some_and(|p| p.relative);
        let exchanges = self.continuation().is_some_and(|p| p.exchanges);
        let horizon = if deep {
            // The first-player choice has already been applied on this branch.
            let first = initial.first.unwrap_or_else(|| g.observe().first.unwrap());
            long_range::horizon(start, first, root, turns)
        } else if start == 0 {
            5
        } else {
            let owner = initial.first.unwrap() ^ ((start - 1) as usize & 1);
            let next = start + if owner == root { 2 } else { 1 };
            // Respond through the next own draw. Add a second exchange
            // after the initial, noisier candidate elimination.
            if self.continuation().is_some_and(|p| p.allocation)
                && initial.boards.iter().any(|b| b.prize_count <= 3)
            {
                // Close prize races always include the opponent's reply.
                // Half the worlds also include the following exchange.
                next + if matches!(n % 8, 1 | 2 | 5 | 7) { 2 } else { 0 }
            } else if relative {
                // Bootstrap before the reply in some worlds. The opponent
                // sees only its own simulated hand when evaluating a leaf.
                match n % 8 {
                    1 | 5 if owner == root => start + 1,
                    2 | 7 => next + 2,
                    _ => next,
                }
            } else if self.continuation().is_some_and(|p| p.plan_depth > 0) {
                // Most branches bootstrap at the next own draw, the same
                // horizon used by the calibrated value head. A quarter play
                // another full exchange. The independent long race remains.
                next + if n % 4 == 2 { 2 } else { 0 }
            } else if self.variant == 14 {
                // For each opponent style, two worlds include our reply
                // and one stops after the draw, in each six-world block.
                next + u32::from(n % 3 != 2)
            } else if matches!(self.variant, 15 | 17) {
                next + 1
            } else if self.variant == 2 && initial.boards.iter().any(|b| b.prize_count <= 2) {
                // Sample a third exchange in close games. Pair both rival
                // styles at every horizon, including the first two draws.
                next + [0, 2, 4, 2][((n - 1) / 2) % 4]
            } else if matches!(self.variant, 1 | 2) {
                next + if (n - 1) % 6 >= 2 { 2 } else { 0 }
            } else {
                next + if n > 5 && n % 3 != 1 { 2 } else { 0 }
            }
        };
        let rival = self
            .master
            .response
            .as_deref()
            .expect("validated rival model");
        let mut checked = None;
        let mut trace = Exchange::new(start);
        let mut line = Line::default();
        let mut guard = super::TurnGuard::default();
        // A turn may contain many individual card and payment selections.
        // Bound even pathological loops independently of the game step cap.
        let steps = if deep { 32 + turns * 36 } else { 64 };
        for _ in 0..steps {
            if g.outcome().is_some() || g.turn() >= horizon {
                break;
            }
            if stop.is_some_and(|end| Instant::now() >= end) {
                return None;
            }
            let mut o = g.observe();
            let cards = &g.catalog().cards;
            let p = &plans[o.actor];
            if exchanges && o.phase == Phase::Main && start > 0 {
                // Bootstrapped values see only the acting observation. Score
                // each full turn once. A terminal result or proof supersedes
                // all heuristic evaluations, including other turn starts.
                trace.record(o.turn, horizon, || {
                    let sign = if o.actor == root { 1. } else { -1. };
                    sign * self.value.value(cards, &o, plans)
                });
            } else if matches!(self.variant, 15 | 17) && start > 0 {
                trace.record(o.turn, horizon, || {
                    let side = if o.actor == root { 1. } else { -1. };
                    let v = self.value.value(cards, &o, plans);
                    if self.variant == 17 {
                        side * v
                    } else {
                        side * (0.45 * v + 0.55 * self.master.evaluate_leaf(g, &o, p))
                    }
                });
            }
            // As for other proofs, this certifies the sampled branch only.
            if self.variant >= 18 && g.proven_resource_win_for(&o.actions, 16).is_some() {
                return Some(if o.actor == root { 1. } else { -1. });
            }
            let finish = if deep || relative || matches!(self.variant, 6 | 8) {
                if let Some(value) = certified(g, &o, root, &mut checked) {
                    return Some(value);
                }
                None
            } else if o.turn > 0
                && o.phase == Phase::Main
                && o.actions.len() > 1
                && (o.boards[o.actor].prize_count <= 2 || o.boards[1 - o.actor].field.len() == 1)
                && o.attack_info.iter().any(|atk| atk.missing == 0)
            {
                let win = g.proven_win(16);
                if self.variant >= 20 && win.is_some() {
                    return Some(if o.actor == root { 1. } else { -1. });
                }
                win
            } else {
                None
            };
            let planned = finish.or_else(|| {
                if matches!(self.variant, 19 | 26) {
                    if let Some(i) = charge::preferred(cards, &o) {
                        return Some(i);
                    }
                }
                if deep || matches!(self.variant, 10 | 15 | 26) {
                    line.choose(g, &o)
                } else {
                    None
                }
            });
            let style = if exchanges {
                schedule_style(n, o.actor == root)
            } else {
                (n - 1) % 4
            };
            let i = if let Some(i) = planned {
                i
            } else if o.actions.len() == 1 {
                0
            } else if let Some(net) = self
                .continuation()
                .filter(|net| o.turn > 0 && o.actions.len() <= 48 && style < net.rate)
            {
                net.choose(cards, &o, p)
            } else if (self.variant != 26 || n % 8 == 0)
                && reply_style(if deep { 9 } else { self.variant }, n, o.actor == root)
            {
                rival.choose(cards, &o, p)
            } else {
                let mut v = strategy::scores(cards, &o, p);
                frontier_tactics::adjust(
                    cards,
                    &o,
                    p,
                    &mut v,
                    false,
                    matches!(self.variant, 19 | 26),
                );
                if deep
                    || matches!(self.variant, 15 | 17)
                    || (matches!(self.variant, 19 | 26) && shared_attacker(cards, &o))
                {
                    strong_rollout::choose(
                        cards,
                        &o,
                        p,
                        &mut v,
                        self.variant >= 18,
                        matches!(self.variant, 19 | 26),
                    );
                }
                if self.mentor.is_some() {
                    development::adjust(cards, &o, p, &mut v, false);
                    conversion::adjust(cards, &o, p, &mut v, false);
                }
                if matches!(self.variant, 24 | 26) {
                    tempo::adjust(cards, &o, p, &mut v, false);
                }
                if self.variant == 4 {
                    initiative::convert(cards, &o, &mut v);
                }
                best(v.into_iter())
            };
            // Only repeatable powers can trigger the reversible-action guard.
            let i = if relative && matches!(o.actions[i], crate::Action::Power { .. }) {
                guard.check(g, i)
            } else {
                i
            };
            g.apply(o.actions.swap_remove(i))
        }
        if let Some(r) = g.outcome() {
            if deep && r.reason == crate::game::Reason::StepLimit {
                return None;
            }
            return Some(f32::from(r.reward()[root]));
        }
        if deep && g.turn() < horizon {
            return None;
        }
        if g.turn() == start {
            return Some(-0.97);
        }
        if g.turn() < horizon {
            return Some(0.);
        }
        let o = g.observe();
        let side = if o.actor == root { 1. } else { -1. };
        // A short proof in a sampled world adjusts that world's score
        // only. It never overrides the public root's proven-win check.
        if self.variant >= 18 && g.proven_resource_win_for(&o.actions, 16).is_some() {
            return Some(side);
        }
        if deep || relative || matches!(self.variant, 6 | 8) {
            if let Some(value) = certified(g, &o, root, &mut checked) {
                return Some(value);
            }
        } else if matches!(self.variant, 2..=5 | 20 | 21 | 24 | 26)
            && (o.boards[o.actor].prize_count <= 2 || o.boards[1 - o.actor].field.len() == 1)
            && g.proven_win(40).is_some()
        {
            return Some(side);
        }
        if let Some(valuation) = self.valuation.as_ref().filter(|_| route != Route::Legacy) {
            let value = match &self.router {
                Some(router) if route != Route::Static => {
                    valuation.dynamic(self, g, &o, plans, router)
                }
                _ => valuation.evaluate(self, g, &o, plans),
            };
            let late = if matches!(self.variant, 24 | 26) {
                tempo::evaluate(&g.catalog().cards, &o, plans, root, side * value)
            } else {
                side * value
            };
            return Some(trace.finish(late));
        }
        let cards = &g.catalog().cards;
        let v = self.value.value(cards, &o, plans) * side;
        let board = |a: usize| {
            let p = &o.boards[a];
            let field = p
                .field
                .iter()
                .enumerate()
                .map(|(i, u)| {
                    let alive = o.max_hp[a][i].saturating_sub(u.damage) as f32;
                    0.00050 * alive
                        + 0.042 * u.energy.len().min(3) as f32
                        + 0.045 * plans[a].priority(u.top())
                })
                .sum::<f32>();
            field.min(1.) - 0.25 * p.prize_count as f32 + 0.026 * p.hand_count.min(8) as f32
                - 0.13 * 4usize.saturating_sub(p.deck_count) as f32
        };
        let difference = board(root) - board(1 - root);
        let positional = if matches!(self.variant, 3..=5) {
            difference + initiative::margin(cards, &o, root)
        } else {
            difference
        };
        let late = 0.25 * v
            + 0.40 * side * self.master.evaluate_leaf(g, &o, &plans[o.actor])
            + 0.35 * positional.tanh();
        let late = if matches!(self.variant, 24 | 26) {
            tempo::evaluate(cards, &o, plans, root, late)
        } else {
            late
        };
        Some(trace.finish(late))
    }
}

fn shared_attacker(cards: &[crate::cards::Card], o: &Observation<'_>) -> bool {
    o.phase == Phase::Main
        && o.boards[o.actor].field.first().is_some_and(|u| {
            cards[u.top()]
                .stats()
                .attacks
                .iter()
                .any(|m| damage::shared_fuel(m.effect))
        })
}

// Use only the first observation of each new turn. A long combination
// cannot earn extra weight by taking more actions. Terminal outcomes bypass
// this approximation entirely.
struct Exchange {
    last: u32,
    sum: f32,
    mass: f32,
}
impl Exchange {
    fn new(last: u32) -> Self {
        Self {
            last,
            sum: 0.,
            mass: 0.,
        }
    }
    fn record(&mut self, turn: u32, horizon: u32, value: impl FnOnce() -> f32) {
        if turn <= self.last || turn >= horizon {
            return;
        }
        self.last = turn;
        let weight = if turn + 1 == horizon { 0.55 } else { 0.22 };
        self.sum += weight * value();
        self.mass += weight;
    }
    fn finish(self, late: f32) -> f32 {
        if self.mass == 0. {
            late
        } else {
            (late + self.sum) / (1. + self.mass)
        }
    }
}

// In the original schedule, the fourth rollout style always occurs at
// the same horizon for both players. Rotate style independently of the
// eight-world horizon schedule, keeping it paired across all actions.
fn schedule_style(world: usize, own: bool) -> usize {
    let i = world - 1;
    (i + i / 8 + if own { 0 } else { 2 }) % 4
}

// Paired worlds share a rollout policy. In 9 and 15, use the learned response
// policy for one in four own continuations, once against each rival style.
fn reply_style(variant: u8, n: usize, own: bool) -> bool {
    if variant == 17 {
        return n % 4 == if own { 1 } else { 3 };
    }
    if own {
        matches!(variant, 9 | 15) && matches!(n % 8, 3 | 4)
    } else {
        n.is_multiple_of(2)
    }
}

/// A certificate already covers the entire line, including any follow-up
/// choice. A greedy rollout could otherwise diverge after the first action.
/// This value only belongs to the single sampled branch being evaluated.
pub(crate) fn certified(
    g: &Game<'_>,
    o: &Observation<'_>,
    root: usize,
    checked: &mut Option<u32>,
) -> Option<f32> {
    if o.turn == 0 || (o.boards[o.actor].prize_count > 3 && o.boards[1 - o.actor].field.len() > 1) {
        return None;
    }
    let probes = match o.phase {
        Phase::Main if *checked != Some(o.turn) => {
            *checked = Some(o.turn);
            64
        }
        Phase::Main if o.attack_info.iter().any(|m| m.missing == 0) => 16,
        Phase::Resolve => 16,
        _ => return None,
    };
    g.proven_win(probes)
        .map(|_| if o.actor == root { 1. } else { -1. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, Deck};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn turn_trace_never_rewards_longer_combinations() {
        let mut trace = Exchange::new(2);
        trace.record(2, 5, || panic!());
        trace.record(3, 5, || -1.);
        trace.record(3, 5, || panic!());
        trace.record(4, 5, || 1.);
        trace.record(5, 5, || panic!());
        assert!((trace.finish(0.5) - 0.83 / 1.77).abs() < 1e-6);
        assert_eq!(Exchange::new(3).finish(-0.1), -0.1);
    }

    #[test]
    fn balanced_response_styles_for_each_horizon() {
        for first in 1..=8 {
            for own in [false, true] {
                let mut seen = [0; 4];
                for n in (first..=32).step_by(8) {
                    seen[schedule_style(n, own)] += 1;
                    assert_ne!(schedule_style(n, own), schedule_style(n, !own));
                }
                assert_eq!(seen, [1; 4]);
            }
        }
    }

    #[test]
    fn mixed_continuations_cover_both_rival_styles() {
        let mut pairs = [[0; 2]; 2];
        for n in 1..=8 {
            pairs[reply_style(9, n, true) as usize][reply_style(9, n, false) as usize] += 1;
            assert!(!reply_style(7, n, true));
        }
        assert_eq!(pairs, [[3, 3], [1, 1]]);
        let mut alternating = [[0; 2]; 2];
        for n in 1..=4 {
            alternating[reply_style(17, n, true) as usize][reply_style(17, n, false) as usize] += 1;
        }
        assert_eq!(alternating, [[2, 1], [1, 0]]);
    }

    #[test]
    fn pacing_respects_search_cap_and_remaining_turn_time() {
        let limit = Duration::from_secs(10);
        for maximum in [0, 7, 128, 256, 512, 1024] {
            let mut before = 0;
            for ms in (0..=10000).step_by(25) {
                let budget = paced_budget(maximum, Duration::from_millis(ms), limit);
                assert!((before..=maximum).contains(&budget));
                before = budget;
            }
            assert_eq!(before, maximum);
        }
        assert_eq!(paced_budget(512, Duration::ZERO, Duration::ZERO), 0);
        assert_eq!(paced_budget(512, Duration::from_secs(1), limit), 32);
        assert_eq!(paced_budget(512, Duration::from_secs(6), limit), 256);
    }

    #[test]
    fn cannot_change_the_planner_region_by_replacing_the_value_head() {
        let dir = project_root().join("models/registered");
        let c = Catalog::standard("en", Default::default()).unwrap();
        let net = Frontier::load(&c, "en", &dir.join("planning-en.json")).unwrap();
        assert!(net.with_value(&dir.join("frontier.json"), "zh-CN").is_err());
    }

    #[test]
    fn choice_depends_on_actor_view_and_search_stream_only() {
        let dir = project_root().join("models/registered");
        for (region, text) in [
            ("zh-CN", include_str!("../../decks/zh-CN-fire.json")),
            ("en", include_str!("../../decks/en-fire.json")),
        ] {
            let c = Catalog::standard(region, Default::default()).unwrap();
            let d: Deck = serde_json::from_str(text).unwrap();
            let net =
                Frontier::load(&c, region, &dir.join(format!("planning-{region}.json"))).unwrap();
            let mut g = Game::new(&c, [&d, &d], 482, 1024).unwrap();
            let mut random = ChaCha8Rng::seed_from_u64(941);
            while g.turn() == 0 {
                let i = net.choose(&g, &mut random, 8);
                g.step(i).unwrap();
            }
            assert!(g.legal().len() > 1);
            let alt = g.sample_world(&mut random).unwrap();
            let before = serde_json::to_vec(&g.observe()).unwrap();
            assert_eq!(before, serde_json::to_vec(&alt.observe()).unwrap());
            assert_eq!(net.variant, 0);
            let mut net = net.with_value(&dir.join("frontier.json"), region).unwrap();
            for variant in (0..=21).chain([24, 26]) {
                net = net.with_search_variant(variant).unwrap();
                if variant == 16 {
                    assert_eq!(net.variant, if region == "en" { 15 } else { 14 });
                }
                let mut other = random.clone();
                let choice = net.choose(&g, &mut random, 24);
                assert_eq!(net.choose(&alt, &mut other, 24), choice);
                assert_eq!(random, other);
                assert_eq!(before, serde_json::to_vec(&g.observe()).unwrap());
                assert_eq!(net.choose(&g, &mut random, 0), net.base().policy(&g));
            }
            assert!(net.with_search_variant(22).is_err());
        }
    }
}
