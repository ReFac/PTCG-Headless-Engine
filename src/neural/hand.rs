//! Conditional model of the unknown part of a rival's hand, for public lists.
//! One neural log-weight per rules identity, shared across catalogs. Assign a
//! size-k subset probability proportional to its product of physical-copy
//! weights. The elementary symmetric polynomial gives the exact partition
//! function, gradients and sampler, even for repeated cards.
use crate::{
    cards::{Kind, Trainer},
    game::HandEstimate,
    Game,
};
use rand::{seq::SliceRandom, Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FEATURES: usize = 32;
const H: usize = 24;
const FORMAT: &str = "conditional-hand-v1";
type Input = [f32; FEATURES];
type Hidden = [f32; H];
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandNet {
    format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    region: Option<String>,
    weights: Vec<f32>,
    // Optional retention residuals by rules identity, not by catalog index.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    retention: BTreeMap<String, f32>,
}

struct CardRow {
    key: String,
    id: usize,
    copies: usize,
    x: Input,
}

struct View {
    slots: usize,
    rows: Vec<CardRow>,
}

fn count(zone: &[usize], id: usize) -> usize {
    zone.iter().filter(|&&k| k == id).count()
}

impl View {
    fn public(g: &Game<'_>) -> Option<Self> {
        let (slots, fresh) = g.retention_slots()?;
        let o = g.observe();
        let other = 1 - o.actor;
        let p = &o.boards[other];
        let cards = &g.catalog().cards;
        // Only materialize a pool from registration and visible cards.
        let mut pool = g.unknown_pool(other)?;
        if pool.len() <= slots {
            return None;
        }
        pool.sort_unstable();
        let mut rows = Vec::new();
        for copies in pool.chunk_by(|a, b| a == b) {
            let id = copies[0];
            let c = &cards[id];
            let mut x = [0.; FEATURES];
            x[..15].copy_from_slice(&[
                1.,
                g.retention_weight(id).ln(),
                slots as f32 / 8.,
                fresh as f32 / slots as f32,
                p.prize_count as f32 / 6.,
                p.deck_count as f32 / 50.,
                p.field.len() as f32 / 6.,
                (o.turn.min(24) as f32) / 16.,
                f32::from(o.turn <= 3),
                f32::from(p.item_lock_until >= o.turn),
                f32::from(c.ace()),
                copies.len().min(4) as f32 / 4.,
                count(p.discard, id) as f32 / 4.,
                count(g.revealed_hand(), id) as f32,
                count(p.public_picks, id) as f32 / 2.,
            ]);
            match &c.kind {
                Kind::Energy(_) => x[15] = 1.,
                Kind::Special(_) => x[16] = 1.,
                Kind::Tool(_) => x[17] = 1.,
                Kind::Stadium(_) => x[18] = 1.,
                Kind::Pokemon(s) => {
                    x[19] = f32::from(s.printed_basic);
                    x[20] = f32::from(!s.printed_basic);
                    x[21] = f32::from(s.stage2);
                    x[22] = s.hp as f32 / 300.;
                    x[23] = f32::from(s.power.is_some());
                    x[24] = f32::from(p.field.iter().any(|u| u.top() == id));
                    x[25] = f32::from(
                        p.field
                            .iter()
                            .any(|u| s.evolves_from.as_ref() == Some(&cards[u.top()].name)),
                    );
                }
                Kind::Trainer(t) => {
                    x[26] = f32::from(t.supporter());
                    x[27] = f32::from(!t.supporter());
                    x[28] = f32::from(t.searches());
                    x[29] = f32::from(matches!(t, Trainer::Candy));
                    x[30] = f32::from(matches!(
                        t,
                        Trainer::Iono
                            | Trainer::Lillie
                            | Trainer::Draw3
                            | Trainer::Research
                            | Trainer::Judge
                    ));
                    x[31] = f32::from(matches!(
                        t,
                        Trainer::Catcher
                            | Trainer::Boss
                            | Trainer::CounterCatcher
                            | Trainer::Switch
                    ));
                }
            }
            rows.push(CardRow {
                key: c.id.clone(),
                id,
                copies: copies.len(),
                x,
            });
        }
        Some(Self { slots, rows })
    }

    fn distribution(&self, net: &HandNet) -> Distribution {
        self.corrected(net, &[])
    }
    fn corrected(&self, net: &HandNet, residual: &[f32]) -> Distribution {
        assert!(residual.is_empty() || residual.len() == self.rows.len());

        let mut ids = vec![];
        let mut weights = vec![];
        for (i, row) in self.rows.iter().enumerate() {
            let weight = (net.forward(row).0
                + f64::from(residual.get(i).copied().unwrap_or_default()))
            .clamp(-6., 6.)
            .exp();
            for _ in 0..row.copies {
                ids.push(row.id);
                weights.push(weight);
            }
        }
        Distribution::new(ids, weights, self.slots)
    }
}

struct Distribution {
    ids: Vec<usize>,
    weights: Vec<f64>,
    k: usize,
    z: Vec<f64>,
}
impl Distribution {
    fn new(ids: Vec<usize>, weights: Vec<f64>, k: usize) -> Self {
        let stride = k + 1;
        let mut z = vec![0.; (ids.len() + 1) * stride];
        z[0] = 1.;
        for (i, &w) in weights.iter().enumerate() {
            let j = i * stride;
            z[j + stride] = 1.;
            for t in 1..=k.min(i + 1) {
                z[j + stride + t] = z[j + t] + w * z[j + t - 1];
            }
        }
        Self { ids, weights, k, z }
    }

    // Reverse-mode derivative of log Z with respect to each physical
    // log-weight. This is also the exact inclusion probability.
    fn marginals(&self) -> Vec<f64> {
        let mut adj = vec![0.; self.k + 1];
        adj[self.k] = 1. / self.z.last().unwrap();
        let mut p = vec![0.; self.ids.len()];
        for (i, &w) in self.weights.iter().enumerate().rev() {
            for t in 1..=self.k.min(i + 1) {
                p[i] += adj[t] * w * self.z[i * (self.k + 1) + t - 1];
                adj[t - 1] += w * adj[t];
            }
        }
        p
    }

    // One minus P(no copy), via the partition function of the pool
    // excluding this identity. Multiplicity is physical, not per name.
    fn presence(&self, id: usize) -> f64 {
        let mut z = vec![0.; self.k + 1];
        z[0] = 1.;
        for (&key, &w) in self.ids.iter().zip(&self.weights) {
            if key != id {
                for n in (1..=self.k).rev() {
                    z[n] += w * z[n - 1];
                }
            }
        }
        (1. - z[self.k] / self.z.last().unwrap()).clamp(0., 1.)
    }

    // The expected overlap of a prediction with n copies is the sum of
    // P(count >= j) for j=1..n. These increments never increase. Keep the
    // largest k across identities without treating identical copies as
    // independent events. Public views always group identical cards.
    fn maximum_overlap(&self) -> Vec<usize> {
        let mut offers = Vec::new();
        let stride = self.k + 1;
        let total = *self.z.last().unwrap();
        let mut start = 0;
        for copies in self.ids.chunk_by(|a, b| a == b) {
            let end = start + copies.len();
            // The prefix DP already excludes this identity. Add the suffix
            // directly to avoid subtracting nearly equal partition sums.
            let mut other = self.z[start * stride..(start + 1) * stride].to_vec();
            for &w in &self.weights[end..] {
                for j in (1..=self.k).rev() {
                    other[j] += w * other[j - 1];
                }
            }
            let mut mass = 1.;
            let mut tail = 0.;
            let mut probs = Vec::new();
            for j in 1..=self.k.min(copies.len()) {
                mass *= self.weights[start] * (copies.len() + 1 - j) as f64 / j as f64;
                probs.push(mass * other[self.k - j] / total);
            }
            for prob in probs.iter().rev() {
                tail += prob;
                offers.push((copies[0], tail));
            }
            start = end;
        }
        offers.sort_by(|a, b| b.1.total_cmp(&a.1));
        offers.iter().take(self.k).map(|x| x.0).collect()
    }

    fn draw(&self, pool: &mut Vec<usize>, hand: &mut Vec<usize>, rng: &mut impl Rng) -> Option<()> {
        self.draw_with(pool, hand, rng, None)
    }

    fn draw_with(
        &self,
        pool: &mut Vec<usize>,
        hand: &mut Vec<usize>,
        rng: &mut impl Rng,
        strata: Option<&[u8]>,
    ) -> Option<()> {
        pool.sort_unstable();
        if *pool != self.ids {
            return None;
        }
        let mut t = self.k;
        for i in (0..self.ids.len()).rev() {
            if t == 0 {
                break;
            }
            let j = i * (self.k + 1);
            if t == i + 1 || {
                let u = rng.gen::<f64>();
                strata.map_or(u, |v| (v[i] as f64 + u) / BATCH as f64)
            } * self.z[j + self.k + 1 + t]
                < self.weights[i] * self.z[j + t - 1]
            {
                hand.push(pool.swap_remove(i));
                t -= 1;
            }
        }
        pool.shuffle(rng);
        Some(())
    }
}

const BATCH: usize = 8;

/// Independently permute strata per physical copy, never per card name.
/// Each row has the original independent uniform coordinates. Across eight
/// worlds every coordinate visits every quantile once. Reset at each root.
#[derive(Default)]
pub(crate) struct Strata {
    rows: [Vec<u8>; BATCH],
    next: usize,
}

impl Strata {
    fn offsets(&mut self, size: usize, rng: &mut impl Rng) -> &[u8] {
        if self.next == 0 || self.rows[0].len() != size {
            self.next = 0;
            for row in &mut self.rows {
                row.clear();
            }
            let mut column: [u8; BATCH] = std::array::from_fn(|i| i as u8);
            for _ in 0..size {
                column.shuffle(rng);
                for (row, v) in self.rows.iter_mut().zip(column) {
                    row.push(v);
                }
            }
        }
        let i = self.next;
        self.next = (i + 1) % BATCH;
        &self.rows[i]
    }
}

/// Cache for a single decision, to share weights across all sampled worlds.
pub struct HandPrior(Option<Distribution>);
impl HandPrior {
    pub(crate) fn stratified<'a>(
        &self,
        g: &Game<'a>,
        rng: &mut impl Rng,
        batch: &mut Strata,
    ) -> Option<Game<'a>> {
        let Some(d) = &self.0 else {
            return g.sample_world(rng);
        };
        if g.retention_slots()?.0 != d.k {
            return None;
        }
        let weights = batch.offsets(d.ids.len(), rng);
        g.sample_hand_with(rng, |pool, hand, rng| {
            d.draw_with(pool, hand, rng, Some(weights))
        })
    }

    pub fn sample<'a>(&self, g: &Game<'a>, rng: &mut impl Rng) -> Option<Game<'a>> {
        let Some(d) = &self.0 else {
            return g.sample_world(rng);
        };
        if g.retention_slots()?.0 != d.k {
            return None;
        }
        g.sample_hand_with(rng, |pool, hand, rng| d.draw(pool, hand, rng))
    }
}

