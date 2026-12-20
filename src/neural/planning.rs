//! One state self-attention block followed by legal-action cross-attention.
//! The existing regional policy stays frozen. Both the general residual and
//! the eight deck specialists read the same observation-conditioned features.
use super::{
    archetype::K,
    experts::Context,
    hand::HandNet,
    league::{linear, norm, D, HEAD},
    tokens::{self, DIM, TOKENS},
};
use crate::Game;
use serde::Deserialize;

pub type Inputs = [[f32; DIM]; TOKENS];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Planning {
    layers: Vec<Vec<f32>>,
    positions: Vec<f32>,
    #[serde(skip)]
    mask_belief: bool,
}

fn attend<const N: usize>(q: &[f32], keys: &[[f32; N]; TOKENS]) -> [f32; D] {
    let mut result = [0.; D];
    for start in (0..D).step_by(HEAD) {
        let mut a = [0.; TOKENS];
        for (logit, kv) in a.iter_mut().zip(keys) {
            for k in start..start + HEAD {
                *logit += q[k] * kv[N - 2 * D + k];
            }
            *logit *= 0.25;
        }
        let peak = a.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let mut total = 0.;
        for (logit, kv) in a.into_iter().zip(keys) {
            let w = (logit - peak).exp();
            total += w;
            for k in start..start + HEAD {
                result[k] += w * kv[N - D + k];
            }
        }
        for y in &mut result[start..start + HEAD] {
            *y /= total;
        }
    }
    result
}

fn residual(h: &mut [f32; D], update: [f32; D]) {
    for (v, d) in h.iter_mut().zip(update) {
        *v += d;
    }
    norm(h);
}

impl Planning {
    pub(super) fn validate(&self) -> Result<(), String> {
        let sizes = [
            (DIM + 1) * D,
            (D + 1) * 3 * D,
            (D + 1) * D,
            (D + 1) * 2 * D,
            (D + 1) * D,
            (D + 1) * D,
            (D + 1) * 2 * D,
            (2 * D + 1) * D,
            (D + 1) * 2,
            (D + 1) * 2 * K,
        ];
        if self.layers.len() != sizes.len()
            || self.positions.len() != TOKENS * D
            || self.layers.iter().zip(sizes).any(|(w, n)| w.len() != n)
            || self
                .layers
                .iter()
                .flatten()
                .chain(&self.positions)
                .any(|v| !v.is_finite() || v.abs() > 16.)
        {
            return Err("invalid planning attention checkpoint".into());
        }
        Ok(())
    }
    pub(super) fn use_belief(&mut self, enabled: bool) {
        self.mask_belief = !enabled;
    }
    pub(super) fn encode(&self, g: &Game, hand: Option<&HandNet>) -> Inputs {
        let mut x = tokens::encode(g, hand.filter(|_| !self.mask_belief));
        if self.mask_belief {
            x[9..12].fill([0.; DIM]);
            x[0][30] = 0.;
        }
        g.encode_recent(&mut x[12..]);
        x
    }
    pub(super) fn memory(&self, x: &Inputs) -> [[f32; 2 * D]; TOKENS] {
        let w = &self.layers;
        let state: [_; TOKENS] = std::array::from_fn(|i| {
            let mut h = linear::<D>(&x[i], &w[0]);
            for (v, p) in h.iter_mut().zip(&self.positions[i * D..]) {
                *v += p;
            }
            norm(&mut h);
            h
        });
        let qkv = state.map(|h| linear::<{ 3 * D }>(&h, &w[1]));
        std::array::from_fn(|i| {
            let mut h = state[i];
            residual(&mut h, linear::<D>(&attend(&qkv[i], &qkv), &w[2]));
            linear::<{ 2 * D }>(&h, &w[3])
        })
    }
    pub(super) fn predict(
        &self,
        mut h: [f32; D],
        memory: &[[f32; 2 * D]; TOKENS],
        route: &Context,
    ) -> [f32; 2] {
        let w = &self.layers;
        let q = linear::<D>(&h, &w[4]);
        residual(&mut h, linear::<D>(&attend(&q, memory), &w[5]));
        let up = linear::<{ 2 * D }>(&h, &w[6]).map(|v| v.max(0.));
        residual(&mut h, linear::<D>(&up, &w[7]));
        let mut common = linear::<2>(&h, &w[8]);
        let experts = linear::<{ 2 * K }>(&h, &w[9]);
        for (&weight, delta) in route[..K].iter().zip(experts.as_chunks::<2>().0) {
            for j in 0..2 {
                common[j] += weight * delta[j];
            }
        }
        common.map(|v| v.tanh())
    }
}
