//! A small permutation-equivariant Transformer over card/action tokens.
//! The CPU runtime evaluates exactly the weights exported by tools/league.py.
//! Only the optional state branch uses positions. Legal actions remain unordered.
use super::{
    experts::{Context, Experts},
    features,
    hand::HandNet,
    planning::{Inputs, Planning},
    search, tactics, Master, Prediction,
};
use crate::{cards::Kind, game::Observation, Action, Game};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use std::{fs, path::Path};

pub const WIDTH: usize = 12;
pub const FEATURES: usize = 160;
pub(super) const D: usize = 64;
pub(super) const HEAD: usize = 16;
type Token = [f32; FEATURES];

pub struct Choice {
    pub index: usize,
    pub x: Token,
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub transfer_fnv1a64: String,
    pub hand_fnv1a64: String,
    pub training_fnv1a64: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct League {
    #[serde(skip)]
    pub(super) fingerprint: String,
    #[serde(default)]
    pub registered: Option<Registration>,
    format: String,
    #[serde(default)]
    region: Option<String>,
    #[serde(default)]
    experts: Option<Box<Experts>>,
    #[serde(default)]
    planning: Option<Box<Planning>>,
    // Each layer is input-major, followed by one bias row.
    layers: Vec<Vec<f32>>,
}

pub(super) fn linear<const N: usize>(x: &[f32], w: &[f32]) -> [f32; N] {
    let mut out = [0.; N];
    out.copy_from_slice(&w[x.len() * N..]);
    for (&v, row) in x.iter().zip(w.as_chunks::<N>().0) {
        if v != 0. {
            for j in 0..N {
                out[j] += v * row[j];
            }
        }
    }
    out
}
pub(super) fn norm(x: &mut [f32; D]) {
    let m = x.iter().sum::<f32>() / D as f32;
    let var = x.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / D as f32;
    let scale = (var + 1e-5).sqrt().recip();
    for v in x {
        *v = (*v - m) * scale;
    }
}

fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

impl League {
    pub fn has_planning(&self) -> bool {
        self.format == "league-planning-v1"
    }
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    pub fn load_for(path: &Path, region: &str) -> Result<Self, String> {
        let m = Self::load(path)?;
        if !matches!(region, "en" | "zh-CN") || m.region().is_some_and(|r| r != region) {
            return Err(format!("league policy region mismatch for {region}"));
        }
        Ok(m)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mut m: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        m.fingerprint = fingerprint(&bytes);
        let sizes = [
            (FEATURES + 1) * D,
            (D + 1) * 3 * D,
            (D + 1) * D,
            (D + 1) * 2 * D,
            (2 * D + 1) * D,
            (D + 1) * 2,
        ];
        if !matches!(m.region(), None | Some("en" | "zh-CN"))
            || m.format
                != if m.planning.is_some() {
                    "league-planning-v1"
                } else if m.experts.is_some() {
                    "league-experts-v1"
                } else {
                    "league-v1"
                }
            || m.layers.len() != sizes.len()
            || m.layers
                .iter()
                .zip(sizes)
                .any(|(v, n)| v.len() != n || v.iter().any(|x| !x.is_finite() || x.abs() > 16.))
        {
            return Err("bad league weight format, size or range".into());
        }
        if let Some(net) = &m.planning {
            if m.registered.is_none() || m.region().is_none() || m.experts.is_none() {
                return Err("planning requires registered regional experts".into());
            }
            net.validate()?;
        }
        if let Some(experts) = &m.experts {
            experts.validate(m.region(), D)?;
        }
        Ok(m)
    }

    pub fn check_components(&self, transfer: &Path, hand: &Path) -> Result<(), String> {
        let Some(r) = &self.registered else {
            return Ok(());
        };
        for (file, expected) in [(transfer, &r.transfer_fnv1a64), (hand, &r.hand_fnv1a64)] {
            let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
            if fingerprint(&bytes) != *expected {
                return Err(format!("registered component mismatch: {}", file.display()));
            }
        }
        Ok(())
    }

