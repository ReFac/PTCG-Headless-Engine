//! Paired Fuzhou evaluation. Do not use these scores to select checkpoints.
//! neural_eval [models/neural.json|initial] [new-report.json|-] [pairs=100] [sims=8]
use cardlab::{
    game::Reason, library::project_root, neural::Model, policy::Policy, Catalog, Deck, Game,
    Outcome,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;
use data::{HOLDOUT, LIMIT, TRAIN};

const INITIAL: u64 = 20261216;
// Previous Zero evaluations used 0xc000. Keep all four arms paired on fresh deals.
const PREFIX: u64 = 0xe700_0000_0000_0000;
const FAMILIES: [&str; 2] = ["沙奈朵", "喷火龙 大比鸟"];

#[derive(Deserialize)]
struct Entry {
    rank: usize,
    tournament_id: usize,
    archetype: String,
}
type Decks = BTreeMap<usize, (String, Deck)>;

fn split(root: &Path, c: &Catalog, model: &Model) -> Result<(Decks, String)> {
    let (train, signature) = data::training(root, c)?;
    if (model.games != 0 || !model.signature.is_empty()) && model.signature != signature {
        return Err("training decks or compiled catalog differ from checkpoint".into());
    }
    let mut decks = Decks::new();
    for line in fs::read_to_string(root.join("data/recent/decks.jsonl"))?.lines() {
        let row: Entry = serde_json::from_str(line)?;
        if row.tournament_id != 3859 || !FAMILIES.contains(&row.archetype.as_str()) {
            continue;
        }
        let deck = data::read(root, c, row.rank)?;
        if train.contains(&deck)
            || decks.contains_key(&row.rank)
            || decks.values().any(|(_, d)| d == &deck)
        {
            return Err(format!("repeated or leaked deck at rank {}", row.rank).into());
        }
        decks.insert(row.rank, (row.archetype, deck));
    }
    if !decks.keys().copied().eq(HOLDOUT)
        || FAMILIES.map(|f| decks.values().filter(|(family, _)| family == f).count()) != [6, 2]
    {
        return Err("unexpected Fuzhou holdout".into());
    }
    Ok((decks, signature))
}

struct Arena<'a> {
    catalog: &'a Catalog,
    model: &'a Model,
    budget: Duration,
}

impl Arena<'_> {
    fn game(
        &self,
        mut g: Game<'_>,
        seed: u64,
        seat: usize,
        opponent: Policy,
        sims: usize,
    ) -> std::result::Result<Outcome, usize> {
        // Streams follow policies, not seats, on both sides of each pair.
        let mut rng = [0x1276_d546_f190_22c8, 0x2562_85e7_e16f_413c]
            .map(|mask| ChaCha8Rng::seed_from_u64(seed ^ mask));
        let mut turn = 0;
        let mut spent = [Duration::ZERO; 2];
        while g.outcome().is_none() {
            let agent = g.actor() ^ seat;
            if g.turn() != turn {
                turn = g.turn();
                spent = [Duration::ZERO; 2];
            }
            let start = Instant::now();
            let i = if agent == 0 {
                if g.legal().len() == 1 {
                    0
                } else {
                    self.model.choose(&g, &mut rng[agent], sims)
                }
            } else {
                opponent.choose(self.catalog, &g.observe(), &mut rng[agent])
            };
            spent[agent] += start.elapsed();
            if spent[agent] >= self.budget {
                return Err(agent);
            }
            g.step(i).expect("policy must choose a legal action");
        }
        Ok(g.outcome().unwrap())
    }
}

#[derive(Default)]
struct Stats {
    wins: u64,
    draws: u64,
    losses: u64,
    invalid: u64,
    timeout: u64,
    truncated: u64,
    timeouts: [u64; 2],
}
impl Stats {
    // Return the sum of two signed rewards from the neural policy's perspective.
    fn record(&mut self, pair: [std::result::Result<Outcome, usize>; 2]) -> Option<i32> {
        let mut reward = [0; 2];
        let (mut timed_out, mut cut, mut fault) = (false, false, false);
        for (seat, finish) in pair.into_iter().enumerate() {
            match finish {
                Err(agent) => {
                    timed_out = true;
                    self.timeouts[agent] += 1;
                }
                Ok(o) => match o.reason {
                    Reason::Prizes
                    | Reason::DeckOut
                    | Reason::Simultaneous
                    | Reason::EmptyField
                    | Reason::VictorySymbol => reward[seat] = o.reward()[seat],
                    Reason::StepLimit => cut = true,
                    _ => fault = true,
                },
            }
        }
        if timed_out || cut || fault {
            self.invalid += 1;
            self.timeout += u64::from(timed_out);
            self.truncated += u64::from(cut);
            return None;
        }
        for r in reward {
            match r {
                1 => self.wins += 1,
                -1 => self.losses += 1,
                _ => self.draws += 1,
            }
        }
        Some(i32::from(reward[0] + reward[1]))
    }

