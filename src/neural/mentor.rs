//! Full-menu scoring on the same actor observation for live play and training.
//! The fixed projections use stable, canonical card IDs, never shuffled offsets.
use super::{features as base, frontier_value, league::linear, strategy, DeckPlan};
use crate::{
    cards::{Card, Kind},
    game::Observation,
    Game,
};
use serde::Deserialize;
use std::path::Path;

pub const STATE: usize = 256;
pub const ACTION: usize = 196;

pub(super) fn signature(c: &Card) -> usize {
    c.id.bytes().fold(2166136261u32, |v, b| {
        (v ^ u32::from(b)).wrapping_mul(16777619)
    }) as usize
}

pub fn features(g: &Game<'_>) -> (Vec<f32>, Vec<Vec<f32>>) {
    encode(
        &g.catalog().cards,
        &g.observe(),
        &frontier_value::public_plans(g),
    )
}

pub(super) fn encode(
    cards: &[Card],
    o: &Observation<'_>,
    plans: &[DeckPlan; 2],
) -> (Vec<f32>, Vec<Vec<f32>>) {
    let me = o.actor;
    let plan = &plans[me];
    let mut state = vec![0.; STATE];
    state[..160].copy_from_slice(&frontier_value::inputs(cards, o, plans));
    for (k, a) in [me, 1 - me].into_iter().enumerate() {
        let offset = 160 + 48 * k;
        for &id in plans[a].ids() {
            let h = signature(&cards[id]);
            state[offset + h % 32] += if h & 128 == 0 { 0.25 } else { -0.25 };
        }
        for u in o.boards[a].field {
            let h = signature(&cards[u.top()]);
            state[offset + 32 + h % 16] += if h & 128 == 0 { 0.5 } else { -0.5 };
        }
    }
    let held = |xs: &[usize], id: usize| xs.iter().filter(|&&n| n == id).count() as f32;
    let scores = strategy::scores(cards, o, plan);
    let peak = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mine = &o.boards[me];
    let mut order = scores.clone();
    order.sort_unstable_by(|a, b| b.total_cmp(a));
    let mut actions = Vec::with_capacity(o.actions.len());
    for (i, act) in o.actions.iter().enumerate() {
        let mut x = vec![0.; ACTION];
        x[..64].copy_from_slice(&base::action(cards, o, act));
        for (k, id) in base::ids(cards, o, act).into_iter().enumerate() {
            let Some(id) = id else { continue };
            let z = &mut x[64 + k * 32..96 + k * 32];
            let c = &cards[id];
            let h = signature(c);
            let evolves = |n: &usize| matches!(&cards[*n].kind,Kind::Pokemon(p) if p.evolves_from.as_ref()==Some(&c.name));
            for (bit, v) in z[..16].iter_mut().enumerate() {
                *v = if h & (1 << bit) == 0 { 0.25 } else { -0.25 };
            }
            z[16] = plan.priority(id);
            z[17] = held(o.hand, id) / 2.;
            z[18] = held(plan.ids(), id) / 4.;
            z[19] = held(mine.discard, id) / 3.;
            z[20] = f32::from(mine.field.iter().any(|p| p.top() == id));
            z[21] = f32::from(c.ace());
            match &c.kind {
                Kind::Pokemon(s) => {
                    z[22] = 1.;
                    z[23] = s.hp as f32 / 300.;
                    z[24] = f32::from(s.power.is_some());
                    z[25] = s.prizes as f32 / 3.;
                    z[26] = f32::from(s.printed_basic);
                    z[27] =
                        s.attacks.iter().map(|a| a.damage).max().unwrap_or_default() as f32 / 250.;
                    z[28] = f32::from(o.hand.iter().any(evolves));
                    z[29] = f32::from(
                        mine.field
                            .iter()
                            .any(|u| s.evolves_from.as_ref() == Some(&cards[u.top()].name)),
                    );
                    z[30] = f32::from(plan.ids().iter().any(evolves));
                }
                Kind::Trainer(t) => {
                    z[23] = f32::from(t.supporter());
                    z[24] = f32::from(t.searches());
                    z[25] = f32::from(t.to_bench());
                    z[26] = 1.;
                }
                Kind::Energy(_) | Kind::Special(_) => z[31] = 1.,
                _ => {}
            }
        }
        let d = scores[i] - peak;
        x[192] = (d / 8.).clamp(-3., 0.);
        x[193] = f32::from(d == 0.);
        x[194] = (scores[i] / 16.).clamp(-3., 3.);
        x[195] = (order.partition_point(|&s| s > scores[i]) as f32).ln_1p() / 4.;
        actions.push(x);
    }
    (state, actions)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mentor {
    format: String,
    region: String,
    layers: [Vec<f32>; 6],
}

impl Mentor {
    pub fn load(path: &Path, region: &str) -> Result<Self, String> {
        let m: Self = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let sizes = [
            (STATE + 1) * 256,
            (ACTION + 1) * 256,
            257 * 128,
            257 * 128,
            129 * 64,
            65,
        ];
        if m.format != "mentor-v1"
            || m.region != "zh-CN"
            || region != m.region
            || m.layers
                .iter()
                .zip(sizes)
                .any(|(l, n)| l.len() != n || l.iter().any(|x| !x.is_finite() || x.abs() > 32.))
        {
            return Err("invalid regional mentor weights".into());
        }
        Ok(m)
    }
    pub fn predict(&self, state: &[f32], actions: &[Vec<f32>]) -> Vec<f32> {
        let layers = &self.layers;
        let s = linear::<256>(state, &layers[0]);
        let mut pool = [0.; 256];
        let mut hidden = Vec::with_capacity(actions.len());
        for x in actions {
            let mut h = linear::<256>(x, &layers[1]);
            for j in 0..256 {
                h[j] = (h[j] + s[j]).max(0.);
                pool[j] += h[j];
            }
            hidden.push(linear::<128>(&h, &layers[2]));
        }
        let context = linear::<128>(&pool.map(|x| x / actions.len() as f32), &layers[3]);
        hidden
            .into_iter()
            .map(|mut h| {
                for j in 0..128 {
                    h[j] = (h[j] + context[j]).max(0.);
                }
                let v = linear::<64>(&h, &layers[4]).map(|x| x.max(0.));
                linear::<1>(&v, &layers[5])[0]
            })
            .collect()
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
        let (s, x) = encode(cards, o, plans);
        let logits = self.predict(&s, &x);
        let top = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        // Let the teacher nominate overlooked actions. Its preference decays
        // relative to actual outcomes, which remain bounded by +/- one.
        for (v, logit) in scores.iter_mut().zip(logits) {
            let gap = (logit - top).max(-10.);
            if gap >= -1.5 && *v <= -90. {
                *v = -3.;
            }
            if *v > -90. {
                *v = (*v + strength * gap) / (1. + strength * 0.6);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::project_root, Catalog, Deck};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn open_lists_and_acting_seat_are_sufficient() {
        let root = project_root();
        let weights = root.join("models/experimental/mentor-zh-CN/policy.json");
        assert!(Mentor::load(&weights, "en").is_err());
        let net = Mentor::load(&weights, "zh-CN").unwrap();
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let d: Deck = serde_json::from_str(include_str!("../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(&c, [&d, &d], 482, 1024).unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(941);
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let alt = g.sample_world(&mut rng).unwrap();
        let (s, mut x) = features(&g);
        assert_eq!((s.clone(), x.clone()), features(&alt));
        assert_eq!(x.len(), g.legal().len());
        let logits = net.predict(&s, &x);
        x.reverse();
        let permuted = net.predict(&s, &x);
        for (a, b) in logits.iter().zip(permuted.iter().rev()) {
            assert!((a - b).abs() < 1e-4);
        }
    }
}