impl HandNet {
    #[cfg(test)]
    pub(crate) fn uniform_for_test(region: &str) -> Self {
        Self {
            format: FORMAT.into(),
            region: Some(region.into()),
            weights: vec![0.; (FEATURES + 1) * H],
            retention: Default::default(),
        }
    }

    /// Untagged checkpoints are the original bilingual sampler.
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT
            || !matches!(self.region(), None | Some("zh-CN" | "en"))
            || (!self.retention.is_empty() && self.region() != Some("zh-CN"))
            || self.retention.len() > 2775
            || self
                .retention
                .iter()
                .any(|(key, x)| !key.starts_with("cn-") || !x.is_finite() || x.abs() > 2.)
            || self.weights.len() != (FEATURES + 1) * H
            || self.weights.iter().any(|x| !x.is_finite() || x.abs() > 32.)
        {
            return Err("invalid neural hand model".into());
        }
        Ok(())
    }

    /// Exact marginal probabilities under the same model used for sampling.
    /// Only for public decklists. Keep the same eligibility restrictions as
    /// sample_world, including during setup and unresolved effects.
    pub fn estimate_hand(&self, g: &Game<'_>) -> Option<Vec<HandEstimate>> {
        g.sample_world(&mut ChaCha8Rng::seed_from_u64(0))?;
        let other = 1 - g.actor();
        let known = g.revealed_hand();
        let d = match self.prepare(g).0 {
            Some(d) => d,
            None => {
                let pool = g.unknown_pool(other)?;
                let k = g.observe().boards[other]
                    .hand_count
                    .checked_sub(known.len())?;
                if k > pool.len() {
                    return None;
                }
                let unit = vec![1.; pool.len()];
                Distribution::new(pool, unit, k)
            }
        };
        let marginals = d.marginals();
        let keys = g.public_decklists()[other]
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        Some(
            keys.into_iter()
                .map(|card| {
                    let confirmed = count(known, card);
                    let unknown: f64 = d
                        .ids
                        .iter()
                        .zip(&marginals)
                        .filter_map(|(&id, &p)| (card == id).then_some(p))
                        .sum();
                    HandEstimate {
                        card,
                        confirmed,
                        probability: if confirmed > 0 {
                            1.
                        } else {
                            d.presence(card) as f32
                        },
                        expected: confirmed as f32 + unknown as f32,
                    }
                })
                .collect(),
        )
    }

    /// A single point prediction for the *unknown* hand slots only. Keeps
    /// known cards out of hit-rate estimates. The search still samples the
    /// full posterior instead of assuming this guess is the hidden hand.
    pub fn predict_unknown(&self, g: &Game<'_>) -> Option<Vec<usize>> {
        g.sample_world(&mut ChaCha8Rng::seed_from_u64(0))?;
        Some(self.prepare(g).0?.maximum_overlap())
    }

    fn forward(&self, row: &CardRow) -> (f64, Hidden) {
        let x = &row.x;
        let mut h = [0.; H];
        for (&v, row) in x.iter().zip(self.weights.as_chunks::<H>().0) {
            if v != 0. {
                for (y, &w) in h.iter_mut().zip(row) {
                    *y += v * w;
                }
            }
        }
        let mut logit = self.retention.get(&row.key).copied().unwrap_or_default();
        for (y, &w) in h.iter_mut().zip(&self.weights[FEATURES * H..]) {
            *y /= 1. + y.abs();
            logit += *y * w;
        }
        (f64::from(logit.clamp(-6., 6.)), h)
    }
    /// Candidate features for the optional search prior. No sampled or actual
    /// hidden identity enters a row. Last two columns are copies and base logit.
    pub fn public_candidates(&self, g: &Game<'_>) -> Vec<[f32; 35]> {
        let Some(view) = View::public(g) else {
            return vec![];
        };
        view.rows
            .iter()
            .map(|r| {
                let mut x = [0.; 35];
                x[..32].copy_from_slice(&r.x);
                x[32] = (r.id + 1) as f32;
                x[33] = r.copies as f32;
                x[34] = self.forward(r).0 as f32;
                x
            })
            .collect()
    }
    pub(super) fn adjusted(&self, g: &Game<'_>, residual: &[f32]) -> HandPrior {
        if residual.is_empty() {
            return self.prepare(g);
        }
        HandPrior(View::public(g).map(|v| v.corrected(self, residual)))
    }

    pub fn prepare(&self, g: &Game<'_>) -> HandPrior {
        HandPrior(View::public(g).map(|v| v.distribution(self)))
    }
    pub fn sample<'a>(&self, g: &Game<'a>, rng: &mut impl Rng) -> Option<Game<'a>> {
        self.prepare(g).sample(g, rng)
    }
}

