//! Paired, fixed-budget comparison. Use dev (21 training decks) for tuning.
//! Freeze the candidate before all (29 distinct decks) and holdout (8 unseen decks).
//! Each split and seed block has its own seed range. Stdout is a replayable JSON record.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{Master, Model},
    policy::Policy,
    Catalog, Deck, Game,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    error::Error,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;

const USAGE: &str =
    "master_duel <model.bin> <dev|all|holdout> <even-pairs> <sims, 0 for distilled> <neural|trained|zero|zero-latest|greedy|random|distilled> [seed-block]";
const FROZEN_SIMS: usize = 128;
fn seed_start(mode: &str, block: u64) -> Result<u64> {
    if block >= (1 << 24) {
        return Err("seed block must fit in 24 bits".into());
    }
    let prefix: u64 = match mode {
        "dev" => 0xa1,
        "all" => 0xa2,
        "holdout" => 0xa3,
        _ => return Err(USAGE.into()),
    };
    Ok((prefix << 56) | (block << 32))
}
type Decks = Vec<(usize, Deck)>;
fn decks(c: &Catalog, mode: &str) -> Result<(Decks, String)> {
    let root = project_root();
    let (train, signature) = data::training(&root, c)?;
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
    Ok((ranks, signature))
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
    MasterTimeout,
    OpponentTimeout,
    Illegal(usize),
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
enum Opponent {
    Frozen(Box<Model>),
    Baseline(Box<Policy>),
    Distilled,
}
fn opponent(name: &str, signature: &str, candidate: &str) -> Result<(Opponent, Option<String>)> {
    let root = project_root().join("models");
    let path = root.join(match name {
        "trained" => "battle.json",
        "neural" => "neural.json",
        "zero" => "zero.json",
        "zero-latest" => "zero-latest.json",
        "greedy" | "random" => return Ok((Opponent::Baseline(Box::new(name.parse()?)), None)),
        "distilled" => return Ok((Opponent::Distilled, Some(candidate.to_owned()))),
        _ => return Err(USAGE.into()),
    });
    let opp = match name {
        "neural" => {
            let frozen = Model::load(&path)?;
            if frozen.signature != signature {
                return Err("frozen checkpoint training split or card data changed".into());
            }
            Opponent::Frozen(Box::new(frozen))
        }
        "trained" => Opponent::Baseline(Box::new(Policy::Trained(
            cardlab::learned::Weights::load(&path)?,
        ))),
        _ => Opponent::Baseline(Box::new(Policy::Zero(cardlab::zero::Weights::load(&path)?))),
    };
    Ok((opp, Some(fingerprint(&std::fs::read(path)?))))
}

struct Arena<'a> {
    c: &'a Catalog,
    model: &'a Master,
    opponent: Opponent,
    sims: usize,
    budget: Duration,
}
impl Arena<'_> {
    fn play(&self, mut g: Game<'_>, seed: u64, seat: usize) -> Finish {
        // Separate RNG streams follow each policy across seat swaps.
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
            let index = if agent == 0 && self.sims == 0 {
                self.model.policy(&g)
            } else if agent == 0 {
                self.model.choose(&g, &mut rng[0], self.sims)
            } else {
                match &self.opponent {
                    Opponent::Frozen(v1) => v1.choose(&g, &mut rng[1], FROZEN_SIMS),
                    Opponent::Baseline(p) => p.choose(self.c, &g.observe(), &mut rng[1]),
                    Opponent::Distilled => self.model.policy(&g),
                }
            };
            spent[agent] += start.elapsed();
            if spent[agent] >= self.budget {
                return if agent == 0 {
                    Finish::MasterTimeout
                } else {
                    Finish::OpponentTimeout
                };
            }
            if g.step(index).is_err() {
                return Finish::Illegal(agent);
            }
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
    let threads = thread::available_parallelism()?.get().min(28).min(pairs);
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
            "lower_family_95":(self.low.mean()-self.low.radius(0.05/12.)).max(0.),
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
                timeouts[0] += usize::from(f == Finish::MasterTimeout);
                timeouts[1] += usize::from(f == Finish::OpponentTimeout);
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
        "method":"Empirical Bernstein, one mirror and one distinct-deck pair per independent block. One-sided lower limit and two-sided interval per metric. Invalid pairs assigned worst-case outcomes. lower_family_95 uses Bonferroni for six historical opponents x two final splits per metric for one frozen model at a fixed sample size."})
}
fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [path, mode, count, search, name, tail @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let block = match tail {
        [] => 0,
        [value] => value.parse::<u64>()?,
        _ => return Err(USAGE.into()),
    };
    let base = seed_start(mode, block)?;
    let pairs = count.parse::<u32>()? as usize;
    let sims = search.parse::<usize>()?;
    if pairs == 0 || !pairs.is_multiple_of(2) {
        return Err(USAGE.into());
    }
    let c = Catalog::standard("zh-CN", Default::default())?;
    let model = Master::load(Path::new(path), &c)?;
    let model_hash = fingerprint(&std::fs::read(path)?);
    let (decks, signature) = decks(&c, mode)?;
    let (opponent, opp_hash) = opponent(name, &signature, &model_hash)?;
    let budget = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    let arena = Arena {
        c: &c,
        model: &model,
        opponent,
        sims,
        budget,
    };
    let start = Instant::now();
    let rows = sample(&arena, &decks, base, pairs)?;
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "{} games in {:.3}s ({:.2} games/s)",
        pairs * 2,
        elapsed,
        (pairs * 2) as f64 / elapsed
    );
    let (mirror, cross): (Vec<_>, Vec<_>) = rows
        .iter()
        .copied()
        .partition(|pair| pair.0[0] == pair.0[1]);
    let report = json!({
        "region":"zh-CN","tournament":3859,"mode":mode,"open_decklists":true,"opponent":name,
        "seed_block":block,"opponent_sims":if name=="neural"{FROZEN_SIMS}else{0},
        "ranks":decks.iter().map(|(i,_)|i).collect::<Vec<_>>(),"sims":sims,"distilled_only":sims==0,
        "signature":signature,"decks_fnv1a64":fingerprint(&serde_json::to_vec(&decks)?),
        "model_fnv1a64":model_hash,"opponent_fnv1a64":opp_hash,
        "timeout_ms":budget.as_millis(),"timeout_order":["master",name],"step_limit":data::LIMIT,
        "pairs":pairs,"games":2*pairs,"summary":summary(&rows),"confidence":confidence(&rows),
        "mirror":summary(&mirror),"distinct":summary(&cross),
        "seed_start":base.to_string(),
        "record_format":"[[rank0,rank1],[master on seat 0,master on seat 1]]. W/D/L from master perspective. Deal seed = seed_start + zero-based record index. Any other outcome excludes both games.",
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
    fn frozen_opponents_use_the_published_checkpoints() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let (_, signature) = decks(&c, "dev").unwrap();
        let mut hashes = BTreeSet::new();
        for name in ["neural", "trained", "zero", "zero-latest"] {
            let (_, hash) = opponent(name, &signature, "candidate").unwrap();
            assert!(hashes.insert(hash.unwrap()));
        }
        for name in ["greedy", "random"] {
            assert_eq!(opponent(name, &signature, "").unwrap().1, None);
        }
        assert_eq!(
            opponent("distilled", &signature, "candidate")
                .unwrap()
                .1
                .as_deref(),
            Some("candidate")
        );
        assert!(opponent("neural", "wrong signature", "").is_err());
        assert!(opponent("unknown", &signature, "").is_err());
    }

    #[test]
    fn splits_cover_each_distinct_deck_once() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let ranks = |mode| {
            decks(&c, mode)
                .unwrap()
                .0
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
            let base = seed_start(mode, 0).unwrap();
            for i in 0..1000 {
                let [a, b] = draw(base + i, n);
                assert_eq!(a == b, i % 2 == 0);
                assert!(a < n && b < n);
            }
        }
        let mut ids = BTreeSet::new();
        for mode in ["dev", "all", "holdout"] {
            for block in [0, 1, (1 << 24) - 1] {
                assert!(ids.insert(seed_start(mode, block).unwrap() >> 32));
            }
            assert!(seed_start(mode, 1 << 24).is_err());
        }
    }
    #[test]
    fn raw_wins_and_scores_count_swaps_and_drop_timeouts() {
        use Finish::*;
        let rows = [
            Pair([1, 1], [W, D]),
            Pair([1, 8], [W, L]),
            Pair([1, 1], [W, MasterTimeout]),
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
        let family = confidence(&high)["win_rate"]["lower_family_95"]
            .as_f64()
            .unwrap();
        assert!(family > 0. && family < bound(&high));
    }
}
