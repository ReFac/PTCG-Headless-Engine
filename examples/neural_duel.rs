//! A frozen trained opponent. Dev is for tuning, use the two other seed
//! ranges only for final reports. Redirect stdout to save all paired results.
use cardlab::{
    game::Reason, library::project_root, neural::Model, policy::Policy, Catalog, Deck, Game,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    error::Error,
    io::{self, Write},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;

const USAGE: &str =
    "neural_duel <model.json> <dev|all|holdout> <even-pairs> <sims, 0..256 | prior>";
fn prefix(mode: &str) -> Result<u64> {
    match mode {
        "dev" => Ok(0xd100_0000_0000_0000),
        "all" => Ok(0xd200_0000_0000_0000),
        "holdout" => Ok(0xd300_0000_0000_0000),
        _ => Err(USAGE.into()),
    }
}
fn decks(c: &Catalog, mode: &str, model: &Model) -> Result<Vec<(usize, Deck)>> {
    let root = project_root();
    let (train, signature) = data::training(&root, c)?;
    if model.signature != signature {
        return Err("checkpoint training split or card data changed".into());
    }
    let mut ranks: Vec<_> = data::TRAIN.into_iter().zip(train).collect();
    if mode != "dev" {
        for r in data::HOLDOUT {
            let deck = data::read(&root, c, r)?;
            if ranks.iter().any(|(_, d)| d == &deck) {
                return Err("duplicate or leaked deck".into());
            }
            ranks.push((r, deck));
        }
        if mode == "all" {
            let original = data::read(&root, c, 13)?;
            for alias in [16, 24, 28] {
                if data::read(&root, c, alias)? != original {
                    return Err("Fuzhou duplicates changed".into());
                }
            }
        } else {
            ranks.retain(|(r, _)| data::HOLDOUT.contains(r));
        }
        ranks.sort_by_key(|(r, _)| *r);
    }
    Ok(ranks)
}

// Even seeds choose a uniform mirror, odd seeds a uniform ordered pair without replacement.
fn draw(seed: u64, n: usize) -> [usize; 2] {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x7bb8_a01a_eef8_3e9b);
    let a = rng.gen_range(0..n);
    let b = if seed & 1 == 0 {
        a
    } else {
        (a + rng.gen_range(1..n)) % n
    };
    [a, b]
}
#[derive(Serialize, Copy, Clone, PartialEq, Eq)]
enum Finish {
    W,
    D,
    L,
    NeuralTimeout,
    TrainedTimeout,
    StepLimit,
    Invalid(Reason),
}
#[derive(Serialize, Copy, Clone)]
struct Pair([usize; 2], [Finish; 2]);
impl Pair {
    fn valid(&self) -> bool {
        self.1
            .iter()
            .all(|f| matches!(f, Finish::W | Finish::D | Finish::L))
    }
}
struct Arena<'a> {
    c: &'a Catalog,
    model: &'a Model,
    opponent: Policy,
    sims: usize,
    prior: bool,
    budget: Duration,
}
impl Arena<'_> {
    fn play(&self, mut g: Game<'_>, seed: u64, seat: usize) -> Finish {
        // Match the streams used by neural_match --paired for single-deal replays.
        let mut rng = [0x1276_d546_f190_22c8, 0x2562_85e7_e16f_413c]
            .map(|mask| ChaCha8Rng::seed_from_u64(seed ^ mask));
        let mut turn = 0;
        let mut spent = [Duration::ZERO; 2];
        while g.outcome().is_none() {
            if turn != g.turn() {
                turn = g.turn();
                spent = [Duration::ZERO; 2];
            }
            let agent = g.actor() ^ seat;
            let start = Instant::now();
            let index = if agent == 0 && self.prior {
                self.model.prior_choice(&g)
            } else if agent == 0 {
                self.model.choose(&g, &mut rng[0], self.sims)
            } else {
                self.opponent.choose(self.c, &g.observe(), &mut rng[1])
            };
            spent[agent] += start.elapsed();
            if spent[agent] >= self.budget {
                return if agent == 0 {
                    Finish::NeuralTimeout
                } else {
                    Finish::TrainedTimeout
                };
            }
            g.step(index).expect("policy must select a legal action");
        }
        let out = g.outcome().unwrap();
        match out.reason {
            Reason::Prizes
            | Reason::EmptyField
            | Reason::VictorySymbol
            | Reason::DeckOut
            | Reason::Simultaneous => match out.reward()[seat] {
                1 => Finish::W,
                -1 => Finish::L,
                _ => Finish::D,
            },
            Reason::StepLimit => Finish::StepLimit,
            r => Finish::Invalid(r),
        }
    }
}

