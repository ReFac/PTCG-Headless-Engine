//! Pick one real list per frozen router centre before any matches. The field
//! includes every distinct training registration and preserves its frequency.
//! registered_field zh-CN|en [distribution.json]
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{
        archetype::{Router, K},
        league::League,
        Master, TurnGuard,
    },
    Catalog, Deck, Game,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    error::Error,
    fs, thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
pub mod data;
#[path = "league/events.rs"]
pub mod events;

const USAGE: &str = "registered_field zh-CN|en [distribution.json]";
const LIMIT: Duration = Duration::from_secs(10);
const STRESS: f64 = 0.2;
const MIN_GROUP_PAIRS: usize = 64;

#[derive(Deserialize, Serialize)]
struct Source {
    event: String,
    date: String,
    rank: usize,
    archetype: String,
}

#[derive(Serialize)]
struct Registration {
    #[serde(flatten)]
    source: Source,
    training_index: usize,
    group: usize,
    similarity: f32,
    registrations: usize,
}

// Count only registrations matching an entire eligible list. Duplicate entries
// affect probabilities, never introduce a new candidate or opponent.
fn field(c: &Catalog, region: &str, decks: &[Deck], router: &Router) -> Result<Vec<Registration>> {
    let root = project_root();
    let dir = root.join(format!("data/events/{region}"));
    #[derive(Deserialize)]
    struct Split {
        train: Vec<usize>,
        excluded: BTreeMap<usize, String>,
    }
    let split: Split = serde_json::from_slice(&fs::read(dir.join("split.json"))?)?;
    let indices: BTreeMap<_, _> = decks.iter().enumerate().map(|(i, d)| (d, i)).collect();
    let mut freq = vec![1usize; decks.len()];
    let mut sources = vec![];
    if region == "zh-CN" {
        let finals = fs::read_to_string(root.join("data/recent/decks.jsonl"))?;
        let rows = finals
            .lines()
            .map(serde_json::from_str::<Source>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for row in rows {
            if data::TRAIN.contains(&row.rank) {
                sources.push(row);
            } else if !data::HOLDOUT.contains(&row.rank) {
                let d = data::read(&root, c, row.rank)?;
                if let Some(&i) = indices.get(&d) {
                    freq[i] += 1;
                }
            }
        }
        if sources.iter().map(|r| r.rank).ne(data::TRAIN) {
            return Err("misaligned finals metadata".into());
        }
    }
    let archive = fs::read_to_string(dir.join("decks.jsonl"))?;
    for line in archive.lines() {
        let row: Source = serde_json::from_str(line)?;
        if split.train.contains(&row.rank) {
            sources.push(row);
        } else if matches!(
            split.excluded.get(&row.rank).map(String::as_str),
            Some("duplicate_registration" | "already_in_training")
        ) {
            let list = serde_json::from_str::<events::Entry>(line)?;
            if let Some(&i) = indices.get(&c.normalize_deck(&list.deck)?) {
                freq[i] += 1;
            }
        }
    }
    if sources.len() != decks.len() {
        return Err("incomplete registration metadata".into());
    }
    sources
        .into_iter()
        .enumerate()
        .map(|(i, source)| {
            let p = router.profile(c, &decks[i])?;
            let group = (1..K).fold(0, |a, b| if p.weights[b] > p.weights[a] { b } else { a });
            Ok(Registration {
                source,
                training_index: i,
                group,
                similarity: 1. - p.features[7],
                registrations: freq[i],
            })
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mix {
    region: String,
    groups: Option<[f64; K]>,
    weights: Option<Vec<f64>>,
    training_fnv1a64: Option<String>,
}

fn normalize(values: &mut [f64]) -> Result<()> {
    let total = values.iter().sum::<f64>();
    if values.iter().any(|v| *v < 0.) || !total.is_finite() || total <= 0. {
        return Err("weights must be nonnegative and have positive finite mass".into());
    }
    for v in values {
        *v /= total;
    }
    Ok(())
}

fn distribution(
    field: &[Registration],
    custom: Option<Mix>,
    region: &str,
    hash: &str,
) -> Result<Vec<f64>> {
    let mut weights = field
        .iter()
        .map(|r| r.registrations as f64)
        .collect::<Vec<_>>();
    if let Some(mix) = custom {
        if mix.region != region || mix.training_fnv1a64.as_deref().is_some_and(|h| h != hash) {
            return Err("wrong region or training pool".into());
        }
        match (mix.groups, mix.weights) {
            (Some(mut groups), None) => {
                normalize(&mut groups)?;
                let mut totals = [0.; K];
                for (r, &w) in field.iter().zip(&weights) {
                    totals[r.group] += w;
                }
                for (r, w) in field.iter().zip(&mut weights) {
                    *w *= groups[r.group] / totals[r.group];
                }
            }
            (None, Some(w)) if w.len() == field.len() && mix.training_fnv1a64.is_some() => {
                weights = w;
            }
            _ => return Err("provide group masses or a fingerprint and all deck weights".into()),
        }
    }
    normalize(&mut weights)?;
    Ok(weights)
}

struct Arena<'a> {
    c: &'a Catalog,
    model: &'a Master,
    decks: &'a [Deck],
}
impl Arena<'_> {
    fn play(
        &self,
        ids: [usize; 2],
        seed: u64,
        seat: usize,
        interventions: &mut usize,
    ) -> std::result::Result<char, String> {
        let lists = [&self.decks[ids[seat]], &self.decks[ids[1 - seat]]];
        let mut g = Game::new(self.c, lists, seed, data::LIMIT)?;
        let mut guard = TurnGuard::default();
        let mut spent = [Duration::ZERO; 2];
        let mut turn = g.turn();
        while g.outcome().is_none() {
            if turn != g.turn() {
                turn = g.turn();
                spent = [Duration::ZERO; 2];
            }
            let actor = g.actor();
            let start = Instant::now();
            let action = guard.check(&g, self.model.policy(&g));
            spent[actor] += start.elapsed();
            if spent[actor] >= LIMIT {
                return Ok('T');
            }
            g.step(action)?;
        }
        *interventions += guard.interventions;
        g.audit(lists)?;
        let end = g.outcome().unwrap();
        match end.reason {
            Reason::StepLimit => Ok('X'),
            Reason::Prizes
            | Reason::EmptyField
            | Reason::DeckOut
            | Reason::VictorySymbol
            | Reason::Simultaneous => Ok(match end.reward()[seat] {
                1 => 'W',
                -1 => 'L',
                _ => 'D',
            }),
            other => Err(format!("invalid game ending {other:?}")),
        }
    }

    fn run(&self, choices: [usize; K], counts: &[usize], base: u64) -> Result<Vec<Matches>> {
        let workers = thread::available_parallelism()?.get().min(14);
        let worker = |j| -> std::result::Result<Vec<_>, String> {
            let mut out = vec![];
            for b in (j..counts.len()).step_by(workers) {
                let mut games: [String; K] = Default::default();
                let mut guards = 0;
                for i in 0..counts[b] {
                    // Shared across all candidates so comparisons use the same seeds.
                    let seed = base | ((b as u64) << 32) | i as u64;
                    for (g, &a) in choices.iter().enumerate() {
                        for seat in 0..2 {
                            games[g].push(self.play([a, b], seed, seat, &mut guards)?);
                        }
                    }
                }
                out.push(Matches {
                    opponent: b,
                    games,
                    guard_interventions: guards,
                });
            }
            Ok(out)
        };
        let mut rows = thread::scope(|s| {
            let tasks = (0..workers)
                .map(|j| s.spawn(move || worker(j)))
                .collect::<Vec<_>>();
            let mut rows = vec![];
            for task in tasks {
                rows.extend(task.join().map_err(|_| "field worker panicked")??);
            }
            Ok::<_, String>(rows)
        })?;
        rows.sort_unstable_by_key(|m| m.opponent);
        Ok(rows)
    }
}

#[derive(Serialize)]
struct Matches {
    opponent: usize,
    games: [String; K],
    guard_interventions: usize,
}

// Exclude BOTH seats for ALL representatives on a failed deal, keeping the
// same sample for each candidate. Never silently transfer mass between lists.
fn matched(m: &Matches) -> Result<([f64; K], usize)> {
    let mut scores = [0.; K];
    let mut valid = 0;
    for i in (0..m.games[0].len()).step_by(2) {
        let pair = m.games.each_ref().map(|s| &s.as_bytes()[i..i + 2]);
        if pair
            .iter()
            .any(|g| g.iter().any(|ch| matches!(ch, b'X' | b'T')))
        {
            continue;
        }
        valid += 1;
        for (sum, games) in scores.iter_mut().zip(pair) {
            for game in games {
                *sum += match game {
                    b'W' => 1.,
                    b'D' => 0.5,
                    b'L' => 0.,
                    _ => return Err("invalid outcome".into()),
                };
            }
        }
    }
    if valid == 0 {
        return Err("no valid paired deals for a scheduled opponent".into());
    }
    Ok((scores.map(|s| s / (2 * valid) as f64), valid))
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (region, mix) = match args.as_slice() {
        [r] => (r, None),
        [r, path] => (r, Some(serde_json::from_slice::<Mix>(&fs::read(path)?)?)),
        _ => return Err(USAGE.into()),
    };
    if !matches!(region.as_str(), "zh-CN" | "en") {
        return Err(USAGE.into());
    }
    let c = Catalog::standard(region, Default::default())?;
    let decks = events::training(&c, region)?;
    let hash = events::fingerprint(&serde_json::to_vec(&decks)?);
    let root = project_root().join("models/registered");
    let files = [
        "transfer.bin".to_owned(),
        format!("event-{region}.json"),
        format!("hand-{region}.json"),
    ];
    let paths = files.each_ref().map(|s| root.join(s));
    let policy = League::load_for(&paths[1], region)?;
    if !policy.has_experts()
        || policy
            .registered
            .as_ref()
            .is_none_or(|r| r.training_fnv1a64 != hash)
    {
        return Err("expected the registered expert for this training pool".into());
    }
    let model = Master::load_league(&c, &paths[0], &paths[1], &paths[2])?;
    let mut hashes = BTreeMap::new();
    for (name, path) in files.iter().zip(&paths) {
        hashes.insert(name, events::fingerprint(&fs::read(path)?));
    }
    let checkpoint: Value = serde_json::from_slice(&fs::read(&paths[1])?)?;
    let router: Router = serde_json::from_value(checkpoint["experts"]["router"].clone())?;
    if !router.same_fit(&Router::fit(&c, &decks)?) {
        return Err("misaligned expert router".into());
    }
    let field = field(&c, region, &decks, &router)?;
    let custom = mix.is_some();
    let weights = distribution(&field, mix, region, &hash)?;
    let mut sizes = [0usize; K];
    let mut masses = [0.; K];
    let mut chosen = [usize::MAX; K];
    for (r, w) in field.iter().zip(&weights) {
        let g = r.group;
        sizes[g] += 1;
        masses[g] += w;
        if chosen[g] == usize::MAX || field[chosen[g]].similarity < r.similarity {
            chosen[g] = r.training_index;
        }
    }
    if sizes.contains(&0) {
        return Err("empty training archetype".into());
    }
    let floor = if region == "en" { 3 } else { 6 };
    let counts = field
        .iter()
        .map(|r| floor.max(MIN_GROUP_PAIRS.div_ceil(sizes[r.group])))
        .collect::<Vec<_>>();
    let seed = 0xba00_0000_0000_0000 | (u64::from(region == "en") << 55);
    let rows = Arena {
        c: &c,
        model: &model,
        decks: &decks,
    }
    .run(chosen, &counts, seed)?;
    let mut table = [[0.; K]; K];
    let mut scores = [0.; K];
    let mut valid = 0;
    for m in &rows {
        let (values, n) = matched(m)?;
        valid += n;
        let b = m.opponent;
        let group = field[b].group;
        for (i, v) in values.iter().enumerate() {
            table[i][group] += weights[b] * v;
            scores[i] += weights[b] * v;
        }
    }
    let labels = router.labels();
    let mut reps = vec![];
    let mut robust = [0.; K];
    for (i, &id) in chosen.iter().enumerate() {
        let opponent_scores: [Option<f64>; K] =
            std::array::from_fn(|j| (masses[j] > 0.).then(|| table[i][j] / masses[j]));
        let (worst_group, worst) = opponent_scores
            .iter()
            .enumerate()
            .filter_map(|(g, s)| s.map(|v| (g, v)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        robust[i] = (1. - STRESS) * scores[i] + STRESS * worst;
        let mut rep = serde_json::to_value(&field[id])?;
        let obj = rep.as_object_mut().unwrap();
        obj.insert("label".into(), json!(labels[i]));
        obj.insert("score".into(), json!(scores[i]));
        obj.insert("robust_score".into(), json!(robust[i]));
        obj.insert("worst_group".into(), json!(worst_group));
        obj.insert("worst_score".into(), json!(worst));
        obj.insert("by_group".into(), json!(opponent_scores));
        reps.push(rep);
    }
    let ranking = |values: [f64; K]| {
        let mut order = std::array::from_fn::<_, K, _>(|i| i);
        order.sort_by(|&a, &b| values[b].total_cmp(&values[a]));
        order.map(|i| chosen[i])
    };
    let scheduled = counts.iter().sum::<usize>() * K;
    let report = json!({
        "region":region,"training_decks":decks.len(),"training_fnv1a64":hash,"model_fnv1a64":hashes,
        "controller":files[1],"sims":0,"timeout_ms":LIMIT.as_millis(),"step_limit":data::LIMIT,
        "registrations":field.iter().map(|r|r.registrations).sum::<usize>(),"field":field,"weights":weights,"custom_weights":custom,
        "group_sizes":sizes,"group_weights":masses,"representatives":reps,
        "ranking":ranking(scores),"robust_ranking":ranking(robust),"stress_fraction":STRESS,
        "seed_base":seed.to_string(),"pairs_per_opponent":counts,"scheduled_games":scheduled*2,
        "valid_games":valid*2*K,"excluded_pairs":scheduled-valid*K,"matches":rows,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_mixes_are_bounded_and_never_change_decks() {
        let field = (0..=K)
            .map(|i| Registration {
                source: Source {
                    event: "training".to_owned(),
                    date: String::new(),
                    rank: i + 1,
                    archetype: String::new(),
                },
                training_index: i,
                group: i % K,
                similarity: 1.,
                registrations: if i == K { 3 } else { 1 },
            })
            .collect::<Vec<_>>();
        let custom = |v| {
            distribution(
                &field,
                Some(serde_json::from_value(v).unwrap()),
                "en",
                "pool",
            )
        };
        let mut groups = [0.; K];
        groups[0] = 2.;
        let weights = custom(json!({"region":"en","groups":groups})).unwrap();
        assert_eq!(weights[0], 0.25);
        assert_eq!(weights[K], 0.75);
        assert!(custom(json!({"region":"zh-CN","groups":groups})).is_err());
        assert!(custom(json!({"region":"en","groups": [0,0,0,0,0,0,0,0]})).is_err());
        assert!(custom(json!({"region":"en","groups": [1,-1,1,1,1,1,1,1]})).is_err());
        let raw = [1.; K + 1];
        assert!(custom(json!({"region":"en","weights":raw})).is_err());
        assert!(custom(json!({"region":"en","weights":raw,"training_fnv1a64":"other"})).is_err());
        let equal = custom(json!({"region":"en","weights":raw,"training_fnv1a64":"pool"})).unwrap();
        assert_eq!(equal, [1. / (K as f64 + 1.); K + 1]);
        assert!(normalize(&mut [f64::NAN]).is_err());
        assert!(normalize(&mut [f64::MAX, f64::MAX]).is_err());
    }

    #[test]
    fn failed_seat_excludes_the_whole_shared_deal() {
        let mut m = Matches {
            opponent: 0,
            guard_interventions: 0,
            games: std::array::from_fn(|_| "WWLDLL".to_owned()),
        };
        m.games[0] = "WTDDLL".to_owned();
        m.games[1] = "WWLDXL".to_owned();
        let (scores, n) = matched(&m).unwrap();
        assert_eq!(n, 1);
        assert_eq!(scores[0], 0.5);
        assert_eq!(scores[1..], [0.25; K - 1]);
        m.games[2] = "WWXTLL".to_owned();
        assert!(matched(&m).is_err());
    }
}
