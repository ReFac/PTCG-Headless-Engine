//! V23 action values. The short probes are the first complete visits of
//! normal V20 search. Six-turn probes are independent of the eight-turn labels.
use super::{long_range, public_plans, Frontier, Game, Phase, Route};
use crate::neural::mentor;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

const VISITS: usize = 16;
const WIDTH: usize = 3;
const EVIDENCE: usize = 8;
const DEPTH: usize = 6;
const INPUTS: usize = mentor::ACTION + EVIDENCE * 2 - 1;
pub(super) const RESERVE: usize = WIDTH * VISITS;

#[derive(Default, Clone)]
pub(super) struct Probe {
    n: usize,
    sum: f32,
    squares: f32,
    wins: usize,
    losses: usize,
    even: f32,
    longer: f32,
}

impl Probe {
    pub(super) fn add(&mut self, v: f32) {
        if self.n >= VISITS {
            return;
        }
        self.n += 1;
        self.sum += v;
        self.squares += v * v;
        self.wins += usize::from(v >= 0.9999);
        self.losses += usize::from(v <= -0.9999);
        if self.n.is_multiple_of(2) {
            self.even += v;
        }
        if self.n > 5 && self.n % 3 != 1 {
            self.longer += v;
        }
    }

    fn inputs(&self, prior: f32) -> [f32; EVIDENCE] {
        debug_assert_eq!(self.n, VISITS);
        let n = VISITS as f32;
        let mean = self.sum / n;
        [
            mean,
            (self.squares / n - mean * mean).max(0.).sqrt(),
            self.wins as f32 / n,
            self.losses as f32 / n,
            self.even * 2. / n,
            (self.sum - self.even) * 2. / n,
            self.longer / 7.,
            prior.max(-15.) / 8.,
        ]
    }
}

impl Frontier {
    fn probes(
        &self,
        g: &Game<'_>,
        order: &[usize],
        depth: usize,
        stream: &mut impl Rng,
        deadline: Option<Instant>,
    ) -> Option<[Probe; WIDTH]> {
        let mut probes: [Probe; WIDTH] = Default::default();
        let o = g.observe();
        let plans = public_plans(g);
        let prior = self.master.hand_network()?.prepare(g);
        for j in 1..=VISITS {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let w = match o.phase {
                Phase::Resolve => g.forecast_resolution_world(&prior, stream),
                _ => prior.sample(g, stream),
            }?;
            if w.legal() != o.actions {
                return None;
            }
            for (k, &i) in order.iter().enumerate() {
                let mut b = w.clone();
                b.apply(o.actions[i].clone());
                let v = self.forecast(&mut b, &o, &plans, (j, depth, Route::Static), deadline)?;
                probes[k].add(v);
            }
        }
        Some(probes)
    }

    /// Historical actions nominate alternatives but neither their indices
    /// nor the recorded game outcomes enter the features or targets.
    pub fn action_example(
        &self,
        g: &Game<'_>,
        selected: usize,
        rng: &mut impl Rng,
    ) -> Option<serde_json::Value> {
        let o = g.observe();
        if self.variant != 20 || o.turn == 0 || o.actions.len() < 2 || selected >= o.actions.len() {
            return None;
        }
        let plans = public_plans(g);
        let (scores, weight) = self.root_scores(g, &o, &plans, Route::Static);
        let mut order: Vec<_> = (0..scores.len()).filter(|&i| scores[i] > -90.).collect();
        if order.len() < 2 {
            return None;
        }
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        long_range::Menu::new(&o.actions, true).finalists(&mut order, WIDTH);
        if order.len() == WIDTH && scores[selected] > -90. && !order.contains(&selected) {
            order[WIDTH - 1] = selected;
        }
        // Keep the original short and target samples. Stream 1 of
        // the short RNG supplies independent long inputs, never labels.
        let mut short = ChaCha8Rng::seed_from_u64(rng.gen());
        let mut target = ChaCha8Rng::seed_from_u64(rng.gen());
        let mut extra = short.clone();
        extra.set_stream(1);
        let probes = self.probes(g, &order, 0, &mut short, None)?;
        let targets = self.probes(g, &order, 8, &mut target, None)?;
        let deep = self.probes(g, &order, DEPTH, &mut extra, None)?;
        let targets: Vec<_> = targets
            .iter()
            .take(order.len())
            .map(|p| p.sum / VISITS as f32)
            .collect();
        let (state, mut inputs) = mentor::encode(&g.catalog().cards, &o, &plans);
        let actions: Vec<_> = order
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                inputs[i].extend(probes[k].inputs(scores[i]));
                inputs[i].extend_from_slice(&deep[k].inputs(0.)[..7]);
                std::mem::take(&mut inputs[i])
            })
            .collect();
        Some(
            serde_json::json!({"state":state,"actions":actions,"targets":&targets[..order.len()],"prior":0.004+0.012*weight}),
        )
    }
}

