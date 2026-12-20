//! Backpropagate the joint value, actor and search-policy losses. Training
//! uses whole-game returns and one frozen model for the entire batch.
use super::*;
#[derive(Default)]
pub struct Trajectory {
    pub(super) steps: Vec<(Prediction, usize, Vec<f32>)>,
    pub(super) sims: u64,
    pub(super) multi: u64,
    pub(super) searches: u64,
    pub(super) deepest: usize,
}
pub struct Batch {
    pub(super) grad: Vec<f32>,
    pub examples: u64,
    pub searches: u64,
    pub sims: u64,
    pub multi: u64,
    pub deepest: usize,
    pub value_error: f64,
}
#[derive(Serialize, Deserialize)]
pub struct Optimizer {
    step: u64,
    m: Vec<f32>,
    v: Vec<f32>,
}

fn backward<const N: usize>(x: &[f32; N], h: &Hidden, mut dh: Hidden, dw: &mut [f32]) -> Hidden {
    for i in 0..H {
        dh[i] *= (1. - h[i].abs()).powi(2);
    }
    for (&v, row) in x.iter().zip(dw.as_chunks_mut::<H>().0) {
        if v != 0. {
            for i in 0..H {
                row[i] += v * dh[i];
            }
        }
    }
    dh
}
impl Batch {
    fn scatter(&mut self, dh: &Hidden, pos: usize, zone: usize, scale: f32) {
        if zone == DECK_ZONE {
            for (dx, v) in self.grad[pos..pos + H].iter_mut().zip(dh) {
                *dx += scale * v;
            }
            return;
        }
        let start = pos + (zone + 1) * H;
        for (dx, v) in self.grad[pos..pos + H].iter_mut().zip(dh) {
            *dx += 0.25 * scale * v;
        }
        for (dx, v) in self.grad[start..start + H].iter_mut().zip(dh) {
            *dx += scale * v;
        }
    }
    pub fn new(m: &Model) -> Self {
        Self {
            grad: vec![0.; m.weights.len()],
            examples: 0,
            searches: 0,
            sims: 0,
            multi: 0,
            deepest: 0,
            value_error: 0.,
        }
    }
    pub fn merge(&mut self, other: Self) {
        for (x, y) in self.grad.iter_mut().zip(other.grad) {
            *x += y;
        }
        self.examples += other.examples;
        self.searches += other.searches;
        self.sims += other.sims;
        self.multi += other.multi;
        self.deepest = self.deepest.max(other.deepest);
        self.value_error += other.value_error;
    }
    pub fn finish(&mut self, model: &Model, trace: Trajectory, reward: i8) {
        self.sims += trace.sims;
        self.multi += trace.multi;
        self.searches += trace.searches;
        self.deepest = self.deepest.max(trace.deepest);
        for (p, chosen, counts) in trace.steps {
            self.examples += 1;
            let delta = f32::from(reward) - p.state.value;
            self.value_error += f64::from(delta).powi(2);
            self.backward(model, p, chosen, &counts, delta);
        }
    }
    pub(super) fn imitate(
        &mut self,
        model: &Model,
        p: Prediction,
        chosen: usize,
        reward: i8,
    ) -> f32 {
        let loss = -p.moves[chosen].p.max(1e-30).ln();
        self.examples += 1;
        let delta = f32::from(reward) - p.state.value;
        self.value_error += f64::from(delta).powi(2);
        // A demonstrated choice remains the policy target even if the
        // teacher ultimately lost. Only the value head uses the result.
        self.gradients(model, p, chosen, &[], delta, true);
        loss
    }
    fn backward(
        &mut self,
        model: &Model,
        p: Prediction,
        chosen: usize,
        counts: &[f32],
        advantage: f32,
    ) {
        self.gradients(model, p, chosen, counts, advantage, false);
    }
    fn gradients(
        &mut self,
        model: &Model,
        p: Prediction,
        chosen: usize,
        counts: &[f32],
        advantage: f32,
        expert: bool,
    ) {
        let w = &model.weights;
        let mut ds = [0.; H];
        // Binary cross-entropy on (1+V)/2 with a terminal target.
        let dv = 0.35 * advantage;
        self.grad[TABLE - 1] += dv;
        for i in 0..H {
            self.grad[VALUE + i] += dv * p.state.h[i];
            ds[i] = dv * w[VALUE + i];
        }
        for (j, a) in p.moves.iter().enumerate() {
            let visit = counts.get(j).copied().unwrap_or(a.p);
            let policy = 0.2 * a.p + 0.8 * visit;
            let logit = if expert {
                LOGIT_SCALE * (f32::from(j == chosen) - a.p)
            } else {
                LOGIT_SCALE
                    * (0.55 * advantage * (f32::from(j == chosen) - policy) + 0.75 * (visit - a.p))
            };
            let mut da = [0.; H];
            for i in 0..H {
                self.grad[POLICY + i] += logit * a.h[i];
                ds[i] += logit * a.h[i];
                da[i] = logit * (w[POLICY + i] + p.state.h[i]);
            }
            let dx = backward(&a.x, &a.h, da, &mut self.grad[WA..POLICY]);
            for (k, token) in a.tokens.iter().enumerate() {
                if let Some(pos) = token {
                    self.scatter(&dx, *pos, 5 + k, 1.);
                }
            }
        }
        let dx = backward(&p.state.x, &p.state.h, ds, &mut self.grad[..WA]);
        for (zone, pos, scale) in p.state.tokens {
            self.scatter(&dx, pos, zone, scale);
        }
    }
}
impl Optimizer {
    pub fn new(model: &Model) -> Self {
        Self {
            step: 0,
            m: vec![0.; model.weights.len()],
            v: vec![0.; model.weights.len()],
        }
    }
    pub fn valid(&self, model: &Model, step: u64) -> bool {
        self.step == step
            && self.m.len() == model.weights.len()
            && self.v.len() == model.weights.len()
            && self.m.iter().all(|x| x.is_finite())
            && self.v.iter().all(|x| x.is_finite() && *x >= 0.)
    }
    pub fn update(&mut self, model: &mut Model, batch: &Batch, games: u64) {
        assert!(games > 0 && batch.examples > 0);
        self.step += 1;
        let t = self.step as f32;
        let rate = 0.0035 / (1. + t / 600.).sqrt();
        let scale = rate * (1. - 0.999_f32.powf(t)).sqrt() / (1. - 0.9_f32.powf(t));
        for (j, w) in model.weights.iter_mut().enumerate() {
            let g = batch.grad[j] / batch.examples as f32;
            self.m[j] = 0.9 * self.m[j] + 0.1 * g;
            self.v[j] = 0.999 * self.v[j] + 0.001 * g * g;
            *w = (*w + scale * self.m[j] / (self.v[j].sqrt() + 1e-8) - rate * 0.0001 * *w)
                .clamp(-16., 16.);
        }
        model.games += games;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{policy::Policy, Game};

    #[test]
    fn gradients_match_finite_differences_for_both_heads_and_card_table() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let d: [Deck; 2] = [
            include_str!("../../decks/fuzhou/05.json"),
            include_str!("../../decks/fuzhou/08.json"),
        ]
        .map(|s| serde_json::from_str(s).unwrap());
        let mut m = Model::for_training(123, &c, &d, String::new());
        let mut g = Game::new(&c, [&d[0], &d[1]], 45, 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(20);
        while g.turn() == 0 || g.legal().len() < 3 {
            let i = Policy::Greedy.choose(&c, &g.observe(), &mut rng);
            g.step(i).unwrap();
        }
        let o = g.observe();
        let p = m.predict(&c.cards, &o);
        let mut target = vec![0.; p.moves.len()];
        target[0] = 1.;
        let advantage = 1. - p.state.value;
        let fixed: Vec<_> = p
            .moves
            .iter()
            .enumerate()
            .map(|(j, a)| {
                0.55 * advantage * (f32::from(j == 0) - 0.2 * a.p - 0.8 * target[j])
                    + 0.75 * target[j]
            })
            .collect();
        let objective = |m: &Model| {
            let pred = m.predict(&c.cards, &o);
            pred.moves
                .iter()
                .zip(&fixed)
                .map(|(a, t)| a.p.ln() * t)
                .sum::<f32>()
                + 0.35 * ((1. + pred.state.value) / 2.).ln()
        };
        let mut batch = Batch::new(&m);
        batch.backward(&m, p, 0, &target, advantage);
        for bounds in [
            0..WA,
            WA..POLICY,
            POLICY..VALUE,
            VALUE..TABLE,
            TABLE..m.weights.len(),
        ] {
            let j = bounds
                .max_by(|a, b| batch.grad[*a].abs().total_cmp(&batch.grad[*b].abs()))
                .unwrap();
            let w = m.weights[j];
            let eps = 0.001;
            m.weights[j] = w + eps;
            let up = objective(&m);
            m.weights[j] = w - eps;
            let down = objective(&m);
            m.weights[j] = w;
            let numeric = (up - down) / (2. * eps);
            assert!(batch.grad[j].abs() > 1e-6);
            assert!(
                (numeric - batch.grad[j]).abs() < 0.0006,
                "{j}: {numeric} vs {}",
                batch.grad[j]
            );
        }
    }
}