/// Opaque offline label from a controlled self-play trajectory. Never
/// serialized or consulted by prepare()/sample().
pub struct Lesson {
    view: View,
    held: Vec<usize>,
}

impl Lesson {
    /// Offline supervision, aligned with public_candidates on this replay frame.
    pub fn held_counts(&self) -> &[usize] {
        &self.held
    }

    pub fn from_replay(g: &Game<'_>) -> Option<Self> {
        let view = View::public(g)?;
        let held: Vec<_> = view
            .rows
            .iter()
            .map(|r| count(g.hand_label(), r.id).saturating_sub(count(g.revealed_hand(), r.id)))
            .collect();
        if held.iter().sum::<usize>() != view.slots
            || view.rows.iter().zip(&held).any(|(r, &n)| n > r.copies)
        {
            return None;
        }
        Some(Self { view, held })
    }

    /// Offline likelihood of an observed multiset, including duplicate copies.
    pub fn negative_log_likelihood(&self, net: &HandNet) -> f64 {
        self.accumulate(net, &mut [0.; (FEATURES + 1) * H])
    }

    fn accumulate(&self, net: &HandNet, grad: &mut [f32]) -> f64 {
        let dist = self.view.distribution(net);
        let marginal = dist.marginals();
        let mut nll = dist.z.last().unwrap().ln();
        let mut first = 0;
        for (row, &n) in self.view.rows.iter().zip(&self.held) {
            let end = first + row.copies;
            let (score, h) = net.forward(row);
            nll -= score * n as f64;
            // Add multiplicity of indistinguishable copies to the observed
            // hand probability. Constant wrt network parameters.
            for i in 0..n {
                nll -= ((row.copies - i) as f64 / (i + 1) as f64).ln();
            }
            let d = (marginal[first..end].iter().sum::<f64>() - n as f64) as f32;
            first = end;
            if score.abs() >= 6. {
                continue;
            }
            let mut dh = [0.; H];
            for j in 0..H {
                grad[FEATURES * H + j] += d * h[j];
                dh[j] = d * net.weights[FEATURES * H + j] * (1. - h[j].abs()).powi(2);
            }
            for (&v, block) in row.x.iter().zip(grad.as_chunks_mut::<H>().0) {
                if v != 0. {
                    for (dw, &delta) in block.iter_mut().zip(&dh) {
                        *dw += delta * v;
                    }
                }
            }
        }
        nll
    }
}