    fn merge(&mut self, other: &Self) {
        self.wins += other.wins;
        self.losses += other.losses;
        self.draws += other.draws;
        self.invalid += other.invalid;
        self.timeout += other.timeout;
        self.truncated += other.truncated;
        for i in 0..2 {
            self.timeouts[i] += other.timeouts[i];
        }
    }
    fn games(&self) -> u64 {
        self.wins + self.draws + self.losses
    }
    fn report(&self) -> Value {
        let games = self.games();
        let n = (games / 2 + self.invalid) as f64;
        let points = self.wins as f64 + 0.5 * self.draws as f64;
        let rate = |x: f64| (games > 0).then(|| x / games as f64);
        // Hoeffding with independent deal seeds, allowing either outcome for every invalid pair.
        let radius = (40_f64.ln() / (2. * n)).sqrt();
        let low = points / (2. * n);
        json!({
            "valid_games":games, "valid_pairs":games/2, "invalid_pairs":self.invalid,
            "wins":self.wins,"draws":self.draws,"losses":self.losses,
            "win_rate":rate(self.wins as f64),"score_rate":rate(points),
            "score_ci95":[(low-radius).max(0.),(low+self.invalid as f64/n+radius).min(1.)],
            "timeout_pairs":self.timeout,"truncated_pairs":self.truncated,"timeouts_by_policy":self.timeouts
        })
    }
}

#[derive(Default)]
struct Difference {
    net: i64,
    valid: u64,
}
impl Difference {
    fn record(&mut self, search: Option<i32>, policy: Option<i32>) {
        if let (Some(a), Some(b)) = (search, policy) {
            self.net += i64::from(a - b);
            self.valid += 1;
        }
    }
    fn report(&self, attempted: u64) -> Value {
        let n = attempted as f64;
        let center = self.net as f64 / (4. * n);
        let r = (2. * 40_f64.ln() / n).sqrt() + (attempted - self.valid) as f64 / n;
        json!({
            "matched_pairs":self.valid,
            "score_delta":(self.valid>0).then(||self.net as f64/(4.*self.valid as f64)),
            "score_delta_ci95":[(center-r).max(-1.),(center+r).min(1.)]
        })
    }
}

