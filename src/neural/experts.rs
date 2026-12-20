//! Soft mixture of residual actor/critic heads on a frozen regional Transformer.
use super::archetype::{Profile, Router, K};
use crate::Game;
use serde::Deserialize;

pub const CONTEXT: usize = 2 * K + 16 + 1;
pub(super) const H: usize = 16;
pub(super) const WIDTH: usize = H * K;
pub type Context = [f32; CONTEXT];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Experts {
    router: Router,
    matrix: [[f32; K]; K],
    control: bool,
    hidden: Vec<f32>,
    output: Vec<f32>,
}

impl Experts {
    pub(super) fn validate(&self, region: Option<&str>, d: usize) -> Result<(), String> {
        self.router.validate()?;
        if Some(self.router.region()) != region
            || self.hidden.len() != (d + CONTEXT + 1) * WIDTH
            || self.output.len() != (H + 1) * 2 * K
            || self
                .hidden
                .iter()
                .chain(&self.output)
                .any(|x| !x.is_finite() || x.abs() > 16.)
        {
            return Err("bad expert weights or region".into());
        }
        for (i, row) in self.matrix.iter().enumerate() {
            for (j, &p) in row.iter().enumerate() {
                if !(0.0..=1.0).contains(&p) || (p + self.matrix[j][i] - 1.).abs() > 1e-5 {
                    return Err("invalid matchup probability".into());
                }
            }
        }
        Ok(())
    }

    pub(super) fn context(&self, game: &Game, seat: usize) -> Context {
        if self.control {
            let mut x = [0.; CONTEXT];
            x[..K].fill(1. / K as f32);
            return x;
        }
        let profiles = self.router.profiles(game);
        context(&profiles[seat], &profiles[1 - seat], &self.matrix)
    }

    pub(super) fn describe(&self, g: &Game) -> serde_json::Value {
        let x = self.context(g, g.actor());
        serde_json::json!({
            "control":self.control, "labels":self.router.labels(),
            "own_weights":x[..K], "opponent_weights":x[K..2*K],
            "own_features":x[2*K..2*K+8], "opponent_features":x[2*K+8..2*K+16],
            "matchup_score":0.5+0.5*x[CONTEXT-1]
        })
    }

    // Weights are input-major. Each head sees the public matchup and the
    // same attended action. Only the owning deck supplies the mixing weights.
    pub(super) fn residual(&self, h: &[f32], x: &Context) -> [f32; 2] {
        let (rows, bias) = self.hidden.split_at((h.len() + CONTEXT) * WIDTH);
        let mut z = [0.; WIDTH];
        z.copy_from_slice(bias);
        for (&v, row) in h.iter().chain(x).zip(rows.as_chunks::<WIDTH>().0) {
            for j in 0..WIDTH {
                z[j] += v * row[j];
            }
        }
        let mut out = [0., 0.];
        for (i, &weight) in x[..K].iter().enumerate() {
            let mut p = self.output[H * 2 * K + 2 * i];
            let mut v = self.output[H * 2 * K + 2 * i + 1];
            for j in 0..H {
                let a = z[i * H + j].max(0.);
                let k = j * 2 * K + 2 * i;
                p += a * self.output[k];
                v += a * self.output[k + 1];
            }
            out[0] += weight * p;
            out[1] += weight * v;
        }
        out
    }
}

fn context(own: &Profile, other: &Profile, matrix: &[[f32; K]; K]) -> Context {
    let mut x = [0.; CONTEXT];
    x[..K].copy_from_slice(&own.weights);
    x[K..2 * K].copy_from_slice(&other.weights);
    x[2 * K..2 * K + 8].copy_from_slice(&own.features);
    x[2 * K + 8..2 * K + 16].copy_from_slice(&other.features);
    // Expected centered score over both soft assignments. Zero is neutral.
    for (&a, row) in own.weights.iter().zip(matrix) {
        for (&b, &p) in other.weights.iter().zip(row) {
            x[CONTEXT - 1] += a * b * (2. * p - 1.);
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_matchup_uses_both_sides_and_reverses_with_seat() {
        let mut m = [[0.5; K]; K];
        m[0][1] = 0.9;
        m[1][0] = 0.1;
        let mut a = Profile {
            weights: [0.; K],
            features: [0.; 8],
        };
        a.weights[0] = 1.;
        let mut b = a;
        b.weights[0] = 0.25;
        b.weights[1] = 0.75;
        assert!((context(&a, &b, &m)[CONTEXT - 1] - 0.6).abs() < 1e-6);
        assert!((context(&b, &a, &m)[CONTEXT - 1] + 0.6).abs() < 1e-6);
        assert!(context(&b, &b, &m)[CONTEXT - 1].abs() < 1e-6);
    }
}