impl HandNet {
    /// Newton steps with shrinkage for cards held more or less often than
    /// predicted by the shared features. Unknown cards keep the shared model.
    pub fn calibrate_retention(&mut self, data: &[Lesson], rounds: usize) -> Result<(), String> {
        if self.region() != Some("zh-CN") || data.is_empty() || rounds == 0 {
            return Err("invalid retention training".into());
        }
        for _ in 0..rounds {
            let mut sums = BTreeMap::<&str, (f64, f64)>::new();
            for lesson in data {
                let p = lesson.view.distribution(self).marginals();
                let mut first = 0;
                for (row, &n) in lesson.view.rows.iter().zip(&lesson.held) {
                    let stat = sums.entry(&row.key).or_default();
                    stat.0 += n as f64;
                    for &prob in &p[first..first + row.copies] {
                        stat.0 -= prob;
                        stat.1 += prob * (1. - prob);
                    }
                    first += row.copies;
                }
            }
            for (key, (error, info)) in sums {
                let w = self.retention.entry(key.to_owned()).or_default();
                *w =
                    (*w + 0.7 * ((error - 8. * f64::from(*w)) / (info + 8.)) as f32).clamp(-2., 2.);
            }
        }
        self.validate()
    }

    /// Maximum-probability multiset. The ratio for going from j to j+1
    /// copies is exp(logit) * (copies - j)/(j+1). Ratios decrease, so the
    /// largest k increments give the exact mode, respecting multiplicities.
    pub fn holdout(&self, data: &[Lesson]) -> Result<serde_json::Value, String> {
        if data.is_empty() {
            return Err("empty hands".into());
        }
        let (mut exact, mut hits, mut slots, mut nll) = (0, 0, 0, 0.);
        for lesson in data {
            nll += lesson.negative_log_likelihood(self);
            let mut scores = Vec::new();
            for (i, row) in lesson.view.rows.iter().enumerate() {
                let logit = self.forward(row).0;
                for j in 0..row.copies {
                    scores.push((logit + ((row.copies - j) as f64 / (j + 1) as f64).ln(), i));
                }
            }
            scores.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut predicted = vec![0; lesson.held.len()];
            for &(_, i) in scores.iter().take(lesson.view.slots) {
                predicted[i] += 1;
            }
            slots += lesson.view.slots;
            exact += usize::from(predicted == lesson.held);
            hits += predicted
                .into_iter()
                .zip(&lesson.held)
                .map(|(p, &n)| p.min(n))
                .sum::<usize>();
        }
        Ok(
            serde_json::json!({"hands":data.len(),"slots":slots,"hits":hits,"hit_rate":hits as f64/slots as f64,"exact":exact,"exact_rate":exact as f64/data.len() as f64,"nll":nll/data.len() as f64}),
        )
    }

