//! Small listwise ranker on the simulated actor's observation and registered list.
//! Retain the tactical policy on unambiguous moves and only compare near ties.
use super::{features, league::linear, search, tactics, DeckPlan};
use crate::{
    cards::{Card, Kind},
    game::Observation,
};
use serde::Deserialize;
use std::{fs, path::Path};

pub const WIDTH: usize = 5;
pub const DIM: usize = 96;
const H: usize = 16;
pub type Row = [f32; DIM];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rival {
    format: String,
    region: String,
    layers: [Vec<f32>; 2],
}

pub(super) fn describe(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    i: usize,
    prior: f32,
) -> Row {
    let mut x = [0.; DIM];
    let act = &o.actions[i];
    x[..64].copy_from_slice(&features::action(cards, o, act));
    for (j, id) in features::ids(cards, o, act).into_iter().enumerate() {
        let Some(id) = id else { continue };
        let r = &mut x[64 + 4 * j..68 + 4 * j];
        r[0] = plan.priority(id);
        match &cards[id].kind {
            Kind::Pokemon(s) => {
                r[1] = s.hp as f32 / 300.;
                r[2] = s.attacks.iter().map(|a| a.damage).max().unwrap_or(0) as f32 / 250.;
                r[3] = f32::from(s.power.is_some());
            }
            Kind::Trainer(t) => {
                r[1] = f32::from(t.supporter());
                r[2] = f32::from(t.searches());
                r[3] = f32::from(t.to_bench());
            }
            _ => {}
        }
    }
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    x[80..].copy_from_slice(&[
        (prior - 8.) / 4.,
        f32::from(prior == 8.),
        f32::from(o.turn <= 2),
        f32::from(o.supported),
        f32::from(o.attached),
        f32::from(o.retreated),
        o.hand.len() as f32 / 8.,
        p.deck_count as f32 / 50.,
        p.prize_count as f32 / 6.,
        q.prize_count as f32 / 6.,
        p.field.len() as f32 / 6.,
        q.field.len() as f32 / 6.,
        f32::from(o.attack_info.iter().any(|m| m.missing == 0)),
        p.field.first().map_or(0., |u| plan.priority(u.top())),
        q.hand_count as f32 / 8.,
        o.actions.len().min(20) as f32 / 20.,
    ]);
    x
}

// Stable top-k without allocating or sorting all discard permutations.
// On equal scores prefer the last index just like search::best.
fn shortlist(scores: &[f32]) -> ([usize; WIDTH], usize) {
    let mut indices = [0; WIDTH];
    let mut n = 0;
    for (i, &s) in scores.iter().enumerate() {
        if s < 2. {
            continue;
        }
        let mut at = n;
        while at > 0 && scores[indices[at - 1]] <= s {
            if at < WIDTH {
                indices[at] = indices[at - 1];
            }
            at -= 1;
        }
        if at < WIDTH {
            indices[at] = i;
            n = (n + 1).min(WIDTH);
        }
    }
    (indices, n)
}

impl Rival {
    pub fn load(path: &Path, region: &str) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let net: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if net.format != "rival-v1"
            || net.region != region
            || !matches!(region, "zh-CN" | "en")
            || net.layers[0].len() != (DIM + 1) * H
            || net.layers[1].len() != H + 1
            || net
                .layers
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 32.)
        {
            return Err("invalid rival weights or region".into());
        }
        Ok(net)
    }

    /// Return the same candidate support as CPU inference, with the original indices.
    pub fn examples(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan) -> Vec<(usize, Row)> {
        let scores = tactics::scores(cards, o, plan);
        let (indices, n) = shortlist(&scores);
        indices[..n]
            .iter()
            .map(|&i| (i, describe(cards, o, plan, i, scores[i])))
            .collect()
    }

    fn score(&self, row: &Row) -> f32 {
        let hidden = linear::<H>(row, &self.layers[0]).map(|x| x.max(0.));
        linear::<1>(&hidden, &self.layers[1])[0] + 2.8 * row[80]
    }

    pub fn choose(&self, cards: &[Card], o: &Observation<'_>, plan: &DeckPlan) -> usize {
        if o.actions.len() < 2 {
            return 0;
        }
        let scores = tactics::scores(cards, o, plan);
        let (indices, n) = shortlist(&scores);
        if n <= 1 {
            return indices[0];
        }
        let rev = indices[..n]
            .iter()
            .rev()
            .map(|&i| self.score(&describe(cards, o, plan, i, scores[i])));
        indices[n - 1 - search::best(rev)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::project_root;

    #[test]
    fn shortlist_keeps_the_tactical_winner_and_drops_far_actions() {
        for size in 1..64 {
            let mut scores: Vec<_> = (0..size).map(|i| ((i * 7) % 13) as f32 - 4.).collect();
            scores[0] = 8.;
            let mut expected: Vec<_> = (0..size).rev().filter(|&i| scores[i] >= 2.).collect();
            expected.sort_by(|&i, &j| scores[j].total_cmp(&scores[i]));
            expected.truncate(WIDTH);
            let (got, n) = shortlist(&scores);
            assert_eq!(&got[..n], expected);
            assert_eq!(got[0], search::best(scores.into_iter()));
        }
    }

    #[test]
    fn published_rankers_match_pytorch_and_reject_other_region() {
        // Raw logits before masking, evaluated in float32 with PyTorch.
        let root = project_root().join("models/registered");
        for (region, other, expected) in [
            ("zh-CN", "en", [4.2866836, -4.3139377, 9.192205]),
            ("en", "zh-CN", [23.771786, 2.6763763, 2.7517033]),
        ] {
            let path = root.join(format!("rival-{region}.json"));
            let policy = Rival::load(&path, region).unwrap();
            assert!(Rival::load(&path, other).is_err());
            for (n, score) in expected.into_iter().enumerate() {
                let x = std::array::from_fn(|i| (((i * (n + 1) * 3) % 17) as f32 - 8.) / 8.);
                assert!((policy.score(&x) - score).abs() < 1e-5);
            }
        }
    }
}