fn evaluate(input: &Path, pairs: u32, sims: usize) -> Result<Value> {
    let root = project_root();
    let c = Catalog::standard("zh-CN", Default::default())?;
    let initial = input == Path::new("initial");
    let model = if initial {
        Model::fresh(INITIAL)
    } else {
        Model::load(input)?
    };
    // Fingerprint the exact in-memory checkpoint rather than a path that can
    // change while the evaluator runs.
    let checksum = serde_json::to_vec(&model)?
        .into_iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    let (decks, signature) = split(&root, &c, &model)?;
    let trained = cardlab::learned::Weights::load(root.join("models/battle.json"))?;
    let zero = cardlab::zero::Weights::load(root.join("models/zero-latest.json"))?;
    let opponents = [Policy::Greedy, Policy::Trained(trained), Policy::Zero(zero)];
    let budget = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    let arena = Arena {
        catalog: &c,
        model: &model,
        budget,
    };
    let mut jobs = vec![];
    for (&a, (family, left)) in &decks {
        for (&b, (other, right)) in decks.range(a..) {
            if a == b || family != other {
                let base = PREFIX | ((jobs.len() as u64) << 32);
                jobs.push(([a, b], base, Game::prepare(&c, [left, right], LIMIT)?));
            }
        }
    }
    // A task contains all arms and both seats of one deal. Assign tasks
    // dynamically so slow games do not hold up the other matchups.
    let attempts = jobs.len() as u64 * u64::from(pairs);
    let cursor = AtomicU64::new(0);
    let worker = || {
        let mut rows: Vec<[Stats; 4]> = (0..jobs.len()).map(|_| Default::default()).collect();
        let mut delta = Difference::default();
        loop {
            let task = cursor.fetch_add(1, Ordering::Relaxed);
            if task >= attempts {
                break;
            }
            let j = (task % jobs.len() as u64) as usize;
            let (_, base, deal) = &jobs[j];
            let seed = *base + task / jobs.len() as u64;
            let stats = &mut rows[j];
            for (index, &opponent) in opponents.iter().enumerate() {
                let run =
                    |count| [0, 1].map(|seat| arena.game(deal(seed), seed, seat, opponent, count));
                let result = stats[index].record(run(sims));
                if index == 1 {
                    delta.record(result, stats[3].record(run(0)));
                }
            }
        }
        (rows, delta)
    };
    let mut difference = Difference::default();
    let mut rows: Vec<[Stats; 4]> = (0..jobs.len()).map(|_| Default::default()).collect();
    let workers = thread::available_parallelism()?
        .get()
        .min(64)
        .min(attempts as usize);
    thread::scope(|scope| {
        let handles: Vec<_> = (0..workers).map(|_| scope.spawn(worker)).collect();
        for handle in handles {
            let (partial, delta) = handle.join().unwrap();
            difference.net += delta.net;
            difference.valid += delta.valid;
            for (sum, s) in rows.iter_mut().flatten().zip(partial.iter().flatten()) {
                sum.merge(s);
            }
        }
    });
    let names = ["greedy", "trained", "zero_latest", "trained_no_search"];
    let mut totals: [Stats; 4] = Default::default();
    let mut matchups = vec![];
    for ((ranks, base, _), stats) in jobs.iter().zip(&rows) {
        for (i, s) in stats.iter().enumerate() {
            totals[i].merge(s);
            matchups.push(
                json!({"ranks":ranks,"seed_start":base.to_string(),"opponent":names[i],
                "sims":if i==3{0}else{sims},"stats":s.report()}),
            );
        }
    }
    let summary: BTreeMap<_, _> = names
        .into_iter()
        .zip(totals.iter().map(Stats::report))
        .collect();
    let holdout: BTreeMap<_, _> = decks.iter().map(|(k, (name, _))| (*k, name)).collect();
    Ok(json!({
        "region":"zh-CN","tournament":3859,"train":TRAIN,"holdout":holdout,"signature":signature,
        "training_games":model.games,"initial_seed":model.seed,"initial":initial,
        "model_fnv1a64":format!("{checksum:016x}"),
        "trained_weights":trained,"zero_weights":zero,
        "pairs_per_matchup":pairs,"sims":sims,"step_limit":LIMIT,"timeout_ms":budget.as_millis(),
        "evaluation_games":attempts*2*names.len() as u64,"valid_games":totals.iter().map(Stats::games).sum::<u64>(),
        "timeouts_order":["neural","opponent"],
        "intervals":"Two-sided paired Hoeffding bounds with worst-case invalid outcomes",
        "mcts_minus_policy_vs_trained":difference.report(attempts),
        "summary":summary,"matchups":matchups
    }))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| project_root().join("models/neural.json"));
    let output = args.next().unwrap_or_else(|| "-".into());
    let pairs = args.next().map_or(Ok(100), |s| s.parse::<u32>())?;
    let sims = args.next().map_or(Ok(8), |s| s.parse::<usize>())?;
    if args.next().is_some() || pairs == 0 || sims == 0 {
        return Err("usage: neural_eval [model|initial] [new-report.json|-] [positive-pairs] [positive-sims]".into());
    }
    let report = evaluate(&input, pairs, sims)?;
    if output == "-" {
        println!("{report:#}");
    } else {
        let mut f = fs::File::create_new(output)?;
        writeln!(f, "{report:#}")?;
        println!("{}", report["summary"]);
        println!("{}", report["mcts_minus_policy_vs_trained"]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(seat: usize) -> std::result::Result<Outcome, usize> {
        Ok(Outcome {
            winner: Some(seat),
            reason: Reason::Prizes,
        })
    }

    #[test]
    fn reserve_two_families_and_reject_unrelated_checkpoint() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let root = project_root();
        let mut model = Model::fresh(INITIAL);
        let (decks, _) = split(&root, &c, &model).unwrap();
        assert_eq!(decks.keys().copied().collect::<Vec<_>>(), HOLDOUT);
        model.signature = "different-catalog".to_owned();
        assert!(split(&root, &c, &model).is_err());
    }

    #[test]
    fn swapping_follows_neural_seat_and_search_gain_is_paired() {
        let mut stats = Stats::default();
        let mut delta = Difference::default();
        let both = stats.record([win(0), win(1)]);
        let split = stats.record([win(0), win(0)]);
        delta.record(both, split);
        delta.record(None, both);
        assert_eq!(stats.wins, 3);
        assert_eq!(stats.losses, 1);
        assert_eq!(delta.report(2)["matched_pairs"], 1);
        assert_eq!(delta.report(2)["score_delta"], 0.5);
    }

    #[test]
    fn timeouts_and_limits_drop_both_seats() {
        let mut stats = Stats::default();
        assert_eq!(stats.record([win(0), Err(0)]), None);
        let limit = Ok(Outcome {
            winner: None,
            reason: Reason::StepLimit,
        });
        assert_eq!(stats.record([limit, win(1)]), None);
        assert_eq!(stats.games(), 0);
        assert_eq!(stats.report()["invalid_pairs"], 2);
        assert!(stats.report()["win_rate"].is_null());
        assert_eq!(stats.report()["score_ci95"], json!([0., 1.]));
    }
}