    /// Same examples and denominator as holdout(), different prediction objective.
    pub fn overlap_holdout(&self, data: &[Lesson]) -> Result<serde_json::Value, String> {
        let (mut exact, mut hits, mut slots) = (0usize, 0usize, 0usize);
        for lesson in data {
            let pred = lesson.view.distribution(self).maximum_overlap();
            let matched = lesson
                .view
                .rows
                .iter()
                .zip(&lesson.held)
                .map(|(r, &n)| n.min(count(&pred, r.id)))
                .sum::<usize>();
            if pred.len() != lesson.view.slots {
                return Err("wrong hand size".into());
            }
            exact += usize::from(matched == pred.len());
            hits += matched;
            slots += pred.len();
        }
        if slots == 0 {
            return Err("empty hands".into());
        }
        Ok(serde_json::json!({
            "hands": data.len(), "slots": slots, "hits": hits,
            "hit_rate": hits as f64 / slots as f64, "exact": exact,
            "exact_rate": exact as f64 / data.len() as f64
        }))
    }

    /// Compare finite-sample estimates against exact posterior moments and
    /// independently against offline labels. Both arms draw the same count.
    pub fn sampling_holdout(&self, data: &[Lesson]) -> Result<serde_json::Value, String> {
        const DRAWS: usize = 32;
        if data.is_empty() {
            return Err("empty comparison".into());
        }
        let mut errors = [[0f64; 3]; 2];
        let mut rows = 0;
        for (index, lesson) in data.iter().enumerate() {
            let d = lesson.view.distribution(self);
            let marginal = d.marginals();
            let mut group = Strata::default();
            let mut pool = vec![];
            let mut hand = vec![];
            for (arm, e) in errors.iter_mut().enumerate() {
                let mut rng = ChaCha8Rng::seed_from_u64(273179000 + index as u64);
                let mut hist = vec![[0usize; 2]; lesson.held.len()];
                for _ in 0..DRAWS {
                    pool.clone_from(&d.ids);
                    hand.clear();
                    let offsets = (arm == 1).then(|| group.offsets(d.ids.len(), &mut rng));
                    d.draw_with(&mut pool, &mut hand, &mut rng, offsets)
                        .ok_or("invalid draw")?;
                    for (hist, row) in hist.iter_mut().zip(&lesson.view.rows) {
                        let n = count(&hand, row.id);
                        hist[0] += usize::from(n != 0);
                        hist[1] += n;
                    }
                }
                let mut start = 0;
                for (([seen, copies], row), &held) in
                    hist.into_iter().zip(&lesson.view.rows).zip(&lesson.held)
                {
                    let end = start + row.copies;
                    let mean = copies as f64 / DRAWS as f64;
                    e[0] += (mean - marginal[start..end].iter().sum::<f64>()).powi(2);
                    e[1] += (mean - held as f64).powi(2);
                    e[2] += (seen as f64 / DRAWS as f64 - f64::from(held != 0)).powi(2);
                    start = end;
                }
            }
            rows += lesson.held.len();
        }
        let [iid, stratified] = errors.map(|s| {
            serde_json::json!({
                "sampling_mse": s[0] / rows as f64, "copies_mse": s[1] / rows as f64,
                "presence_brier": s[2] / rows as f64
            })
        });
        Ok(
            serde_json::json!({"hands": data.len(), "rows":rows, "draws_per_hand":DRAWS,
            "iid":iid, "stratified":stratified}),
        )
    }