use crate::neural::league::linear;
use serde::Deserialize;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

const HIDDEN: usize = 96;
const MIDDLE: usize = 64;
const MEMBERS: usize = 3;

// Each affine transform is input-major, followed by its bias row.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ActionValue {
    format: String,
    region: String,
    weight: f32,
    heads: [[Vec<f32>; 4]; MEMBERS],
    #[serde(skip)]
    counts: [AtomicU64; 2],
}

impl ActionValue {
    pub(super) fn enabled(&self) -> bool {
        self.weight > 0.
    }

    fn valid(&self) -> bool {
        let sizes = [
            (mentor::STATE + 1) * HIDDEN,
            (INPUTS + 1) * HIDDEN,
            (HIDDEN + 1) * MIDDLE,
            MIDDLE + 1,
        ];
        self.format == "paired-action-q-v1"
            && self.region == "zh-CN"
            && (0.0..=2.0).contains(&self.weight)
            && self.heads.iter().all(|h| {
                h.iter()
                    .zip(sizes)
                    .all(|(v, n)| v.len() == n && v.iter().all(|x| x.abs() <= 32.))
            })
    }

    fn predict(&self, s: &[f32], a: &[f32]) -> [f32; MEMBERS] {
        self.heads.each_ref().map(|w| {
            let mut h = linear::<HIDDEN>(s, &w[0]);
            for (x, y) in h.iter_mut().zip(linear::<HIDDEN>(a, &w[1])) {
                *x = (*x + y).max(0.);
            }
            let f = linear::<MIDDLE>(&h, &w[2]).map(|v| v.max(0.));
            (0.35 * a[mentor::ACTION]
                + 0.65 * a[mentor::ACTION + EVIDENCE]
                + linear::<1>(&f, &w[3])[0])
                .tanh()
        })
    }

    // Only complete paired finalists are compared. A disagreement between
    // the independently trained heads reduces the case for an override.
    fn choice(&self, leader: usize, scored: &[(usize, f32, [f32; MEMBERS])]) -> usize {
        let Some((_, _, anchor)) = scored.iter().find(|x| x.0 == leader) else {
            return leader;
        };
        let mut best = (leader, 0.);
        for &(i, offset, q) in scored {
            if i == leader || offset < -0.32 {
                continue;
            }
            let delta = std::array::from_fn::<_, MEMBERS, _>(|k| q[k] - anchor[k]);
            let mean = delta.iter().sum::<f32>() / MEMBERS as f32;
            let spread =
                (delta.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / MEMBERS as f32).sqrt();
            let score = offset * 0.25 + self.weight * (mean - 0.5 * spread - 0.004);
            if score > best.1 {
                best = (i, score);
            }
        }
        best.0
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose(
        &self,
        model: &Frontier,
        rng: &mut impl Rng,
        g: &Game<'_>,
        leader: usize,
        shortlist: &[(usize, f32)],
        scores: &[f32],
        probes: &[Probe],
        deadline: Option<Instant>,
    ) -> usize {
        if shortlist.len() < 2
            || shortlist.iter().any(|&(i, _)| probes[i].n != VISITS)
            || deadline.is_some_and(|d| Instant::now() >= d)
        {
            return leader;
        }
        if shortlist.len() > WIDTH
            || !shortlist
                .iter()
                .any(|&(i, off)| i != leader && off >= -0.32)
        {
            return leader;
        }
        let order = shortlist.iter().map(|&(i, _)| i).collect::<Vec<_>>();
        let Some(deep) = model.probes(g, &order, DEPTH, rng, deadline) else {
            return leader;
        };
        let (state, mut actions) = mentor::features(g);
        let predictions = shortlist
            .iter()
            .enumerate()
            .map(|(k, &(i, offset))| {
                actions[i].extend(probes[i].inputs(scores[i]));
                actions[i].extend_from_slice(&deep[k].inputs(0.)[..7]);
                (i, offset, self.predict(&state, &actions[i]))
            })
            .collect::<Vec<_>>();
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return leader;
        }
        let chosen = self.choice(leader, &predictions);
        self.counts[0].fetch_add(1, Ordering::Relaxed);
        if chosen != leader {
            self.counts[1].fetch_add(1, Ordering::Relaxed);
        }
        chosen
    }
}

