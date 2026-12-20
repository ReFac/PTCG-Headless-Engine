//! Unsupervised soft routing over registered decks. Only the fitting corpus
//! determines IDF weights and spherical k-means centres. Never read a hand,
//! shuffle, ranking, tournament label or match result here.
use crate::{
    cards::{Effect, Kind, Trainer},
    mechanics::Power,
    Catalog, Deck, Game,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const K: usize = 8;
const STYLE: usize = 7;
const ELEMENTS: usize = 10;
const PREFIX: usize = STYLE + ELEMENTS;
type Vector = Vec<(usize, f32)>;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Profile {
    pub weights: [f32; K],
    /// Evolution, multi-prize, ability, spread, consistency, disruption,
    /// energy density, and angular novelty (one minus best cosine).
    pub features: [f32; 8],
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Router {
    region: String,
    // Local rules IDs, never printing IDs or mutable catalog offsets.
    terms: BTreeMap<String, (usize, f32)>,
    centres: [Vec<f32>; K],
    labels: [String; K],
}

fn dot(x: &Vector, y: &[f32]) -> f32 {
    x.iter().map(|&(j, w)| y[j] * w).sum()
}

fn normalize(x: &mut [f32], scale: f32) {
    let norm = x.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0. {
        for v in x {
            *v *= scale / norm;
        }
    }
}

fn best(a: &[f32]) -> usize {
    (1..a.len()).fold(0, |i, j| if a[j] > a[i] { j } else { i })
}

// Farthest-first seeds from the most central sample, then Lloyd updates on
// the unit sphere. Sorted unique rules lists make ties independent of rank.
fn cluster(xs: &[Vector], cols: usize) -> Result<[Vec<f32>; K], String> {
    let centroid = |indices: &[usize]| {
        let mut c = vec![0.; cols];
        for &i in indices {
            for &(j, v) in &xs[i] {
                c[j] += v;
            }
        }
        normalize(&mut c, 1.);
        c
    };
    let middle = centroid(&(0..xs.len()).collect::<Vec<_>>());
    let mut next = best(&xs.iter().map(|x| dot(x, &middle)).collect::<Vec<_>>());
    let mut distance = vec![1f32; xs.len()];
    let mut centres: [_; K] = std::array::from_fn(|_| {
        let c = centroid(&[next]);
        for (d, x) in distance.iter_mut().zip(xs) {
            *d = d.min(1. - dot(x, &c));
        }
        next = best(&distance);
        c
    });
    let mut previous = vec![];
    for _ in 0..48 {
        let mut groups: [Vec<usize>; K] = std::array::from_fn(|_| vec![]);
        for (i, x) in xs.iter().enumerate() {
            let scores = centres.each_ref().map(|c| dot(x, c));
            groups[best(&scores)].push(i);
        }
        if groups.iter().any(Vec::is_empty) {
            return Err("empty deck cluster".into());
        }
        if groups.as_slice() == previous {
            return Ok(centres);
        }
        centres = groups.each_ref().map(|g| centroid(g));
        previous = Vec::from(groups);
    }
    Err("deck clustering did not converge".into())
}

impl Router {
    pub fn fit(c: &Catalog, decks: &[Deck]) -> Result<Self, String> {
        let region = c.standard_region().ok_or("expected a regional catalog")?;
        let unique = decks
            .iter()
            .map(|d| c.normalize_deck(d))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if unique.len() < K {
            return Err(format!("need at least {K} distinct training lists"));
        }
        let mut docs = BTreeMap::new();
        for deck in &unique {
            c.validate(deck)?;
            for key in deck.keys() {
                *docs.entry(key.clone()).or_insert(0usize) += 1;
            }
        }
        let terms: BTreeMap<_, _> = docs
            .into_iter()
            .enumerate()
            .map(|(j, (id, df))| {
                let idf = (1. + ((unique.len() + 1) as f32 / (df + 1) as f32).ln()).min(3.);
                (id, (PREFIX + j, idf))
            })
            .collect();
        let mut r = Self {
            region: region.to_owned(),
            terms,
            centres: Default::default(),
            labels: Default::default(),
        };
        let xs = unique
            .iter()
            .map(|d| Ok(r.encode(c, &c.expand(d)?).0))
            .collect::<Result<Vec<_>, String>>()?;
        r.centres = cluster(&xs, PREFIX + r.terms.len())?;
        for (i, row) in r.centres.iter().enumerate() {
            // Human-readable representative, not an inferred label feature.
            let mut top = vec![];
            for (key, &(j, _)) in &r.terms {
                let card = c.lookup(key).ok_or("missing deck card")?;
                if let Kind::Pokemon(s) = &card.kind {
                    let strength = row[j] * (s.hp as f32 + if s.printed_basic { 0. } else { 45. });
                    if strength > 0. {
                        top.push((strength, card.name.as_str()));
                    }
                }
            }
            top.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
            let name = top.first().ok_or("cluster without a Pokémon")?.1;
            let second = top
                .iter()
                .find(|t| t.1 != name)
                .map(|t| format!(" / {}", t.1))
                .unwrap_or_default();
            r.labels[i] = format!("{} · {name}{second}", i + 1);
        }
        r.validate()?;
        Ok(r)
    }

    pub fn region(&self) -> &str {
        &self.region
    }
    pub fn labels(&self) -> [String; K] {
        self.labels.clone()
    }

    /// Matrix reuse requires the same feature order and centres, allowing
    /// small platform-dependent rounding in the fit.
    pub fn same_fit(&self, other: &Self) -> bool {
        self.region == other.region
            && self.labels == other.labels
            && self.terms.len() == other.terms.len()
            && self
                .terms
                .iter()
                .zip(&other.terms)
                .all(|((a, (i, x)), (b, (j, y)))| a == b && i == j && (x - y).abs() < 1e-5)
            && self.centres.iter().zip(&other.centres).all(|(a, b)| {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
            })
    }

    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.region(), "en" | "zh-CN")
            || self.terms.is_empty()
            || self.terms.iter().enumerate().any(|(j, (key, &(k, w)))| {
                key.is_empty() || k != PREFIX + j || !(1.0..=3.0).contains(&w)
            })
            || self.labels.iter().any(|s| s.trim().is_empty())
            || self.centres.iter().any(|row| {
                row.len() != PREFIX + self.terms.len()
                    || row.iter().any(|x| !x.is_finite() || *x < 0.)
                    || (row.iter().map(|v| v * v).sum::<f32>() - 1.).abs() > 1e-4
            })
        {
            return Err("invalid archetype router".into());
        }
        Ok(())
    }

    // Both entry points follow exactly the same counting and accumulation
    // order, including when a human selected multiple arts of one rules card.
    fn encode(&self, c: &Catalog, ids: &[usize]) -> (Vector, [f32; 8]) {
        let mut ids = ids
            .iter()
            .map(|&i| c.printing(i).map_or(i, |p| p.rules_index))
            .collect::<Vec<_>>();
        ids.sort_unstable();
        let mut style = [0.; STYLE];
        let mut types = [0.; ELEMENTS];
        let mut v = Vec::with_capacity(PREFIX + ids.len());
        let mut norm2 = 0.;
        for copies in ids.chunk_by(|a, b| a == b) {
            let card = &c.cards[copies[0]];
            let n = copies.len() as f32;
            let mass = match &card.kind {
                Kind::Pokemon(s) => {
                    types[s.element as usize] += n;
                    style[0] += n * f32::from(!s.printed_basic);
                    style[1] += n * f32::from(s.prizes > 1);
                    style[2] += n * f32::from(s.power.is_some());
                    if matches!(s.power, Some(Power::Bomb | Power::MoveDamage | Power::Hawk))
                        || s.attacks.iter().any(|a| {
                            matches!(
                                a.effect,
                                Effect::Counters(_)
                                    | Effect::Spread
                                    | Effect::SpreadTwo
                                    | Effect::Splash(_)
                                    | Effect::Volley(_)
                                    | Effect::Shadow
                                    | Effect::Snipe
                                    | Effect::Aim(_)
                            )
                        })
                    {
                        style[3] += n;
                    }
                    if let Some(base) = &s.evolves_from {
                        if ids.iter().any(|&i| &c.cards[i].name == base) {
                            1.35
                        } else {
                            1.
                        }
                    } else if s.prizes > 1 {
                        1.1
                    } else {
                        0.8
                    }
                }
                Kind::Trainer(t) => {
                    if t.searches()
                        || matches!(
                            t,
                            Trainer::Arven
                                | Trainer::Draw3
                                | Trainer::Carmine
                                | Trainer::Lillie
                                | Trainer::Research
                                | Trainer::Candy
                                | Trainer::BoxSearch
                        )
                    {
                        style[4] += n;
                    }
                    if matches!(
                        t,
                        Trainer::Boss
                            | Trainer::Catcher
                            | Trainer::CounterCatcher
                            | Trainer::Hammer
                            | Trainer::Judge
                            | Trainer::Iono
                            | Trainer::Prime
                    ) {
                        style[5] += n;
                    }
                    0.38
                }
                Kind::Energy(e) => {
                    types[*e as usize] += n;
                    style[6] += n;
                    0.15
                }
                Kind::Special(_) => {
                    style[6] += n;
                    0.6
                }
                Kind::Tool(_) | Kind::Stadium(_) => 0.52,
            };
            let term = self.terms.get(&card.id);
            let weight = mass * n.sqrt() * term.map_or(3., |&(_, idf)| idf);
            // Unseen cards have no dot product, but still add to the norm.
            norm2 += weight * weight;
            if let Some(&(j, _)) = term {
                v.push((j, weight));
            }
        }
        let mut features = [0.; 8];
        for (j, limit) in [14., 10., 16., 8., 20., 10., 20.].into_iter().enumerate() {
            style[j] = (style[j] / limit).min(1.);
            features[j] = style[j];
        }
        let scale = (0.7 / norm2).sqrt();
        for (_, value) in &mut v {
            *value *= scale;
        }
        normalize(&mut style, 0.12f32.sqrt());
        normalize(&mut types, 0.18f32.sqrt());
        v.extend(
            style
                .into_iter()
                .chain(types)
                .enumerate()
                .filter(|&(_, x)| x > 0.),
        );
        (v, features)
    }

    fn route(&self, c: &Catalog, ids: &[usize]) -> Profile {
        let (v, mut features) = self.encode(c, ids);
        let scores = self.centres.each_ref().map(|row| dot(&v, row));
        let peak = scores[best(&scores)];
        features[7] = (1. - peak).clamp(0., 1.);
        // Low similarity gradually fades towards the uniform mixture.
        let confidence = (peak / 0.65).clamp(0., 1.);
        let mut weights = scores.map(|s| ((s - peak) * 12.).exp());
        let z = weights.iter().sum::<f32>();
        for w in &mut weights {
            *w = confidence * (*w / z) + (1. - confidence) / K as f32;
        }
        Profile { weights, features }
    }

    pub fn profile(&self, c: &Catalog, deck: &Deck) -> Result<Profile, String> {
        if Some(self.region()) != c.standard_region() {
            return Err("archetype router region mismatch".into());
        }
        Ok(self.route(c, &c.expand(deck)?))
    }

    pub fn profiles(&self, g: &Game<'_>) -> [Profile; 2] {
        g.public_decklists().map(|ids| self.route(g.catalog(), ids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::project_root;

    fn list(rank: usize) -> Deck {
        let path = project_root().join(format!("decks/fuzhou/{rank:02}.json"));
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn corpus() -> [Deck; K] {
        [1, 4, 5, 6, 8, 18, 27, 29].map(list)
    }

    #[test]
    fn fit_is_independent_of_placement_order_repeats_and_art() {
        let c = Catalog::standard("zh-CN", Default::default())
            .unwrap()
            .with_printings()
            .unwrap();
        let decks = corpus();
        let router = Router::fit(&c, &decks).unwrap();
        let mut altered = c.printed_deck(&decks[2]).unwrap();
        let (id, alt) = altered
            .keys()
            .find_map(|id| {
                let j = c.deck_index(id)?;
                let k = c.versions(j).iter().find(|&&i| i != j)?;
                Some((id.clone(), c.deck_key(*k).to_string()))
            })
            .unwrap();
        let n = altered.remove(&id).unwrap();
        altered.insert(alt, n);
        let mut reordered = decks.to_vec();
        reordered.reverse();
        reordered.push(altered.clone());
        let refit = Router::fit(&c, &reordered).unwrap();
        assert_eq!(
            serde_json::to_vec(&router).unwrap(),
            serde_json::to_vec(&refit).unwrap()
        );
        let base = router.profile(&c, &decks[2]).unwrap();
        assert_eq!(base, router.profile(&c, &altered).unwrap());
        let tweak = router.profile(&c, &list(14)).unwrap();
        // Replacing one of three Boss's Orders with a stadium is visible,
        // but the rest of this evolution line still identifies the family.
        assert_eq!(best(&base.weights), best(&tweak.weights));
        assert!(base.features[5] > tweak.features[5]);
        assert!(tweak.features[7] > base.features[7]);
        let seen = decks
            .iter()
            .map(|d| best(&router.profile(&c, d).unwrap().weights))
            .collect::<BTreeSet<_>>();
        assert_eq!(seen.len(), K);
        let expected = [base, tweak];
        for seed in [20, 12345] {
            let mut game = Game::new(&c, [&altered, &list(14)], seed, 1024).unwrap();
            for _ in 0..15 {
                assert_eq!(router.profiles(&game), expected);
                if game.outcome().is_some() {
                    break;
                }
                game.step(0).unwrap();
            }
        }
    }

    #[test]
    fn mismatched_routers_are_rejected_and_novel_decks_keep_soft_weights() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let decks = corpus();
        assert!(Router::fit(&c, &decks[..K - 1]).is_err());
        let mut router = Router::fit(&c, &decks).unwrap();
        assert!(router.profile(&c, &Deck::new()).is_err());
        let en = Catalog::standard("en", Default::default()).unwrap();
        assert!(router.profile(&en, &decks[0]).is_err());
        let path = project_root().join("decks/zh-CN-fire.json");
        let unknown: Deck = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let p = router.profile(&c, &unknown).unwrap();
        assert!(p.features.iter().all(|x| (0.0..=1.0).contains(x)));
        assert!(p.features[7] > 0.3);
        assert!((p.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
        assert!(p.weights.iter().all(|&x| x > 0. && x < 0.9));
        let original = router.centres[0].pop().unwrap();
        assert!(router.validate().is_err());
        router.centres[0].push(original);
        router.terms.values_mut().next().unwrap().1 = f32::NAN;
        assert!(router.validate().is_err());
    }
}