    /// Fit the exact conditional log-likelihood via Adam. Seed controls
    /// initialization and the order of complete hand examples.
    pub fn fit(data: &mut [Lesson], epochs: usize, seed: u64) -> Result<(Self, Vec<f64>), String> {
        Self::fit_region(data, epochs, seed, None)
    }

    /// Fit a sampler on an already filtered regional replay set.
    pub fn fit_region(
        data: &mut [Lesson],
        epochs: usize,
        seed: u64,
        region: Option<&str>,
    ) -> Result<(Self, Vec<f64>), String> {
        if epochs == 0 || data.is_empty() {
            return Err("no hands to learn".into());
        }
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let size = (FEATURES + 1) * H;
        let mut model = Self {
            retention: BTreeMap::new(),
            format: FORMAT.to_owned(),
            region: region.map(str::to_owned),
            weights: (0..size).map(|_| rng.gen_range(-0.2..0.2)).collect(),
        };
        model.validate()?;
        let mut m = vec![0.; size];
        let mut v = vec![0.; size];
        let mut grad = vec![0.; size];
        let mut it = 0_i32;
        let mut progress = vec![];
        for _ in 0..epochs {
            data.shuffle(&mut rng);
            let mut total = 0.;
            for batch in data.chunks(128) {
                grad.fill(0.);
                for row in batch {
                    total += row.accumulate(&model, &mut grad);
                }
                it += 1;
                let step = 0.006 * (1. - 0.999_f32.powi(it)).sqrt() / (1. - 0.9_f32.powi(it));
                for j in 0..size {
                    let g = grad[j] / batch.len() as f32;
                    m[j] = 0.9 * m[j] + 0.1 * g;
                    v[j] = 0.999 * v[j] + 0.001 * g * g;
                    model.weights[j] -= step * m[j] / (v[j].sqrt() + 1e-8);
                }
            }
            progress.push(total / data.len() as f64);
        }
        model.validate()?;
        Ok((model, progress))
    }
}

