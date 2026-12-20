//! Fit on the PPO training lists only. Freeze the regional controllers before
//! measuring pairwise matchups, so today's learned experts never label themselves.
//! cargo run --release --locked --example expert_matrix -- zh-CN 64
use cardlab::{
    cards::Kind,
    game::Reason,
    library::project_root,
    neural::{
        archetype::{Router, K},
        Master, TurnGuard,
    },
    Catalog, Deck, Game,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    error::Error,
    fs, thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
mod events;

const USAGE: &str = "expert_matrix en|zh-CN PAIRS_PER_MATCHUP [--events]
expert_matrix en|zh-CN --check MATRIX.json [--events]
expert_matrix --inspect MATRIX.json DECK.json [DECK.json ...]";
const PRIOR_GAMES: f64 = 16.;
const SEED: u64 = 0xd700_0000_0000_0000;

use events::fingerprint;

fn group(weights: &[f32; K]) -> usize {
    // Stable tie break in favour of the first cluster.
    (1..K).fold(0, |a, b| if weights[b] > weights[a] { b } else { a })
}

// support[n-1] = number of lists containing at least n copies. A staple may
// have core copies AND flexible additional copies. Never pool by card name.
fn roles(support: &[usize], size: usize, energy: bool) -> [usize; 3] {
    let core = support.iter().take_while(|&&n| 5 * n >= 4 * size).count();
    let tech = usize::from(!energy && support.len() == 1 && 5 * support[0] <= size);
    [core, support.len() - core - tech, tech]
}

fn slots(c: &Catalog, decks: &[Deck], members: &[usize]) -> Result<Value> {
    let mut cards = BTreeMap::<String, Vec<usize>>::new();
    for &id in members {
        for (key, count) in c.normalize_deck(&decks[id])? {
            let support = cards.entry(key).or_default();
            if support.len() < count {
                support.resize(count, 0);
            }
            for n in &mut support[..count] {
                *n += 1;
            }
        }
    }
    let mut out = BTreeMap::new();
    for (id, support) in cards {
        let card = c.lookup(&id).ok_or("missing training card")?;
        let [core, flex, tech_candidate] = roles(
            &support,
            members.len(),
            matches!(card.kind, Kind::Energy(_)),
        );
        out.insert(
            id,
            json!({
                "name":card.name, "support":support, "core":core,
                "flex":flex, "tech_candidate":tech_candidate
            }),
        );
    }
    Ok(json!(out))
}

// Classify new lists without refitting or using their names or results.
fn inspect(path: &str, decks: &[String]) -> Result<()> {
    #[derive(serde::Deserialize)]
    struct Report {
        router: Router,
        groups: [Group; K],
    }
    #[derive(serde::Deserialize)]
    struct Group {
        index: usize,
        slots: BTreeMap<String, Slot>,
    }
    #[derive(serde::Deserialize)]
    struct Slot {
        core: usize,
        flex: usize,
        tech_candidate: usize,
    }
    let Report { router, groups } = serde_json::from_slice(&fs::read(path)?)?;
    router.validate()?;
    let c = Catalog::standard(router.region(), Default::default())?;
    let labels = router.labels();
    for file in decks {
        let deck = serde_json::from_slice(&fs::read(file)?)?;
        let profile = router.profile(&c, &deck)?;
        let i = group(&profile.weights);
        let nearest = &groups[i];
        if nearest.index != i {
            return Err("misaligned group indices".into());
        }
        let mut cards = BTreeMap::new();
        for (id, count) in c.normalize_deck(&deck)? {
            let mut n = count;
            let mut take = |limit| {
                let selected = n.min(limit);
                n -= selected;
                selected
            };
            let (core, flex, tech) = nearest.slots.get(&id).map_or((0, 0, 0), |s| {
                (take(s.core), take(s.flex), take(s.tech_candidate))
            });
            let name = &c.lookup(&id).ok_or("missing card")?.name;
            cards.insert(
                id,
                json!({
                    "name":name, "core":core, "flex":flex, "tech_candidate":tech, "unseen":n
                }),
            );
        }
        println!(
            "{}",
            json!({
                "file":file, "region":router.region(), "nearest":labels[i],
                "max_weight":profile.weights[i], "similarity":1.-profile.features[7],
                "profile":profile, "cards":cards
            })
        );
    }
    Ok(())
}

struct Arena<'a> {
    catalog: &'a Catalog,
    model: &'a Master,
    decks: &'a [Deck],
    groups: [Vec<usize>; K],
    timeout: Duration,
    pairs: u32,
    seed: u64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Matchup {
    groups: [usize; 2],
    seed_start: String,
    wins: u64,
    draws: u64,
    losses: u64,
    guard_interventions: usize,
    invalid_pairs: u64,
    samples: Vec<(usize, usize, char, char)>,
}

fn verify_results(data: &Value, groups: &[Vec<usize>; K]) -> Result<()> {
    let pairs = data["pairs_per_matchup"]
        .as_u64()
        .ok_or("missing pair count")?;
    let rows: Vec<Matchup> = serde_json::from_value(data["matchups"].clone())?;
    let mut matrix = [[0.5_f32; K]; K];
    let mut expected = (0..K).flat_map(|i| (i + 1..K).map(move |j| [i, j]));
    for row in rows {
        let [i, j] = row.groups;
        if expected.next() != Some([i, j])
            || row.invalid_pairs != 0
            || row.samples.len() as u64 != pairs
        {
            return Err("missing or invalid group pairing".into());
        }
        let mut counts = [0_u64; 3];
        for &(a, b, x, y) in &row.samples {
            if !groups[i].contains(&a) || !groups[j].contains(&b) {
                return Err("matchup includes a list outside the training group".into());
            }
            for result in [x, y] {
                counts[match result {
                    'W' => 0,
                    'D' => 1,
                    'L' => 2,
                    _ => return Err("invalid matchup result".into()),
                }] += 1;
            }
        }
        if counts != [row.wins, row.draws, row.losses] {
            return Err("matchup totals disagree with individual games".into());
        }
        matrix[i][j] = row.score();
        matrix[j][i] = 1. - matrix[i][j];
    }
    if pairs == 0
        || expected.next().is_some()
        || data["prior_games"] != PRIOR_GAMES
        || data["valid_games"] != pairs * (K * (K - 1)) as u64
        || serde_json::from_value::<[[f32; K]; K]>(data["matrix"].clone())? != matrix
    {
        return Err("inconsistent matchup matrix".into());
    }
    Ok(())
}

impl Matchup {
    fn score(&self) -> f32 {
        let n = (self.wins + self.draws + self.losses) as f64;
        ((self.wins as f64 + 0.5 * (self.draws as f64 + PRIOR_GAMES)) / (n + PRIOR_GAMES)) as f32
    }
    fn record(&mut self, [a, b]: [usize; 2], results: [char; 2]) {
        self.samples.push((a, b, results[0], results[1]));
        if !results.iter().all(|x| matches!(x, 'W' | 'D' | 'L')) {
            self.invalid_pairs += 1;
            return;
        }
        for outcome in results {
            match outcome {
                'W' => self.wins += 1,
                'D' => self.draws += 1,
                'L' => self.losses += 1,
                _ => unreachable!(),
            }
        }
    }
}

impl Arena<'_> {
    fn play(
        &self,
        ids: [usize; 2],
        seed: u64,
        seat: usize,
        guards: &mut usize,
    ) -> std::result::Result<char, String> {
        // Swap registration order as well as the seat scored, always using
        // the same deal seed. Policy at budget zero is deterministic.
        let decks = [&self.decks[ids[seat]], &self.decks[ids[1 - seat]]];
        let mut g = Game::new(self.catalog, decks, seed, data::LIMIT)?;
        let mut guard = TurnGuard::default();
        let mut turn = g.turn();
        let mut spent = [Duration::ZERO; 2];
        while g.outcome().is_none() {
            if turn != g.turn() {
                spent = [Duration::ZERO; 2];
                turn = g.turn();
            }
            let actor = g.actor();
            let start = Instant::now();
            let pick = guard.check(&g, self.model.policy(&g));
            spent[actor] += start.elapsed();
            if spent[actor] >= self.timeout {
                *guards += guard.interventions;
                return Ok('T');
            }
            g.step(pick)?;
        }
        *guards += guard.interventions;
        g.audit(decks)?;
        let out = g.outcome().unwrap();
        match out.reason {
            Reason::StepLimit => Ok('X'),
            Reason::Prizes
            | Reason::EmptyField
            | Reason::DeckOut
            | Reason::Simultaneous
            | Reason::VictorySymbol => Ok(match out.winner {
                Some(w) if w == seat => 'W',
                Some(_) => 'L',
                None => 'D',
            }),
            _ => Err(format!("unexpected terminal reason {:?}", out.reason)),
        }
    }
    fn matchup(&self, groups: [usize; 2]) -> std::result::Result<Matchup, String> {
        let [i, j] = groups;
        let base = self.seed | ((i as u64) << 40) | ((j as u64) << 32);
        let mut row = Matchup {
            groups,
            seed_start: base.to_string(),
            wins: 0,
            draws: 0,
            losses: 0,
            guard_interventions: 0,
            invalid_pairs: 0,
            samples: Vec::new(),
        };
        for index in 0..self.pairs {
            let seed = base + u64::from(index);
            let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x77fb_3024_e315);
            let ids = groups.map(|k| {
                let members = &self.groups[k];
                members[rng.gen_range(0..members.len())]
            });
            let mut results = [' '; 2];
            for (seat, result) in results.iter_mut().enumerate() {
                *result = self
                    .play(ids, seed, seat, &mut row.guard_interventions)
                    .map_err(|e| format!("groups {groups:?}, seed {seed}, seat {seat}: {e}"))?;
            }
            row.record(ids, results);
        }
        if row.invalid_pairs == u64::from(self.pairs) {
            return Err(format!("no valid pairs for groups {groups:?}"));
        }
        Ok(row)
    }
    fn run(&self) -> Result<Vec<Matchup>> {
        let jobs: Vec<_> = (0..K)
            .flat_map(|i| (i + 1..K).map(move |j| [i, j]))
            .collect();
        let workers = thread::available_parallelism()?.get().min(jobs.len());
        thread::scope(|scope| {
            let worker = |id: usize| {
                jobs.iter()
                    .skip(id)
                    .step_by(workers)
                    .map(|&pair| self.matchup(pair))
                    .collect::<std::result::Result<Vec<_>, _>>()
            };
            let handles: Vec<_> = (0..workers)
                .map(|i| scope.spawn(move || worker(i)))
                .collect();
            let mut rows = vec![];
            for h in handles {
                rows.extend(h.join().map_err(|_| "matchup worker panicked")??);
            }
            rows.sort_by_key(|row| row.groups);
            Ok(rows)
        })
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    if let [mode, path, decks @ ..] = args.as_slice() {
        if mode == "--inspect" && !decks.is_empty() {
            return inspect(path, decks);
        }
    }
    let use_events = args.last().is_some_and(|s| s == "--events");
    let args = &args[..args.len() - usize::from(use_events)];
    let (region, pairs, verify) = match args {
        [region, count] => (region, count.parse::<u32>()?, None),
        [region, flag, file] if flag == "--check" => (region, 1, Some(file)),
        _ => return Err(USAGE.into()),
    };
    if !matches!(region.as_str(), "zh-CN" | "en") || pairs == 0 {
        return Err(USAGE.into());
    }
    let root = project_root();
    let c = Catalog::standard(region, Default::default())?;
    let decks = events::training(&c, region)?;
    let ranks = if region == "zh-CN" {
        &data::TRAIN[..]
    } else {
        &[]
    };
    let event_ranks: Vec<_> = events::load(&c, region, true)?
        .into_iter()
        .map(|(rank, _)| rank)
        .collect();
    let router = Router::fit(&c, &decks)?;
    router.validate()?;
    let mut groups: [Vec<usize>; K] = Default::default();
    for (i, d) in decks.iter().enumerate() {
        let profile = router.profile(&c, d)?;
        groups[group(&profile.weights)].push(i);
    }
    if groups.iter().any(Vec::is_empty) {
        return Err("empty training cluster".into());
    }
    let labels = router.labels();
    let mut details = vec![];
    for (k, ids) in groups.iter().enumerate() {
        details
            .push(json!({"index":k,"label":labels[k],"members":ids,"slots":slots(&c,&decks,ids)?}));
    }
    let files = [
        "transfer.bin".to_owned(),
        format!("league-{region}.json"),
        format!("hand-{region}.json"),
    ];
    let models = std::env::var_os("PTCG_REGISTERED_MODELS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("models/registered"));
    let paths = files.each_ref().map(|f| models.join(f));
    let mut weights = BTreeMap::new();
    for (name, path) in files.iter().zip(&paths) {
        weights.insert(name, fingerprint(&fs::read(path)?));
    }
    let training_hash = fingerprint(&serde_json::to_vec(&decks)?);
    let policy = cardlab::neural::league::League::load_for(&paths[1], region)?;
    if policy
        .registered
        .as_ref()
        .is_none_or(|r| r.training_fnv1a64 != training_hash)
        || policy.has_experts()
    {
        return Err("expected a verified regional policy trained on this pool".into());
    }
    policy.check_components(&paths[0], &paths[2])?;
    if let Some(path) = verify {
        let data: Value = serde_json::from_slice(&fs::read(path)?)?;
        let saved: Router = serde_json::from_value(data["router"].clone())?;
        saved.validate()?;
        if data["region"] != *region
            || !saved.same_fit(&router)
            || data["event_ranks"] != json!(event_ranks)
            || data["variants"] != 0
            || data["training_fnv1a64"] != training_hash
            || data["weights_fnv1a64"] != json!(weights)
            || data["groups"] != json!(details)
            || data["labels"] != json!(labels)
            || data["invalid_pairs"] != 0
        {
            return Err("incompatible training decks, models or groups, rebuild the matrix".into());
        }
        return verify_results(&data, &groups);
    }
    let model = Master::load_league(&c, &paths[0], &paths[1], &paths[2])?;
    if model.hand_network().and_then(|h| h.region()) != Some(region.as_str())
        || model.unembedded_indices().next().is_some()
    {
        return Err("expected a complete regional controller".into());
    }
    let timeout = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    let arena = Arena {
        catalog: &c,
        model: &model,
        decks: &decks,
        groups,
        timeout,
        pairs,
        seed: SEED | (u64::from(region == "en") << 55) | (1 << 53),
    };
    let matchups = arena.run()?;
    let mut matrix = [[0.5_f32; K]; K];
    let mut invalid = 0;
    for m in &matchups {
        let [i, j] = m.groups;
        matrix[i][j] = m.score();
        matrix[j][i] = 1. - matrix[i][j];
        invalid += m.invalid_pairs;
    }
    let planned = u64::from(pairs) * matchups.len() as u64;
    let report = json!({
        "region":region,"router":router,"labels":labels,"matrix":matrix,
        "training_decks":decks.len(),"variants":0,"event_ranks":event_ranks,"fuzhou_train_ranks":ranks,
        "training_fnv1a64":training_hash,"weights_fnv1a64":weights,
        "groups":details,"group_rule":"Largest membership, first index on ties. Members index original Fuzhou training ranks then selected registrations in event_ranks.",
        "slot_rule":"Heuristic only. support[n-1] counts lists with at least n copies. Core copies appear in at least 80% of lists. Non-basic-energy singletons present in at most 20% are possible tech. Others are flexible.",
        "sims":0,"timeout_ms":timeout.as_millis(),"step_limit":data::LIMIT,
        "pairs_per_matchup":pairs,"invalid_pairs":invalid,"valid_games":2*(planned-invalid),
        "prior_games":PRIOR_GAMES,"matrix_rule":"Row scores against column with draws worth half and neutral prior games. Diagonal fixed at 0.5.",
        "sample_rule":"Uniform within each cluster. Each sample is [deck A,deck B,A result in seat 0,A result in seat 1]. Seed is seed_start plus sample index. T timeout and X step limit drop the full pair.",
        "matchups":matchups,
    });
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_is_copy_aware_and_rare_energy_is_not_a_tech_candidate() {
        assert_eq!(roles(&[10, 8, 5, 1], 10, false), [2, 2, 0]);
        assert_eq!(roles(&[2], 10, false), [0, 0, 1]);
        assert_eq!(roles(&[2], 10, true), [0, 1, 0]);
        assert_eq!(roles(&[2, 1], 10, false), [0, 2, 0]);
    }

    #[test]
    fn shrinkage_and_invalid_pairs_are_symmetric() {
        let mut row = Matchup {
            groups: [0, 1],
            seed_start: String::new(),
            wins: 0,
            draws: 0,
            losses: 0,
            guard_interventions: 0,
            invalid_pairs: 0,
            samples: vec![],
        };
        row.record([1, 2], ['T', 'W']);
        row.record([2, 3], ['L', 'X']);
        assert_eq!(row.invalid_pairs, 2);
        assert_eq!(row.score(), 0.5);
        row.record([0, 2], ['W', 'D']);
        assert_eq!((row.wins, row.draws, row.losses), (1, 1, 0));
        assert!(row.score() > 0.5 && row.score() < 0.75);
        let left = row.score();
        std::mem::swap(&mut row.wins, &mut row.losses);
        assert_eq!(left + row.score(), 1.);
    }

    #[test]
    fn stable_membership_ties() {
        assert_eq!(group(&[1. / K as f32; K]), 0);
        let mut weights = [0.; K];
        weights[1] = 0.5;
        weights[2] = 0.5;
        assert_eq!(group(&weights), 1);
    }
}
