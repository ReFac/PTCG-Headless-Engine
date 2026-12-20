//! Open-list relation policy. A global token and the visible cards form a
//! memory. Its self-attention and each legal action's cross-attention share
//! projections. Actions never become keys, so memory is independent of menu
//! size and even large discard/payment menus need no quadratic action matrix.
use super::{features, frontier_value::public_plans, league::linear, mentor, DeckPlan};
use crate::{cards::Card, game::Observation, Game};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[cfg(unix)]
pub mod gpu;
mod tokens;
pub use tokens::TOKEN;
const D: usize = 128;
const HEADS: usize = 4;
const H: usize = D / HEADS;
const FF: usize = 2 * D;
type Vector = [f32; D];
type Links = [Vec<usize>; HEADS];

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    cards: Vec<Vec<f32>>,
    // Indices refer exclusively to rows of cards, never to catalog indices.
    links: Vec<Links>,
}

impl Memory {
    fn encode(cards: &[Card], o: &Observation<'_>, plans: &[DeckPlan; 2]) -> Self {
        let (rows, ids) = tokens::encode_linked(cards, o, plans);
        let units = o.boards.iter().map(|b| b.field.len()).sum::<usize>();
        let links = o
            .actions
            .iter()
            .map(|a| {
                let slots = tokens::slot_links(cards, o, a);
                let roles = features::ids(cards, o, a);
                std::array::from_fn(|role| match roles[role] {
                    None => Vec::new(),
                    Some(target) => ids
                        .iter()
                        .enumerate()
                        // Link the inventory and only the physical target.
                        // A second copy may have different HP, energy or locks.
                        .filter_map(|(i, &c)| {
                            (c == target && (i >= units || slots[role] == Some(i))).then_some(i)
                        })
                        .collect(),
                })
            })
            .collect();
        Self { cards: rows, links }
    }

    pub fn visible(g: &Game<'_>) -> Self {
        Self::encode(&g.catalog().cards, &g.observe(), &public_plans(g))
    }