/// Paired held-out diagnostics of the *sampled* hands, restricted to card
/// identities with unlocated physical copies. Already revealed copies are
/// subtracted before measuring both presence and counts.
#[derive(Default)]
pub struct HandAudit {
    positions: u64,
    rows: u64,
    presence: [f64; 2],
    copies: [f64; 2],
}

impl HandAudit {
    pub fn score_replay(&mut self, net: &HandNet, g: &Game<'_>, seed: u64, samples: usize) -> bool {
        let Some(lesson) = Lesson::from_replay(g) else {
            return false;
        };
        if samples == 0 {
            return false;
        }
        let prior = HandPrior(Some(lesson.view.distribution(net)));
        let rows = &lesson.view.rows;
        let pinned: Vec<_> = rows
            .iter()
            .map(|row| count(g.revealed_hand(), row.id))
            .collect();
        let mut counts = vec![[[0usize; 2]; 2]; rows.len()];
        let mut rng = [
            ChaCha8Rng::seed_from_u64(seed),
            ChaCha8Rng::seed_from_u64(seed),
        ];
        for _ in 0..samples {
            let Some(old) = g.sample_inferred(&mut rng[0]) else {
                return false;
            };
            let Some(new) = prior.sample(g, &mut rng[1]) else {
                return false;
            };
            for (j, world) in [old, new].iter().enumerate() {
                for (i, r) in rows.iter().enumerate() {
                    let n = count(world.hand_label(), r.id) - pinned[i];
                    counts[i][j][0] += usize::from(n > 0);
                    counts[i][j][1] += n;
                }
            }
        }
        self.positions += 1;
        for (by_model, n) in counts.into_iter().zip(lesson.held) {
            self.rows += 1;
            for (j, [hits, copies]) in by_model.into_iter().enumerate() {
                self.presence[j] += (hits as f64 / samples as f64 - f64::from(n > 0)).powi(2);
                self.copies[j] += (copies as f64 / samples as f64 - n as f64).powi(2);
            }
        }
        true
    }
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({"positions":self.positions, "eligible_card_rows":self.rows,
          "presence_brier":self.presence.map(|e|e/self.rows as f64),
          "copies_mse":self.copies.map(|e|e/self.rows as f64)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strata_cover_every_quantile_and_preserve_multiplicity() {
        let mut rng = ChaCha8Rng::seed_from_u64(27012);
        let mut strata = Strata::default();
        let d = Distribution::new(vec![0, 0, 1], vec![1., 1., 3.], 2);
        let mut hits = 0;
        for _ in 0..256 {
            let mut counts = [[0; BATCH]; 3];
            for _ in 0..BATCH {
                let row = strata.offsets(3, &mut rng);
                for (i, &x) in row.iter().enumerate() {
                    counts[i][x as usize] += 1;
                }
                let mut hand = vec![];
                d.draw_with(&mut d.ids.clone(), &mut hand, &mut rng, Some(row))
                    .unwrap();
                assert_eq!(hand.len(), 2);
                assert!(count(&hand, 1) <= 1);
                hits += count(&hand, 1);
            }
            assert_eq!(counts, [[1; BATCH]; 3]);
        }
        assert!((hits as f64 / (BATCH * 256) as f64 - 6. / 7.).abs() < 0.015);
    }
    #[test]
    fn maximum_overlap_matches_exhaustive_multisets() {
        let ids = vec![0, 0, 0, 1, 1, 2];
        let weights = vec![2., 2., 2., 3., 3., 4.];
        for k in 0..=ids.len() {
            let d = Distribution::new(ids.clone(), weights.clone(), k);
            let pred = d.maximum_overlap();
            assert_eq!(pred.len(), k);
            let hands: Vec<_> = (0..(1usize << ids.len()))
                .filter(|n| n.count_ones() as usize == k)
                .map(|mask| {
                    let chosen = (0..ids.len()).filter(|i| mask & (1 << i) != 0);
                    (
                        chosen.clone().map(|i| ids[i]).collect::<Vec<_>>(),
                        chosen.map(|i| weights[i]).product::<f64>(),
                    )
                })
                .collect();
            let score = |x: &[usize]| {
                hands
                    .iter()
                    .map(|(hand, p)| {
                        p * (0..3)
                            .map(|id| count(hand, id).min(count(x, id)))
                            .sum::<usize>() as f64
                    })
                    .sum::<f64>()
            };
            assert!(hands
                .iter()
                .all(|(hand, _)| score(hand) <= score(&pred) + 1e-9));
        }
    }

    #[test]
    fn hand_checkpoints_preserve_legacy_and_regional_scopes() {
        let mut raw = serde_json::json!({
            "format": FORMAT, "weights": vec![0.; (FEATURES + 1) * H]
        });
        let shared: HandNet = serde_json::from_value(raw.clone()).unwrap();
        shared.validate().unwrap();
        assert_eq!(shared.region(), None);
        assert_eq!(serde_json::to_value(shared).unwrap(), raw);
        for tag in ["en", "zh-CN", "cn", ""] {
            raw["region"] = tag.into();
            let loaded: HandNet = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(loaded.region(), Some(tag));
            assert_eq!(loaded.validate().is_ok(), matches!(tag, "en" | "zh-CN"));
        }
    }

    #[test]
    fn exact_subset_weights_and_empirical_draws_respect_duplicate_copies() {
        // Physical hands AA, AB, AB have unnormalized weights 1,3,3.
        let d = Distribution::new(vec![0, 0, 1], vec![1., 1., 3.], 2);
        assert_eq!(d.z.last(), Some(&7.));
        assert_eq!(d.presence(0), 1.);
        assert!((d.presence(1) - 6. / 7.).abs() < 1e-12);
        assert_eq!(d.presence(2), 0.);
        for (observed, expected) in d.marginals().iter().zip([4., 4., 6.]) {
            assert!((observed - expected / 7.).abs() < 1e-12);
        }
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut hits = 0;
        for _ in 0..4096 {
            let mut pool = vec![1, 0, 0];
            let mut hand = vec![];
            d.draw(&mut pool, &mut hand, &mut rng).unwrap();
            assert_eq!(hand.len(), 2);
            assert_eq!(pool.len(), 1);
            hits += usize::from(hand.contains(&1));
        }
        assert!((hits as f64 / 4096. - 6. / 7.).abs() < 0.025);
    }

    #[test]
    fn hand_nll_uses_the_multiset_gradient() {
        let row = |id: usize, copies| {
            let mut x = [0.; FEATURES];
            x[id] = 1.;
            CardRow {
                key: id.to_string(),
                id,
                copies,
                x,
            }
        };
        let lesson = Lesson {
            view: View {
                slots: 2,
                rows: vec![row(0, 2), row(1, 1)],
            },
            held: vec![1, 1],
        };
        let mut net = HandNet {
            retention: BTreeMap::new(),
            format: FORMAT.into(),
            region: None,
            weights: vec![0.1; (FEATURES + 1) * H],
        };
        let mut grad = vec![0.; net.weights.len()];
        let loss = lesson.accumulate(&net, &mut grad);
        assert!((loss - (1.5_f64).ln()).abs() < 1e-10);
        let mut scratch = grad.clone();
        net.weights[0] += 0.001;
        let hi = lesson.accumulate(&net, &mut scratch);
        net.weights[0] -= 0.002;
        let lo = lesson.accumulate(&net, &mut scratch);
        assert!(((hi - lo) / 0.002 - f64::from(grad[0])).abs() < 0.0002);
        let metric = net.holdout(&[lesson]).unwrap();
        assert_eq!(metric["exact"], 1);
        assert_eq!(metric["hits"], 2);
        net.retention.insert("cn-x".to_owned(), 1.);
        assert!(net.validate().is_err());
        net.region = Some("zh-CN".to_owned());
        assert!(net.validate().is_ok());
        net.retention.insert("cn-x".to_owned(), 2.1);
        assert!(net.validate().is_err());
        net.retention.clear();
        net.weights.pop();
        assert!(net.validate().is_err());
    }
}