impl Frontier {
    pub fn with_action_value(mut self, path: &Path) -> Result<Self, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let net: Box<ActionValue> = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if self.variant != 20
            || self.valuation.is_some()
            || self.rerank.is_some()
            || self.mentor.is_none()
            || self.relations.is_none()
            || self.long_range.is_none()
            || self.master.hand_network().and_then(|h| h.region()) != Some("zh-CN")
            || !net.valid()
        {
            return Err(
                "expected a compatible zh-CN V20 policy and action-value checkpoint".into(),
            );
        }
        self.action_value = Some(net);
        Ok(self)
    }

    pub fn action_value_counts(&self) -> Option<[u64; 2]> {
        self.action_value
            .as_ref()
            .map(|m| m.counts.each_ref().map(|n| n.load(Ordering::Relaxed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, Catalog, Deck};

    fn weights(name: &str) -> Box<ActionValue> {
        let path = project_root()
            .join("models/experimental/v23-zh-CN")
            .join(name);
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn first_sixteen_visits_only_and_independent_horizons() {
        let mut p = Probe::default();
        for i in 1..=VISITS {
            p.add(if i % 2 == 0 { 1. } else { -1. });
        }
        let x = p.inputs(-24.);
        assert_eq!(x, [0., 1., 0.5, 0.5, 1., -1., 1. / 7., -15. / 8.]);
        p.add(1.);
        assert_eq!(x, p.inputs(-24.));
    }

    #[test]
    fn exported_heads_match_pytorch() {
        let mut s = [0.; mentor::STATE];
        let mut a = [0.; INPUTS];
        s[0] = 0.5;
        s[20] = 0.25;
        a[0] = 1.;
        a[196] = 0.3125;
        a[204] = -0.125;
        for (name, expected) in [
            ("action_value.json", [0.040026873, 0.055099584, 0.09730609]),
            ("ranking.json", [0.041983068, 0.05190813, 0.09694991]),
        ] {
            let net = weights(name);
            assert!(net.valid() && net.enabled());
            for (actual, reference) in net.predict(&s, &a).into_iter().zip(expected) {
                assert!((actual - reference).abs() < 2e-6);
            }
        }
    }

    #[test]
    fn evidence_must_overcome_the_original_gap() {
        let mut net = weights("action_value.json");
        assert!(net.valid());
        net.weight = 1.;
        let decide = |off, v| net.choice(3, &[(3, 0., [0.; 3]), (9, off, v)]);
        assert_eq!(decide(-0.04, [0.2; 3]), 9);
        assert_eq!(decide(-0.04, [0.001; 3]), 3);
        assert_eq!(decide(-0.4, [1.; 3]), 3);
        assert_eq!(decide(0., [0.8, -0.6, -0.1]), 3);
        assert_eq!(decide(0., [0.; 3]), 3);
        net.heads[1][0][3] = f32::NAN;
        assert!(!net.valid());
        net.heads[1][0].clear();
        assert!(!net.valid());
    }

    #[test]
    fn identical_actor_views_have_identical_probes_and_choices() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let deck: Deck =
            serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let root = project_root().join("models");
        let exp = root.join("experimental");
        let mut net =
            Frontier::load(&c, "zh-CN", &root.join("registered/planning-zh-CN.json")).unwrap();
        let mut g = Game::new(&c, [&deck; 2], 482, 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(941);
        while g.turn() == 0 {
            g.step(net.choose(&g, &mut rng, 8)).unwrap();
        }
        let alt = g.sample_world(&mut rng).unwrap();
        net = net
            .with_search_variant(20)
            .unwrap()
            .with_mentor(&exp.join("mentor-zh-CN/policy.json"), 1.5)
            .unwrap()
            .with_value(&exp.join("forecast-zh-CN/frontier.json"), "zh-CN")
            .unwrap()
            .with_long_range(6)
            .unwrap()
            .with_relations(&exp.join("forecast-zh-CN/policy.json"), 2.)
            .unwrap();
        let mut other = rng.clone();
        let row = net.action_example(&g, 0, &mut rng).unwrap();
        assert_eq!(row, net.action_example(&alt, 0, &mut other).unwrap());
        let short = net.choose(&g, &mut rng, 64);
        let mut base_rng = rng.clone();
        let baseline = net.choose(&g, &mut base_rng, 512);
        let model = exp.join("v23-zh-CN/action_value.json");
        net = net.with_action_value(&model).unwrap();
        assert_eq!(short, net.choose(&alt, &mut other, 64));
        let mut disabled_rng = rng.clone();
        let weight = net.action_value.as_ref().unwrap().weight;
        net.action_value.as_mut().unwrap().weight = 0.;
        assert_eq!(baseline, net.choose(&g, &mut disabled_rng, 512));
        assert_eq!(base_rng, disabled_rng);
        net.action_value.as_mut().unwrap().weight = weight;
        assert_eq!(net.action_value_counts(), Some([0, 0]));
        assert_eq!(
            net.choose(&g, &mut rng, 256),
            net.choose(&alt, &mut other, 256)
        );
        assert_eq!(rng, other);
        assert!(net
            .probes(&g, &[0, 1], DEPTH, &mut rng, Some(Instant::now()))
            .is_none());
        assert!(net.with_search_variant(21).is_err());
    }
}