    pub fn valid(&self, actions: usize) -> bool {
        !self.cards.is_empty()
            && self
                .cards
                .iter()
                .all(|x| x.len() == TOKEN && x.iter().all(|v| v.is_finite() && v.abs() <= 1024.))
            && self.links.len() == actions
            && self.links.iter().flatten().all(|v| {
                v.iter().all(|&i| i < self.cards.len()) && v.windows(2).all(|p| p[0] < p[1])
            })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relations {
    format: String,
    region: String,
    // Each layer is input-major followed by a bias row, like league::linear.
    layers: Vec<Vec<f32>>,
    #[cfg(unix)]
    #[serde(skip)]
    gpu: Option<gpu::Client>,
}

fn normalized(x: &Vector) -> Vector {
    let mean = x.iter().sum::<f32>() / D as f32;
    let var = x.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / D as f32;
    let scale = (var + 1e-5).sqrt().recip();
    x.map(|v| (v - mean) * scale)
}

fn add(x: &mut Vector, y: &Vector) {
    for (a, b) in x.iter_mut().zip(y) {
        *a += b;
    }
}

fn block(rows: &mut [Vector], memory: &Memory, weights: &[Vec<f32>]) {
    let count = 1 + memory.cards.len();
    let kv: Vec<_> = rows[..count]
        .iter()
        .map(|x| linear::<{ 2 * D }>(&normalized(x), &weights[1]))
        .collect();
    let mut score = vec![0.; count];
    for (i, x) in rows.iter_mut().enumerate() {
        let query = linear::<D>(&normalized(x), &weights[0]);
        let mut context = [0.; D];
        for (head, dest) in context.as_chunks_mut::<H>().0.iter_mut().enumerate() {
            let start = H * head;
            let q = &query[start..start + H];
            for (s, pair) in score.iter_mut().zip(&kv) {
                let keys = &pair[start..start + H];
                *s = q.iter().zip(keys).map(|(a, b)| a * b).sum::<f32>() / (H as f32).sqrt();
            }
            // A soft bias, not a mask: each head can still attend to other
            // cards (e.g. an energy source or a possible evolution target).
            if i >= count {
                for &j in &memory.links[i - count][head] {
                    score[j + 1] += 3.;
                }
            }
            let peak = score.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let mut sum = 0.;
            for s in &mut score {
                *s = (*s - peak).exp();
                sum += *s;
            }
            for (s, pair) in score.iter().zip(&kv) {
                let coeff = s / sum;
                for (out, &v) in dest.iter_mut().zip(&pair[D + start..]) {
                    *out += coeff * v;
                }
            }
        }
        add(x, &linear(&context, &weights[2]));
        let hidden = linear::<FF>(&normalized(x), &weights[3]).map(|v| v.max(0.));
        add(x, &linear(&hidden, &weights[4]));
    }
}

impl Relations {
    pub fn load(path: &Path, region: &str) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let net: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let block = [(D, D), (D, 2 * D), (D, D), (D, FF), (FF, D)];
        let dims = [(mentor::STATE, D), (TOKEN, D), (mentor::ACTION, D)]
            .into_iter()
            .chain(block)
            .chain(block)
            .chain([(D, D), (D, D), (D, 1)]);
        if net.format != "card-relations-v1"
            || net.region != region
            || !matches!(region, "en" | "zh-CN")
            || net.layers.len() != dims.clone().count()
            || net.layers.iter().zip(dims).any(|(w, (n, m))| {
                w.len() != (n + 1) * m || w.iter().any(|v| !v.is_finite() || v.abs() > 32.)
            })
            || net.layers[14][D * D..].iter().any(|&x| x != 0.)
        {
            return Err("invalid regional card relation weights".into());
        }
        #[cfg(unix)]
        let net = Self {
            gpu: gpu::Client::from_env(&bytes).map_err(|e| format!("relation GPU socket: {e}"))?,
            ..net
        };
        #[cfg(not(unix))]
        if std::env::var_os("PTCG_RELATIONS_SOCKET").is_some() {
            return Err("the relation GPU socket requires a Unix host".into());
        }
        Ok(net)
    }

    pub fn predict(
        &self,
        state: &[f32],
        actions: &[Vec<f32>],
        memory: &Memory,
    ) -> Result<Vec<f32>, String> {
        if state.len() != mentor::STATE
            || actions.is_empty()
            || actions.iter().any(|a| a.len() != mentor::ACTION)
            || !memory.valid(actions.len())
            || state
                .iter()
                .chain(actions.iter().flatten())
                .any(|x| !x.is_finite() || x.abs() > 1e6)
        {
            return Err("invalid relation features".into());
        }
        #[cfg(unix)]
        if let Some(gpu) = &self.gpu {
            return gpu.predict(state, actions, memory, || {
                self.predict_cpu(state, actions, memory)
            });
        }
        self.predict_cpu(state, actions, memory)
    }

    fn predict_cpu(
        &self,
        state: &[f32],
        actions: &[Vec<f32>],
        memory: &Memory,
    ) -> Result<Vec<f32>, String> {
        let w = &self.layers;
        let global = linear::<D>(state, &w[0]);
        let mut rows = Vec::with_capacity(1 + memory.cards.len() + actions.len());
        rows.push(global);
        rows.extend(memory.cards.iter().map(|x| linear::<D>(x, &w[1])));
        let n = rows.len();
        for a in actions {
            let mut x = linear::<D>(a, &w[2]);
            add(&mut x, &global);
            rows.push(x);
        }
        block(&mut rows, memory, &w[3..8]);
        block(&mut rows, memory, &w[8..13]);
        let mut pool = [0.; D];
        for x in &rows[n..] {
            add(&mut pool, x);
        }
        let shared = linear::<D>(&pool.map(|x| x / actions.len() as f32), &w[14]);
        let logits: Vec<_> = rows[n..]
            .iter()
            .map(|x| {
                let mut h = linear::<D>(x, &w[13]);
                add(&mut h, &shared);
                linear::<1>(&h.map(|v| v.max(0.)), &w[15])[0]
            })
            .collect();
        if logits.iter().any(|v| !v.is_finite()) {
            return Err("non-finite relation logits".into());
        }
        Ok(logits)
    }

    pub(super) fn blend(
        &self,
        cards: &[Card],
        o: &Observation<'_>,
        plans: &[DeckPlan; 2],
        scores: &mut [f32],
        strength: f32,
    ) {
        if strength == 0. {
            return;
        }
        let (s, x) = mentor::encode(cards, o, plans);
        let memory = Memory::encode(cards, o, plans);
        let Ok(logits) = self.predict(&s, &x, &memory) else {
            return;
        };
        let top = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for (v, logit) in scores.iter_mut().zip(logits) {
            let gap = (logit - top).max(-8.);
            if *v <= -90. && gap >= -1. && strength >= 0.25 {
                *v = -3.;
            }
            if *v > -90. {
                *v = (*v + strength * gap) / (1. + strength * 0.6);
            }
        }
    }
}