    pub fn has_experts(&self) -> bool {
        self.experts.is_some()
    }
    pub fn describe_matchup(&self, g: &Game) -> Option<serde_json::Value> {
        self.experts.as_ref().map(|e| e.describe(g))
    }
    pub fn context(&self, g: &Game, seat: usize) -> Option<Context> {
        self.experts.as_ref().map(|e| e.context(g, seat))
    }
    /// Score an action shortlist for an unconditioned checkpoint.
    pub fn evaluate(&self, options: &[Choice]) -> (Vec<f32>, f32) {
        self.evaluate_with(options, None)
    }
    pub fn evaluate_in(&self, g: &Game, options: &[Choice]) -> (Vec<f32>, f32) {
        self.evaluate_game(g, options, None)
    }
    pub fn use_belief(&mut self, enabled: bool) {
        if let Some(net) = &mut self.planning {
            net.use_belief(enabled);
        }
    }
    pub fn observation(&self, g: &Game, hand: Option<&HandNet>) -> Option<Inputs> {
        self.planning.as_ref().map(|net| net.encode(g, hand))
    }
    pub(super) fn evaluate_game(
        &self,
        g: &Game,
        options: &[Choice],
        hand: Option<&HandNet>,
    ) -> (Vec<f32>, f32) {
        let input = self.observation(g, hand);
        self.evaluate_position(options, self.context(g, g.actor()).as_ref(), input.as_ref())
    }
    /// In on-policy training, reuse the two registration profiles across all
    /// decisions of the deal. The active seat may change during a turn.
    pub fn evaluate_with(&self, options: &[Choice], route: Option<&Context>) -> (Vec<f32>, f32) {
        self.evaluate_position(options, route, None)
    }
    pub fn evaluate_position(
        &self,
        options: &[Choice],
        route: Option<&Context>,
        input: Option<&Inputs>,
    ) -> (Vec<f32>, f32) {
        assert_eq!(
            self.has_planning(),
            input.is_some(),
            "missing planning observation"
        );
        let memory = self
            .planning
            .as_ref()
            .zip(input)
            .map(|(net, x)| net.memory(x));
        assert_eq!(
            self.has_experts(),
            route.is_some(),
            "expert checkpoint requires a deck context"
        );
        assert!(!options.is_empty() && options.len() <= WIDTH);
        let w = &self.layers;
        let mut x = Vec::with_capacity(options.len());
        let mut qkv = Vec::with_capacity(options.len());
        for c in options {
            let mut h = linear::<D>(&c.x, &w[0]);
            norm(&mut h);
            qkv.push(linear::<{ 3 * D }>(&h, &w[1]));
            x.push(h);
        }
        let mut logits = Vec::with_capacity(x.len());
        let mut value = 0.;
        for (i, mut h) in x.into_iter().enumerate() {
            let mut context = [0.; D];
            for start in (0..D).step_by(HEAD) {
                let mut a = [0.; WIDTH];
                let mut peak = f32::NEG_INFINITY;
                for (j, kv) in qkv.iter().enumerate() {
                    for k in start..start + HEAD {
                        a[j] += qkv[i][k] * kv[D + k];
                    }
                    a[j] *= 0.25;
                    peak = peak.max(a[j]);
                }
                let mut total = 0.;
                for (s, kv) in a.iter().zip(&qkv) {
                    let p = (s - peak).exp();
                    total += p;
                    for k in start..start + HEAD {
                        context[k] += p * kv[2 * D + k];
                    }
                }
                for v in &mut context[start..start + HEAD] {
                    *v /= total;
                }
            }
            for (v, delta) in h.iter_mut().zip(linear::<D>(&context, &w[2])) {
                *v += delta;
            }
            norm(&mut h);
            let ff = linear::<{ 2 * D }>(&h, &w[3]).map(|z| z.max(0.));
            for (v, delta) in h.iter_mut().zip(linear::<D>(&ff, &w[4])) {
                *v += delta;
            }
            norm(&mut h);
            let [mut p, mut v] = linear::<2>(&h, &w[5]);
            if let (Some(net), Some(x)) = (&self.experts, route) {
                let [dp, dv] = net.residual(&h, x);
                p += dp;
                v += dv;
            }
            if let (Some(net), Some(keys), Some(x)) = (&self.planning, &memory, route) {
                let [dp, dv] = net.predict(h, keys, x);
                p += dp;
                v += dv;
            }
            logits.push(options[i].x[159] + p);
            value += v;
        }
        (
            search::softmax(logits),
            (value / options.len() as f32 + options[0].x[158]).tanh(),
        )
    }
}

// Three decisions at most, including the proposed option. No action is
// applied to the live game. The same hypothetical deal is used for siblings.
// If the engine cannot legally resample the position we leave probes missing.
fn probe(world: &Game<'_>, initial: &Observation<'_>, action: &Action, out: &mut [f32]) {
    let a = initial.actor;
    let mut sim = world.clone();
    sim.apply(action.clone());
    let mut frontier = vec![(sim, 1)];
    let mut seen = 0;
    while let Some((g, depth)) = frontier.pop() {
        let o = g.observe();
        let us = &o.boards[a];
        let foe = &o.boards[1 - a];
        let before = &initial.boards[a];
        let enemy = &initial.boards[1 - a];
        let own = g.actor() == a && o.turn == initial.turn && g.outcome().is_none();
        let diff = |x: usize, y: usize| x as f32 - y as f32;
        let damage = |s: &Observation<'_>, side: usize| {
            s.boards[side]
                .field
                .iter()
                .map(|u| u.damage as f32)
                .sum::<f32>()
        };
        let progress = [
            1.,
            depth as f32 / 3.,
            diff(before.prize_count, us.prize_count) / 3.,
            diff(enemy.prize_count, foe.prize_count) / 3.,
            diff(us.field.len(), before.field.len()) / 3.,
            diff(enemy.field.len(), foe.field.len()) / 3.,
            diff(us.hand_count, before.hand_count) / 5.,
            diff(foe.hand_count, enemy.hand_count) / 5.,
            (damage(&o, 1 - a) - damage(initial, 1 - a)) / 250.,
            (damage(&o, a) - damage(initial, a)) / 250.,
            f32::from(
                own && o.actions.iter().any(|x| {
                    matches!(
                        x,
                        Action::Attack { .. } | Action::Borrow { .. } | Action::Copy { .. }
                    )
                }),
            ),
            f32::from(foe.field.first().map(|u| u.top()) != enemy.field.first().map(|u| u.top())),
            f32::from(o.reward[a] > 0),
            f32::from(o.reward[a] < 0),
        ];
        for (v, z) in out.iter_mut().zip(progress) {
            if seen == 0 || v.abs() < z.abs() {
                *v = z;
            }
        }
        seen += 1;
        // Only follow the actor's own selections. Never branch into an
        // opponent view, a fresh draw or a new independent main action.
        if depth < 3
            && own
            && (o.pending.is_some() || o.search.is_some())
            && o.drawn_this_turn.len() == initial.drawn_this_turn.len()
        {
            for act in o.actions.iter().take(3) {
                let mut next = g.clone();
                next.apply(act.clone());
                frontier.push((next, depth + 1));
            }
        }
    }
}