fn sample(
    arena: &Arena<'_>,
    decks: &[(usize, Deck)],
    base: u64,
    pairs: usize,
) -> Result<Vec<Pair>> {
    let n = decks.len();
    let mut deals = Vec::with_capacity(n * n);
    for (_, a) in decks {
        for (_, b) in decks {
            deals.push(Game::prepare(arena.c, [a, b], data::LIMIT)?);
        }
    }
    let cursor = AtomicUsize::new(0);
    let worker = || {
        let mut results = Vec::new();
        loop {
            let i = cursor.fetch_add(1, Ordering::Relaxed);
            if i >= pairs {
                break;
            }
            let seed = base + i as u64;
            let [a, b] = draw(seed, n);
            let deal = &deals[a * n + b];
            let outcomes = [0, 1].map(|seat| arena.play(deal(seed), seed, seat));
            results.push((i, Pair([decks[a].0, decks[b].0], outcomes)));
        }
        results
    };
    let threads = thread::available_parallelism()?.get().min(64).min(pairs);
    let mut out = vec![None; pairs];
    thread::scope(|s| {
        let handles: Vec<_> = (0..threads).map(|_| s.spawn(worker)).collect();
        for h in handles {
            for (i, pair) in h.join().unwrap() {
                out[i] = Some(pair);
            }
        }
    });
    Ok(out.into_iter().map(Option::unwrap).collect())
}

