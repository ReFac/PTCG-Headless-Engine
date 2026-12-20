//! V22. One gate at the acting player's root, a second gate at each
//! simulated leaf. Only training compares all routes and labels their actions.
use super::{best, long_range, public_plans, DeckPlan, Frontier, Game, Observation, Path, Phase};
use crate::Action;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Route {
    Legacy,
    Value,
    Expand,
    Static,
}
const ROUTES: [Route; 3] = [Route::Legacy, Route::Value, Route::Expand];

impl Route {
    pub(super) fn budget(self, limit: usize) -> usize {
        match self {
            Self::Legacy | Self::Value => limit - limit / 4,
            _ => limit,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "[f32; N]: Deserialize<'de>"))]
struct Net<const N: usize> {
    w1: [[f32; N]; 24],
    b1: [f32; 24],
    w2: [[f32; 24]; 3],
    b2: [f32; 3],
}
impl<const N: usize> Net<N> {
    fn valid(&self) -> bool {
        self.w1
            .iter()
            .flatten()
            .chain(&self.b1)
            .chain(self.w2.iter().flatten())
            .chain(&self.b2)
            .all(|v| v.abs() <= 100.)
    }

    fn logits(&self, x: &[f32; N]) -> [f32; 3] {
        let mut y = self.b1;
        for (h, w) in y.iter_mut().zip(&self.w1) {
            *h = (*h + w.iter().zip(x).map(|(a, b)| a * b).sum::<f32>()).tanh();
        }
        let mut z = self.b2;
        for (z, w) in z.iter_mut().zip(&self.w2) {
            *z += w.iter().zip(y).map(|(a, b)| a * b).sum::<f32>();
        }
        z
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Router {
    format: String,
    region: String,
    leaf: Net<16>,
    policy: Net<24>,
    #[serde(skip)]
    counts: [AtomicU64; 3],
    #[serde(skip)]
    pub(super) review: bool,
    #[serde(skip)]
    reviews: [AtomicU64; 2],
}

impl Router {
    pub(super) fn mix(&self, x: &[f32; 16]) -> [f32; 3] {
        let z = self.leaf.logits(x);
        let peak = z.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let e = z.map(|v| (v - peak).exp());
        let sum = e.iter().sum::<f32>();
        e.map(|v| v / sum)
    }

    pub(super) fn select(&self, x: &[f32; 24]) -> Route {
        let i = best(self.policy.logits(x).into_iter());
        self.counts[i].fetch_add(1, Ordering::Relaxed);
        ROUTES[i]
    }
}

impl Frontier {
    /// Install last, after the V21 policy, demonstration and material coefficients.
    pub fn with_router(mut self, path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let router: Box<Router> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if self.variant != 21
            || self.long_range.is_none()
            || self.valuation.is_none()
            || self.relations.is_none()
            || self.mentor.is_none()
            || self.rerank.is_some()
            || self.master.hand_network().and_then(|h| h.region()) != Some("zh-CN")
            || router.format != "decision-gates-v1"
            || router.region != "zh-CN"
            || !router.leaf.valid()
            || !router.policy.valid()
        {
            return Err("invalid V22 router or missing V21 dependencies".into());
        }
        self.router = Some(router);
        Ok(self)
    }

    pub fn router_counts(&self) -> Option<[u64; 3]> {
        self.router
            .as_ref()
            .map(|r| r.counts.each_ref().map(|n| n.load(Ordering::Relaxed)))
    }

    pub(super) fn router_input(
        &self,
        g: &Game<'_>,
        o: &Observation<'_>,
        plans: &[DeckPlan; 2],
    ) -> [f32; 24] {
        let mut x = [0.; 24];
        x[..16].copy_from_slice(&self.leaf_features(g, o, plans).inputs(o.turn));
        let attack = o.actions.iter().any(|a| {
            matches!(
                a,
                Action::Attack { .. } | Action::Borrow { .. } | Action::Copy { .. }
            )
        });
        x[16..].copy_from_slice(&[
            f32::from(o.phase == Phase::Main),
            f32::from(o.phase == Phase::Search),
            f32::from(o.phase == Phase::Promote),
            f32::from(o.phase == Phase::Resolve),
            f32::from(attack),
            f32::from(long_range::critical(o)),
            f32::from(long_range::reconsider(o)),
            o.actions.len().min(32) as f32 / 32.,
        ]);
        x
    }

    /// Candidate generation uses common random numbers. Labels use a fresh
    /// stream, an eight-turn rollout and a fixed V21 evaluator for every action.
    /// No result of this comparison feeds back into the current game.
    pub fn router_example(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        budget: usize,
        worlds: usize,
    ) -> (usize, Option<serde_json::Value>) {
        let o = g.observe();
        if o.turn == 0 || o.actions.len() <= 1 || self.router.is_none() {
            return (self.choose(g, rng, budget), None);
        }
        let seed = rng.gen::<u64>();
        let actions = ROUTES.map(|r| {
            self.search(
                g,
                &mut ChaCha8Rng::seed_from_u64(seed),
                budget,
                None,
                None,
                Some(r),
            )
        });
        let pick = actions[rng.gen_range(0..3)];
        if actions.iter().all(|&i| i == pick) {
            return (pick, None);
        }
        let plans = public_plans(g);
        let (sum, count, _) = self.compare_actions(g, actions, rng.gen(), worlds, None);
        if count == 0 || count < worlds.div_ceil(2) {
            return (pick, None);
        }
        let mean = sum.map(|v| v / count as f32);
        let row = serde_json::json!({"x":self.router_input(g,&o,&plans),"actions":actions,"q":mean,"worlds":count});
        (pick, Some(row))
    }

    pub fn with_router_review(mut self) -> Result<Self, String> {
        self.router
            .as_mut()
            .ok_or("review requires a decision router")?
            .review = true;
        Ok(self)
    }

    /// Counts of recommendations that differed and of accepted changes.
    pub fn review_counts(&self) -> Option<[u64; 2]> {
        self.router
            .as_ref()
            .filter(|r| r.review)
            .map(|r| r.reviews.each_ref().map(|n| n.load(Ordering::Relaxed)))
    }

    /// Both proposals share the seed. Reserve the rest of the budget for
    /// an independent paired comparison. Forced routes never re-enter review.
    pub(super) fn review_action(
        &self,
        g: &Game<'_>,
        rng: &mut impl Rng,
        budget: usize,
        deadline: Option<Instant>,
        route: Route,
        router: &Router,
    ) -> usize {
        if budget < 192 {
            return self.search(g, rng, budget, deadline, None, Some(Route::Legacy));
        }
        let seed = rng.gen();
        let half = budget / 2;
        let propose = |r| {
            self.search(
                g,
                &mut ChaCha8Rng::seed_from_u64(seed),
                half,
                deadline,
                None,
                Some(r),
            )
        };
        let base = propose(Route::Legacy);
        if deadline.is_some_and(|end| Instant::now() >= end) {
            return base;
        }
        let candidate = propose(route);
        if base == candidate || deadline.is_some_and(|end| Instant::now() >= end) {
            return base;
        }
        router.reviews[0].fetch_add(1, Ordering::Relaxed);
        let worlds = (budget - Route::Legacy.budget(half) - route.budget(half)) / 2;
        let (_, n, evidence) =
            self.compare_actions(g, [base, candidate], rng.gen(), worlds, deadline);
        if n >= 8 && evidence.advantage() > 0. {
            router.reviews[1].fetch_add(1, Ordering::Relaxed);
            candidate
        } else {
            base
        }
    }

    fn compare_actions<const N: usize>(
        &self,
        g: &Game<'_>,
        actions: [usize; N],
        seed: u64,
        worlds: usize,
        deadline: Option<Instant>,
    ) -> ([f32; N], usize, long_range::Lead) {
        let mut labels = ChaCha8Rng::seed_from_u64(seed);
        let o = g.observe();
        let plans = public_plans(g);
        let prior = self.master.hand_network().expect("V22 prior").prepare(g);
        let mut sum = [0.; N];
        let mut evidence = long_range::Lead::default();
        let mut count = 0;
        'world: for j in 1..=worlds {
            if deadline.is_some_and(|end| Instant::now() >= end) {
                break;
            }
            let world = match o.phase {
                Phase::Resolve => g.forecast_resolution_world(&prior, &mut labels),
                _ => prior.sample(g, &mut labels),
            };
            let Some(w) = world.filter(|w| w.legal() == o.actions) else {
                continue;
            };
            let mut values = [0.; N];
            for (k, &i) in actions.iter().enumerate() {
                if let Some(old) = actions[..k].iter().position(|&a| a == i) {
                    values[k] = values[old];
                    continue;
                }
                let mut b = w.clone();
                b.apply(o.actions[i].clone());
                let Some(value) =
                    self.forecast(&mut b, &o, &plans, (j, 8, Route::Static), deadline)
                else {
                    continue 'world;
                };
                values[k] = value;
            }
            if deadline.is_some_and(|end| Instant::now() >= end) {
                break;
            }
            count += 1;
            evidence.update(values[1] - values[0]);
            for (total, v) in sum.iter_mut().zip(values) {
                *total += v;
            }
        }
        (sum, count, evidence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, Catalog, Deck};

    #[test]
    fn published_gates_match_python_forward_pass() {
        let path = project_root().join("models/experimental/v22-zh-CN/router.json");
        let r: Router = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let x = [
            0.375,
            -0.125,
            0.5,
            1.,
            1.,
            0.5,
            0.2,
            5. / 6.,
            0.5,
            0.,
            1.,
            0.5,
            0.2,
            5. / 6.,
            0.5,
            0.5,
        ];
        let mut z = [0.; 24];
        z[..16].copy_from_slice(&x);
        z[16..].copy_from_slice(&[1., 0., 0., 0., 1., 1., 0., 0.125]);
        for (v, w) in r
            .mix(&x)
            .into_iter()
            .zip([0.61329806, 0.12614429, 0.26055765])
        {
            assert!((v - w).abs() < 2e-6);
        }
        for (v, w) in r
            .policy
            .logits(&z)
            .into_iter()
            .zip([-0.1372475, -0.17940171, 0.10994484])
        {
            assert!((v - w).abs() < 2e-6);
        }
        assert_eq!(r.select(&z), Route::Expand);
    }

    #[test]
    fn route_limits_never_exceed_pacing() {
        for limit in 0..=1024 {
            for r in ROUTES {
                assert!(r.budget(limit) <= limit);
            }
            assert_eq!(Route::Static.budget(limit), limit);
        }
        assert_eq!(ROUTES.map(|r| r.budget(1024)), [768, 768, 1024]);
    }

    #[test]
    fn observation_and_labels_are_independent_of_hidden_deal() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let d: Deck = serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let dir = project_root().join("models");
        let exp = dir.join("experimental");
        let mut net =
            Frontier::load(&c, "zh-CN", &dir.join("registered/planning-zh-CN.json")).unwrap();
        let mut g = Game::new(&c, [&d, &d], 482, 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(941);
        while g.turn() == 0 {
            g.step(net.choose(&g, &mut rng, 8)).unwrap();
        }
        let alt = g.sample_world(&mut rng).unwrap();
        let policy = exp.join("v21-zh-CN/policy.json");
        net = net
            .with_search_variant(21)
            .unwrap()
            .with_mentor(&exp.join("mentor-zh-CN/policy.json"), 2.)
            .unwrap()
            .with_long_range(6)
            .unwrap()
            .with_value(&exp.join("forecast-zh-CN/frontier.json"), "zh-CN")
            .unwrap()
            .with_valuation(&exp.join("v21-zh-CN/valuation.json"))
            .unwrap()
            .with_relations(&policy, 2.5)
            .unwrap()
            .with_router(&exp.join("v22-zh-CN/router.json"))
            .unwrap();
        let input = |game: &Game<'_>| net.router_input(game, &game.observe(), &public_plans(game));
        assert_eq!(input(&g), input(&alt));
        let mut other = rng.clone();
        assert_eq!(
            net.choose(&g, &mut rng, 18),
            net.choose(&alt, &mut other, 18)
        );
        assert_eq!(net.router_counts().unwrap().into_iter().sum::<u64>(), 2);
        assert_eq!(
            net.router_example(&g, &mut rng, 24, 3),
            net.router_example(&alt, &mut other, 24, 3)
        );
        assert_eq!(rng, other);
        let (sums, count, _) = net.compare_actions(&g, [0, 1, 0], 518, 5, None);
        assert!(count > 0);
        assert_eq!(sums[0], sums[2]);
        let (reversed, count2, _) = net.compare_actions(&alt, [1, 0], 518, 5, None);
        assert_eq!(count, count2);
        assert_eq!(reversed, [sums[1], sums[0]]);
        let (_, count, _) = net.compare_actions(&g, [0, 1], 518, 5, Some(Instant::now()));
        assert_eq!(count, 0);
        assert_eq!(net.review_counts(), None);
        net = net.with_router_review().unwrap();
        assert_eq!(net.review_counts(), Some([0; 2]));
        assert_eq!(
            net.choose(&g, &mut rng, 192),
            net.choose(&alt, &mut other, 192)
        );
        assert!(net.with_reranker(&policy).is_err());
    }

    #[test]
    fn reject_wrong_shape_or_nonfinite_gate() {
        let mut net = Net::<16> {
            w1: [[0.; 16]; 24],
            b1: [0.; 24],
            w2: [[0.; 24]; 3],
            b2: [0.; 3],
        };
        assert!(net.valid());
        net.w1[0][0] = f32::NAN;
        assert!(!net.valid());
        assert!(serde_json::from_str::<Net<16>>(r#"{"w1":[],"b1":[],"w2":[],"b2":[]}"#).is_err());
    }
}