impl Master {
    /// PPO and deployed play share exactly the same tokenization and support.
    pub fn options(&self, g: &Game<'_>) -> Vec<Choice> {
        let o = g.observe();
        if o.actions.len() < 2 {
            return Vec::new();
        }
        let p = self.actor_prediction(g, &o);
        self.encode_options(g, &o, &p)
    }
    pub(super) fn encode_options(
        &self,
        g: &Game<'_>,
        o: &Observation<'_>,
        p: &Prediction,
    ) -> Vec<Choice> {
        let cards = &g.catalog().cards;
        let plan = super::DeckPlan::for_actor(g);
        let mut scores = tactics::scores(cards, o, &plan);
        let peak = p.moves.iter().map(|m| m.p).fold(0., f32::max);
        for (s, m) in scores.iter_mut().zip(&p.moves) {
            *s = 0.7 * *s + 0.30 * (m.p / peak).max(1e-6).ln();
        }
        let order = diverse(&scores, &o.actions, WIDTH);
        let best = scores[order[0]];
        let mut rng =
            ChaCha8Rng::seed_from_u64(0x96ae_51d4 ^ (o.turn as u64) << 24 ^ o.steps as u64);
        let world = g
            .sample_inferred(&mut rng)
            .filter(|w| w.legal() == o.actions);
        order
            .into_iter()
            .map(|i| {
                let mut x = [0.; FEATURES];
                x[..64].copy_from_slice(&p.state.x[..64]);
                x[64..128].copy_from_slice(&p.moves[i].x[..64]);
                for (slot, id) in features::ids(cards, o, &o.actions[i])
                    .into_iter()
                    .enumerate()
                {
                    if let Some(id) = id {
                        let r = &mut x[128 + 4 * slot..132 + 4 * slot];
                        r[0] = plan.priority(id);
                        if let Kind::Pokemon(s) = &cards[id].kind {
                            r[1] = s.hp as f32 / 300.;
                            r[2] =
                                s.attacks.iter().map(|a| a.damage).max().unwrap_or(0) as f32 / 250.;
                            r[3] = f32::from(s.power.is_some());
                        }
                    }
                }
                if let Some(w) = &world {
                    probe(w, o, &o.actions[i], &mut x[144..158]);
                }
                x[158] = p.state.value;
                x[159] = (scores[i] - best).max(-16.);
                Choice { index: i, x }
            })
            .collect()
    }
}

// Reserve part of even a four-option shortlist for distinct kinds of play
// so that choices of target and payment cannot crowd out all other moves.
pub(super) fn diverse(scores: &[f32], actions: &[Action], limit: usize) -> Vec<usize> {
    let mut rank: Vec<_> = (0..actions.len()).collect();
    rank.sort_by(|&i, &j| scores[j].total_cmp(&scores[i]));
    if rank.len() <= limit {
        return rank;
    }
    let mut order = rank[..limit.div_ceil(2)].to_vec();
    for &i in &rank {
        if order.len() == limit {
            break;
        }
        if !order
            .iter()
            .any(|&j| std::mem::discriminant(&actions[j]) == std::mem::discriminant(&actions[i]))
        {
            order.push(i);
        }
    }
    for i in rank {
        if order.len() == limit {
            break;
        }
        if !order.contains(&i) {
            order.push(i);
        }
    }
    order
}