#[derive(Default)]
struct Moments {
    sum: f64,
    squares: f64,
    n: u64,
}
impl Moments {
    fn add(&mut self, x: f64) {
        self.sum += x;
        self.squares += x * x;
        self.n += 1;
    }
    fn mean(&self) -> f64 {
        self.sum / self.n as f64
    }
    fn variance(&self) -> f64 {
        if self.n < 2 {
            return 0.;
        }
        ((self.squares - self.sum * self.mean()) / (self.n - 1) as f64).max(0.)
    }
    // Empirical Bernstein inequality for independent observations in [0,1]
    // (Maurer and Pontil, 2009, theorem 4). One side has failure rate alpha.
    // https://arxiv.org/pdf/0907.3740#page=2
    fn radius(&self, alpha: f64) -> f64 {
        if self.n < 2 {
            return 1.;
        }
        let l = (2. / alpha).ln();
        (2. * self.variance() * l / self.n as f64).sqrt() + 7. * l / (3. * (self.n - 1) as f64)
    }
}
#[derive(Default)]
struct Interval {
    low: Moments,
    high: Moments,
}
impl Interval {
    fn add(&mut self, x: f64, missing: f64) {
        self.low.add(x);
        self.high.add(x + missing);
    }
    fn report(&self) -> Value {
        json!({
            "block_variance_if_invalid_lost":(self.low.n>=2).then(||self.low.variance()),
            "mean_if_invalid_lost":self.low.mean(),
            "lower_95":(self.low.mean()-self.low.radius(0.05)).max(0.),
            "ci95":[(self.low.mean()-self.low.radius(0.025)).max(0.),(self.high.mean()+self.high.radius(0.025)).min(1.)]
        })
    }
}
fn summary(rows: &[Pair]) -> Value {
    let mut wins = 0;
    let mut draws = 0;
    let mut invalid = 0;
    let mut by_seat = [0; 2];
    let mut timeouts = [0; 2];
    let mut truncated = 0;
    for pair in rows {
        if !pair.valid() {
            invalid += 1;
            truncated += usize::from(pair.1.contains(&Finish::StepLimit));
            for f in pair.1 {
                timeouts[0] += usize::from(f == Finish::NeuralTimeout);
                timeouts[1] += usize::from(f == Finish::TrainedTimeout);
            }
            continue;
        }
        for (i, f) in pair.1.into_iter().enumerate() {
            wins += usize::from(f == Finish::W);
            by_seat[i] += usize::from(f == Finish::W);
            draws += usize::from(f == Finish::D);
        }
    }
    let valid = 2 * (rows.len() - invalid);
    let seen: BTreeSet<_> = rows
        .iter()
        .filter(|pair| pair.valid())
        .flat_map(|pair| pair.0)
        .collect();
    json!({"valid_games":valid,"ranks_played":seen,"invalid_pairs":invalid,"timeout_games_by_policy":timeouts,
        "truncated_pairs":truncated,"wins":wins,"draws":draws,"losses":valid-wins-draws,"wins_by_seat":by_seat,
        "win_rate":(valid>0).then(||wins as f64/valid as f64),
        "score_rate":(valid>0).then(||(wins as f64+draws as f64*0.5)/valid as f64)})
}
fn confidence(rows: &[Pair]) -> Value {
    let (mut win, mut score) = (Interval::default(), Interval::default());
    // One independent observation consists of a mirror and a non-mirror deal.
    // This keeps the 50:50 distribution fixed without assuming i.i.d. seats.
    for block in rows.as_chunks::<2>().0 {
        let (mut w, mut d, mut missing) = (0., 0., 0.);
        for pair in block {
            if !pair.valid() {
                missing += 0.5;
                continue;
            }
            for f in pair.1 {
                if f == Finish::W {
                    w += 0.25;
                }
                if f == Finish::D {
                    d += 0.25;
                }
            }
        }
        win.add(w, missing);
        score.add(w + d * 0.5, missing);
    }
    json!({"blocks":rows.len()/2,"win_rate":win.report(),"score_rate":score.report(),
        "method":"Empirical Bernstein, one mirror and one distinct-deck pair per independent block. One-sided lower limit and two-sided interval per metric. Invalid pairs assigned worst-case outcomes."})
}
fn fingerprint(x: &impl Serialize) -> Result<String> {
    let hash = serde_json::to_vec(x)?
        .into_iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    Ok(format!("{hash:016x}"))
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [path, mode, count, search] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let base = prefix(mode)?;
    let pairs = count.parse::<u32>()? as usize;
    let prior = search == "prior";
    let sims = if prior { 0 } else { search.parse::<usize>()? };
    if pairs == 0 || !pairs.is_multiple_of(2) || sims > 256 {
        return Err(USAGE.into());
    }
    let c = Catalog::standard("zh-CN", Default::default())?;
    let model = Model::load(path)?;
    let decks = decks(&c, mode, &model)?;
    let trained = cardlab::learned::Weights::load(project_root().join("models/battle.json"))?;
    let budget = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    let arena = Arena {
        c: &c,
        model: &model,
        opponent: Policy::Trained(trained),
        sims,
        prior,
        budget,
    };
    let rows = sample(&arena, &decks, base, pairs)?;
    let (mirror, cross): (Vec<_>, Vec<_>) = rows
        .iter()
        .copied()
        .partition(|pair| pair.0[0] == pair.0[1]);
    let report = json!({
        "region":"zh-CN","tournament":3859,"mode":mode,"open_decklists":true,"opponent":"trained",
        "ranks":decks.iter().map(|(i,_)|i).collect::<Vec<_>>(),"training_games":model.games,"sims":sims,"prior_only":prior,
        "signature":model.signature,"decks_fnv1a64":fingerprint(&decks)?,
        "model_fnv1a64":fingerprint(&model)?,"trained_weights":trained,
        "timeout_ms":budget.as_millis(),"timeout_order":["neural","trained"],"step_limit":data::LIMIT,
        "pairs":pairs,"games":2*pairs,"summary":summary(&rows),"confidence":confidence(&rows),
        "mirror":summary(&mirror),"distinct":summary(&cross),
        "seed_start":base.to_string(),
        "record_format":"[[rank0,rank1],[neural on seat 0,neural on seat 1]]. W/D/L from neural perspective. Deal seed = seed_start + zero-based record index. Any other outcome excludes both games.",
        "records":rows,
    });
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, &report)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_cover_each_distinct_deck_once() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let mut model = Model::fresh(20261216);
        model.signature = data::training(&project_root(), &c).unwrap().1;
        let ranks = |mode| {
            decks(&c, mode, &model)
                .unwrap()
                .into_iter()
                .map(|(r, _)| r)
                .collect::<Vec<_>>()
        };
        assert_eq!(ranks("dev"), data::TRAIN);
        assert_eq!(ranks("holdout"), data::HOLDOUT);
        let all = ranks("all");
        assert_eq!(all.len(), 29);
        assert!(!all.iter().any(|r| [16, 24, 28].contains(r)));
    }

    #[test]
    fn schedules_are_separate_and_alternate_mirrors() {
        for (mode, n) in [("dev", 21), ("all", 29), ("holdout", 8)] {
            let base = prefix(mode).unwrap();
            for i in 0..1000 {
                let [a, b] = draw(base + i, n);
                assert_eq!(a == b, i % 2 == 0);
                assert!(a < n && b < n);
            }
        }
        assert_ne!(prefix("dev").unwrap() >> 32, prefix("all").unwrap() >> 32);
        assert_ne!(
            prefix("all").unwrap() >> 32,
            prefix("holdout").unwrap() >> 32
        );
    }
    #[test]
    fn raw_wins_and_scores_count_swaps_and_drop_timeouts() {
        use Finish::*;
        let rows = [
            Pair([1, 1], [W, D]),
            Pair([1, 8], [W, L]),
            Pair([1, 1], [W, NeuralTimeout]),
            Pair([1, 8], [W, W]),
        ];
        let s = summary(&rows);
        assert_eq!(s["wins"], 4);
        assert_eq!(s["wins_by_seat"], json!([3, 1]));
        assert_eq!(s["valid_games"], 6);
        assert_eq!(s["invalid_pairs"], 1);
        assert_eq!(s["score_rate"], 0.75);
        let ci = confidence(&rows);
        assert_eq!(ci["win_rate"]["mean_if_invalid_lost"], 0.5);
        assert_eq!(ci["score_rate"]["mean_if_invalid_lost"], 0.5625);
        assert_eq!(ci["win_rate"]["lower_95"], 0.);
    }
    #[test]
    fn variance_matters_even_at_equal_win_rate() {
        use Finish::*;
        let low = vec![Pair([1, 1], [W, L]); 4000];
        let high: Vec<_> = (0..4000)
            .map(|i| Pair([1, 1], if i % 4 < 2 { [W, W] } else { [L, L] }))
            .collect();
        let bound = |rows: &[Pair]| confidence(rows)["win_rate"]["lower_95"].as_f64().unwrap();
        assert!(bound(&low) > bound(&high));
    }
}
