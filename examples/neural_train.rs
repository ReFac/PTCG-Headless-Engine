//! neural_train [run-dir] [total-updates] [workers] [simulations per eligible decision]
//! One update uses 64 fresh seed pairs. Use a new directory for a new experiment.
#[path = "zero/data.rs"]
mod data;

use cardlab::{
    game::Reason,
    library::project_root,
    neural::{Batch, Model, Optimizer, Trajectory},
    policy::Policy,
    Catalog, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SEED: u64 = 20261216;
const PAIRS: usize = 64;
const SAVE: usize = 25;
const ARCHIVE: usize = 50;
const HISTORY: usize = 8;

#[derive(Serialize, Deserialize)]
struct State {
    model: Model,
    optimizer: Optimizer,
    history: Vec<Model>,
    sims: usize,
    updates: usize,
    steps: u64,
    decisions: u64,
    searches: u64,
    rollouts: u64,
    multi: u64,
    deepest: usize,
    wdl: [[u64; 3]; 3],
    invalid: [u64; 3],
}
impl State {
    fn new(m: Model, sims: usize) -> Self {
        Self {
            optimizer: Optimizer::new(&m),
            model: m,
            history: vec![],
            sims,
            updates: 0,
            steps: 0,
            decisions: 0,
            searches: 0,
            rollouts: 0,
            multi: 0,
            deepest: 0,
            wdl: [[0; 3]; 3],
            invalid: [0; 3],
        }
    }
    fn check(&self, signature: &str, sims: usize) -> Result<()> {
        self.model.validate()?;
        if self.model.signature != signature
            || self.model.seed != SEED
            || self.sims != sims
            || self.updates > 1_000_000
            || self.model.games != self.updates as u64 * (PAIRS * 2) as u64
            || self.model.games != self.wdl.iter().flatten().sum::<u64>()
            || !self.optimizer.valid(&self.model, self.updates as u64)
            || self.history.len() != (self.updates / ARCHIVE).min(HISTORY)
            || self.multi > self.rollouts
            || self.searches > self.decisions
            || self.rollouts > self.searches * sims as u64
        {
            return Err("checkpoint, budget or training inputs do not match".into());
        }
        for (i, model) in self.history.iter().rev().enumerate() {
            model.validate()?;
            if model.signature != signature
                || model.games != ((self.updates / ARCHIVE - i) * ARCHIVE * 2 * PAIRS) as u64
            {
                return Err("invalid opponent archive".into());
            }
        }
        Ok(())
    }
}
fn save(path: &Path, data: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec(data)?)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)?;
    Ok(())
}
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
struct Arena<'a, F> {
    c: &'a Catalog,
    deals: Vec<F>,
    timeout: Duration,
}
struct Finish {
    reward: i8,
    steps: u32,
    trace: Trajectory,
}
struct Row {
    batch: Batch,
    wdl: [u64; 3],
    opponent: usize,
    steps: u64,
    invalid: [u64; 3],
}
impl<'a, F: Fn(u64) -> Game<'a> + Sync> Arena<'a, F> {
    fn play(
        &self,
        mut game: Game<'a>,
        s: &State,
        opponent: Option<&Model>,
        seed: u64,
        seat: usize,
    ) -> std::result::Result<Finish, Reason> {
        let mut learner = ChaCha8Rng::seed_from_u64(seed ^ 0xae4378cc91e198d0);
        let mut rival = ChaCha8Rng::seed_from_u64(seed ^ 0x359723bea4191c33);
        let mut trace = Trajectory::default();
        let mut turn = 0;
        let mut spent = [Duration::ZERO; 2];
        while game.outcome().is_none() {
            let who = game.actor();
            if game.turn() != turn {
                turn = game.turn();
                spent = [Duration::ZERO; 2];
            }
            let start = Instant::now();
            if who == seat {
                s.model
                    .train_step(&mut game, &mut learner, s.sims, &mut trace);
            } else {
                let i = match opponent {
                    None => Policy::Greedy.choose(self.c, &game.observe(), &mut rival),
                    Some(m) => m.choose(&game, &mut rival, 0),
                };
                game.step(i).expect("legal bot action");
            }
            spent[who] += start.elapsed();
            if spent[who] >= self.timeout {
                // This private game and its paired sample are discarded.
                // Never apply a timeout to the next actor after a transition.
                return Err(Reason::Time);
            }
        }
        let out = game.outcome().unwrap();
        match out.reason {
            Reason::Prizes
            | Reason::DeckOut
            | Reason::EmptyField
            | Reason::VictorySymbol
            | Reason::Simultaneous => Ok(Finish {
                reward: out.reward()[seat],
                steps: game.steps(),
                trace,
            }),
            other => Err(other),
        }
    }
    fn pair(&self, s: &State, index: usize) -> Result<Row> {
        let base = 0x3600_0000_0000_0000u64 + ((s.updates as u64) << 24) + ((index as u64) << 12);
        let mut invalid = [0; 3];
        // Same deals and independent per-agent RNG streams for both seats.
        for attempt in 0..16 {
            let seed = base + attempt;
            let h = mix(seed);
            let n = data::TRAIN.len();
            let i = h as usize % n;
            let j = if h >> 62 == 0 {
                i
            } else {
                (h >> 24) as usize % n
            };
            let deal = &self.deals[i * n + j];
            let k = mix(seed ^ 0x36e7dd206ff1202a);
            let (opponent, frozen) = match k % 4 {
                0 => (0, None),
                1 if !s.history.is_empty() => {
                    (2, Some(&s.history[(k >> 5) as usize % s.history.len()]))
                }
                _ => (1, Some(&s.model)),
            };
            let play = |seat| self.play(deal(seed), s, frozen, seed, seat);
            match play(0).and_then(|a| play(1).map(|b| [a, b])) {
                Ok(games) => {
                    let mut batch = Batch::new(&s.model);
                    let mut steps = 0;
                    let mut wdl = [0; 3];
                    for g in games {
                        wdl[(1 - g.reward) as usize] += 1;
                        steps += u64::from(g.steps);
                        batch.finish(&s.model, g.trace, g.reward);
                    }
                    return Ok(Row {
                        batch,
                        wdl,
                        opponent,
                        steps,
                        invalid,
                    });
                }
                Err(reason) => {
                    eprintln!("discarded pair seed={seed} reason={reason:?}");
                    invalid[match reason {
                        Reason::Time => 0,
                        Reason::StepLimit => 1,
                        _ => 2,
                    }] += 1;
                }
            }
        }
        Err("too many invalid matches".into())
    }
    fn update(&self, s: &mut State, threads: usize) -> Result<f64> {
        let cursor = AtomicUsize::new(0);
        let mut rows: Vec<_> = (0..PAIRS).map(|_| None).collect();
        thread::scope(|scope| {
            let mut workers = vec![];
            for _ in 0..threads.min(PAIRS) {
                workers.push(scope.spawn(|| {
                    let mut result = vec![];
                    loop {
                        let i = cursor.fetch_add(1, Ordering::Relaxed);
                        if i >= PAIRS {
                            break;
                        }
                        result.push((i, self.pair(s, i).map_err(|e| e.to_string())));
                    }
                    result
                }));
            }
            for w in workers {
                for (i, r) in w.join().expect("worker panicked") {
                    rows[i] = Some(r);
                }
            }
        });
        // Ordered floating point reduction is independent of thread scheduling.
        let mut batch = Batch::new(&s.model);
        for row in rows {
            let row = row.expect("missing pair")?;
            for i in 0..3 {
                s.wdl[row.opponent][i] += row.wdl[i];
                s.invalid[i] += row.invalid[i];
            }
            s.steps += row.steps;
            batch.merge(row.batch);
        }
        s.optimizer.update(&mut s.model, &batch, (PAIRS * 2) as u64);
        s.updates += 1;
        s.decisions += batch.examples;
        s.searches += batch.searches;
        s.rollouts += batch.sims;
        s.multi += batch.multi;
        s.deepest = s.deepest.max(batch.deepest);
        if s.updates.is_multiple_of(ARCHIVE) {
            if s.history.len() == HISTORY {
                s.history.remove(0);
            }
            s.history.push(s.model.clone());
        }
        Ok(batch.value_error / batch.examples as f64)
    }
}
fn main() -> Result<()> {
    let root = project_root();
    let mut args = std::env::args().skip(1);
    let dir = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/neural"));
    let target = args.next().map_or(Ok(1000), |s| s.parse::<usize>())?;
    let workers = args
        .next()
        .map_or(Ok(thread::available_parallelism()?.get()), |s| {
            s.parse::<usize>()
        })?;
    let sims = args.next().map_or(Ok(8), |s| s.parse::<usize>())?;
    let timeout = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10_000), |s| s.parse())?,
    );
    if !(1..=1_000_000).contains(&target)
        || workers == 0
        || !(1..=512).contains(&sims)
        || args.next().is_some()
        || timeout.is_zero()
    {
        return Err(
            "expected neural_train [run-dir] [updates] [workers] [sims=8] with positive timeout"
                .into(),
        );
    }
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("writer.lock"))?;
    lock.try_lock()?;
    let c = Catalog::standard("zh-CN", Default::default())?;
    let (decks, signature) = data::training(&root, &c)?;
    let mut deals = vec![];
    for a in &decks {
        for b in &decks {
            deals.push(Game::prepare(&c, [a, b], data::LIMIT)?);
        }
    }
    let arena = Arena {
        c: &c,
        deals,
        timeout,
    };
    let path = dir.join("state.json");
    let mut s: State = if path.exists() {
        serde_json::from_slice(&fs::read(&path)?)?
    } else {
        State::new(
            Model::for_training(SEED, &c, &decks, signature.clone()),
            sims,
        )
    };
    s.check(&signature, sims)?;
    if target < s.updates {
        return Err("target precedes checkpoint".into());
    }
    let start = Instant::now();
    let initial = s.model.games;
    eprintln!("start={initial} seed={SEED} signature={signature} params={} cards={} sims={sims} workers={workers}",s.model.parameter_count(),s.model.card_count());
    while s.updates < target {
        let mse = arena.update(&mut s, workers)?;
        if s.updates.is_multiple_of(SAVE) || s.updates == target {
            s.check(&signature, sims)?;
            save(&path, &s)?;
            save(&dir.join("model.json"), &s.model)?;
            let sec = start.elapsed().as_secs_f64();
            eprintln!("update={} games={} steps={} decisions={} searches={} sims={} multi={} depth={} mse={mse:.4} wdl={:?} invalid={:?} elapsed={sec:.2} gps={:.1}",s.updates,s.model.games,s.steps,s.decisions,s.searches,s.rollouts,s.multi,s.deepest,s.wdl,s.invalid,(s.model.games-initial) as f64/sec);
        }
    }
    save(&dir.join("model.json"), &s.model)?;
    Ok(())
}
