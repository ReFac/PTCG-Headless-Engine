//! From-scratch, paired policy gradient on complete games, with frozen opponents.
//! zero [run-directory] [target-updates] [threads]. Resume from run-directory/state.json.
#[path = "zero/gate.rs"]
mod gate;

use cardlab::{
    game::Reason,
    library::project_root,
    zero::{rollout, Opponent, Rollout, Vector, Weights, WIDTH},
    Catalog, Game,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

#[path = "zero/data.rs"]
mod data;
use data::{FORMAT, HOLDOUT, LIMIT, PAIRS, PERIOD, TRAIN};
const GATE: usize = 1024;
const DEFAULT_UPDATES: usize = 10000;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize, Default)]
struct State {
    signature: String,
    update: usize,
    games: u64,
    steps: u64,
    wins: u64,
    draws: u64,
    losses: u64,
    invalid_pairs: u64,
    timeouts: u64,
    truncated: u64,
    other_faults: u64,
    weights: Weights,
    moment: Weights,
    variance: Weights,
    baseline: [f32; 3],
    champion: Weights,
    champion_at: u64,
    archive: Vec<Weights>,
    gates: Vec<Value>,
}

fn save(path: &Path, data: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    serde_json::to_writer(&mut f, data)?;
    f.write_all(b"\n")?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)?;
    Ok(())
}

impl State {
    fn verify(&self, sig: &str) -> Result<()> {
        if self.signature != sig
            || self.update > 1_000_000
            || self.games != self.update as u64 * 2 * PAIRS as u64
            || [self.wins, self.draws, self.losses]
                .map(u128::from)
                .iter()
                .sum::<u128>()
                != u128::from(self.games)
            || [self.timeouts, self.truncated, self.other_faults]
                .map(u128::from)
                .iter()
                .sum::<u128>()
                != u128::from(self.invalid_pairs)
            || !(self.games..=self.games * u64::from(LIMIT)).contains(&self.steps)
            || self.archive.len() != self.update / PERIOD
            || self.gates.len() != self.archive.len()
            || !self.moment.vector().into_iter().all(f32::is_finite)
            || !self
                .variance
                .vector()
                .iter()
                .all(|v| v.is_finite() && *v >= 0.)
            || !self.baseline.iter().all(|b| (-1.0..=1.0).contains(b))
        {
            return Err("mismatched training inputs or incomplete checkpoint".into());
        }
        self.weights.validate()?;
        let mut expected = (0, Weights::default());
        for (i, (w, report)) in self.archive.iter().zip(&self.gates).enumerate() {
            w.validate()?;
            let at = ((i + 1) * PERIOD * PAIRS * 2) as u64;
            if report["games"] != at || !report["promoted"].is_boolean() {
                return Err("missing or out-of-order gate".into());
            }
            if report["promoted"] == true {
                expected = (at, *w);
            }
        }
        if (self.champion_at, self.champion) != expected {
            return Err("champion does not match promotion history".into());
        }
        Ok(())
    }
    fn snapshot(&self, champ: bool) -> Value {
        json!({"format":FORMAT, "train":TRAIN, "holdout":HOLDOUT, "signature":self.signature,
            "games":self.games,"steps":self.steps,"updates":self.update,
            "weights_at_games":if champ {self.champion_at}else{self.games},
            "weights":if champ {self.champion}else{self.weights},
            "invalid_pairs":self.invalid_pairs, "timeouts":self.timeouts,"truncated":self.truncated})
    }

    fn commit(&mut self, rows: &[Sample]) {
        debug_assert_eq!(rows.len(), PAIRS);
        // The baseline is frozen for a whole batch and estimated only from
        // preceding games. A policy never updates its own opponent's weights.
        let mut grad = [0.; WIDTH];
        let mut net = [0.; 3];
        let mut count = [0.; 3];
        for s in rows {
            for game in &s.games {
                self.games += 1;
                self.steps += u64::from(game.steps);
                match game.reward {
                    1 => self.wins += 1,
                    -1 => self.losses += 1,
                    _ => self.draws += 1,
                }
                let r = f32::from(game.reward);
                count[s.agent] += 1.;
                net[s.agent] += r;
                let advantage = r - self.baseline[s.agent];
                for (g, x) in grad.iter_mut().zip(game.gradient) {
                    *g += advantage * x
                }
            }
        }
        for i in 0..3 {
            if count[i] > 0. {
                self.baseline[i] += 0.05 * (net[i] / count[i] - self.baseline[i]);
            }
        }
        self.update += 1;
        let t = self.update as f32;
        let lr = 0.06 / (1. + t / 240.).sqrt();
        let mut m = self.moment.vector();
        let mut v = self.variance.vector();
        let mut w = self.weights.vector();
        for i in 0..WIDTH {
            let x = grad[i] / (2 * rows.len()) as f32;
            m[i] = 0.9 * m[i] + 0.1 * x;
            v[i] = 0.999 * v[i] + 0.001 * x * x;
            let delta =
                (m[i] / (1. - 0.9_f32.powf(t))) / ((v[i] / (1. - 0.999_f32.powf(t))).sqrt() + 1e-7);
            w[i] = (w[i] + lr * (delta - 0.0001 * w[i])).clamp(-12., 12.);
        }
        self.weights = Weights::from_vector(w);
        self.moment = Weights::from_vector(m);
        self.variance = Weights::from_vector(v);
    }
}

fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

// Small work packets for heterogeneous CPUs, ordered reduction for reproducibility.
fn parallel<T: Send>(n: usize, threads: usize, run: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let cursor = AtomicUsize::new(0);
    let mut slots: Vec<Option<T>> = (0..n).map(|_| None).collect();
    thread::scope(|s| {
        let mut workers = Vec::new();
        for _ in 0..threads.min(n.div_ceil(4)) {
            workers.push(s.spawn(|| {
                let mut items = vec![];
                loop {
                    let first = cursor.fetch_add(4, Ordering::Relaxed);
                    if first >= n {
                        break;
                    }
                    for j in first..n.min(first + 4) {
                        items.push((j, run(j)));
                    }
                }
                items
            }));
        }
        for worker in workers {
            for (i, v) in worker.join().unwrap() {
                slots[i] = Some(v);
            }
        }
    });
    slots.into_iter().map(Option::unwrap).collect()
}

struct Sample {
    agent: usize,
    games: [Rollout; 2],
}
struct Arena<F> {
    deals: Vec<F>,
    threads: usize,
    budget: Duration,
}
type Pair = std::result::Result<[Rollout; 2], Reason>;
impl<'a, F: Fn(u64) -> Game<'a> + Sync> Arena<F> {
    fn pair(&self, seed: u64, w: &Vector, opponent: Opponent<'_>, train: bool) -> Pair {
        let h = mix(seed);
        let i = h as usize % TRAIN.len();
        let j = if h >> 62 == 0 {
            i
        } else {
            (h >> 22) as usize % TRAIN.len()
        };
        let deal = &self.deals[i * TRAIN.len() + j];
        let play = |seat| rollout(deal(seed), seat, w, opponent, seed, self.budget, train);
        Ok([play(0)?, play(1)?])
    }
    fn train(&self, state: &mut State) -> Result<()> {
        let w = state.weights.vector();
        let champion = state.champion.vector();
        let history: Vec<_> = state.archive.iter().map(Weights::vector).collect();
        let mut samples = Vec::with_capacity(PAIRS);
        // Keep an independent seed block per update. Failed pairs consume
        // their seeds without entering either the score or the gradient.
        let mut seed = 0x1000_0000_0000_0000 + ((state.update as u64) << 20);
        let mut failures = 0;
        while samples.len() < PAIRS {
            let batch = parallel(PAIRS - samples.len(), self.threads, |idx| {
                let s = seed + idx as u64;
                let h = mix(s ^ 0xa195fa2088);
                let (agent, opponent) = match h % 8 {
                    0 | 1 => (0, Opponent::Greedy),
                    2..=4 => (1, Opponent::Frozen(&champion)),
                    _ if !history.is_empty() => (
                        2,
                        Opponent::Frozen(&history[(h >> 8) as usize % history.len()]),
                    ),
                    _ => (2, Opponent::Frozen(&w)),
                };
                self.pair(s, &w, opponent, true)
                    .map(|games| Sample { agent, games })
            });
            let first = seed;
            seed += batch.len() as u64;
            for (i, result) in batch.into_iter().enumerate() {
                match result {
                    Ok(sample) => samples.push(sample),
                    Err(reason) => {
                        eprintln!(
                            "rejected pair update={} seed={} reason={reason:?}",
                            state.update + 1,
                            first + i as u64
                        );
                        state.invalid_pairs += 1;
                        failures += 1;
                        match reason {
                            Reason::Time => state.timeouts += 1,
                            Reason::StepLimit => state.truncated += 1,
                            _ => state.other_faults += 1,
                        }
                    }
                }
            }
            if failures > PAIRS / 20 {
                return Err("excessive invalid pairs, inspect engine or budget".into());
            }
        }
        state.commit(&samples);
        Ok(())
    }
    fn gate(&self, state: &mut State) {
        let w = state.weights.vector();
        let champ = state.champion.vector();
        let history: Vec<_> = state.archive.iter().map(Weights::vector).collect();
        let start = 0x8000_0000_0000_0000 + ((state.update as u64) << 20);
        let data = parallel(GATE * 3, self.threads, |i| {
            let seed = start + i as u64;
            let opponent = match i / GATE {
                0 => Opponent::Frozen(&champ),
                1 => Opponent::Greedy,
                _ if history.is_empty() => Opponent::Frozen(&champ),
                _ => Opponent::Frozen(&history[mix(seed) as usize % history.len()]),
            };
            let rewards = |p: Pair| p.map(|games| games.map(|g| g.reward));
            let a = rewards(self.pair(seed, &w, opponent, false))?;
            if i < GATE {
                return Ok(a);
            }
            let b = rewards(self.pair(seed, &champ, opponent, false))?;
            Ok::<_, Reason>([a[0] - b[0], a[1] - b[1]])
        });
        let invalid = data.iter().filter(|v| v.is_err()).count();
        let d: Vec<_> = data.into_iter().map(|v| v.unwrap_or_default()).collect();
        let mut report = gate::assess(&d[..GATE], &d[GATE..2 * GATE], &d[2 * GATE..], invalid);
        report["games"] = json!(state.games);
        report["seed_start"] = json!(start);
        if report["promoted"] == true {
            state.champion = state.weights;
            state.champion_at = state.games;
        }
        eprintln!("gate {report}");
        state.gates.push(report);
        state.archive.push(state.weights);
    }
}

fn main() -> Result<()> {
    let root = project_root();
    let mut args = std::env::args().skip(1);
    let dir = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/zero"));
    let updates = args
        .next()
        .map_or(Ok(DEFAULT_UPDATES), |s| s.parse::<usize>())?;
    let threads = args.next().map_or_else(
        || Ok(thread::available_parallelism()?.get()),
        |s| Ok::<_, Box<dyn std::error::Error>>(s.parse::<usize>()?),
    )?;
    let budget = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    if !(1..=1000000).contains(&updates)
        || !(1..=256).contains(&threads)
        || args.next().is_some()
        || budget.is_zero()
    {
        return Err(
            "expected zero [dir] [updates: 1..1000000] [threads: 1..256] with positive timeout"
                .into(),
        );
    }
    fs::create_dir_all(&dir)?;
    let lock = fs::File::create(dir.join("writer.lock"))?;
    lock.try_lock()?;
    let c = Catalog::standard("zh-CN", Default::default())?;
    let (decks, signature) = data::training(&root, &c)?;
    let mut deals = vec![];
    for first in &decks {
        for second in &decks {
            deals.push(Game::prepare(&c, [first, second], LIMIT)?);
        }
    }
    let arena = Arena {
        deals,
        threads,
        budget,
    };
    let path = dir.join("state.json");
    let mut state: State = if path.exists() {
        serde_json::from_slice(&fs::read(&path)?)?
    } else {
        State {
            signature: signature.clone(),
            ..State::default()
        }
    };
    state.verify(&signature)?;
    if updates < state.update {
        return Err("target precedes existing checkpoint".into());
    }
    let start = Instant::now();
    let initial = state.games;
    eprintln!(
        "start games={initial} target={} threads={threads} signature={signature}",
        updates * PAIRS * 2
    );
    while state.update < updates {
        arena.train(&mut state)?;
        let at_gate = state.update.is_multiple_of(PERIOD);
        if at_gate {
            arena.gate(&mut state);
        }
        if state.update.is_multiple_of(10) || state.update == updates {
            state.verify(&signature)?;
            save(&path, &state)?;
            let elapsed = start.elapsed().as_secs_f64();
            let speed = (state.games - initial) as f64 / elapsed;
            eprintln!("update={} games={} steps={} valid_wdl={}/{}/{} rejected={} champion={} gps={speed:.1} elapsed={elapsed:.1}",state.update,state.games,state.steps,state.wins,state.draws,state.losses,state.invalid_pairs,state.champion_at);
        }
        if at_gate {
            save(&dir.join("champion.json"), &state.snapshot(true))?;
        }
    }
    save(&dir.join("latest.json"), &state.snapshot(false))?;
    save(&dir.join("champion.json"), &state.snapshot(true))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_update_uses_return_sign_and_never_mutates_the_opponent() {
        let game = |reward, direction| {
            let mut gradient = [0.; WIDTH];
            gradient[0] = direction;
            Rollout {
                reward,
                steps: 10,
                gradient,
            }
        };
        let samples: Vec<_> = (0..PAIRS)
            .map(|_| Sample {
                agent: 1,
                games: [game(1, 1.), game(-1, -1.)],
            })
            .collect();
        let mut state = State::default();
        state.commit(&samples);
        state.verify("").unwrap();
        assert!(state.weights.vector()[0] > 0.);
        assert_eq!(state.weights.vector()[1..], [0.; WIDTH - 1]);
        assert_eq!(state.champion, Weights::default());
        assert_eq!(
            (state.wins, state.draws, state.losses),
            (PAIRS as u64, 0, PAIRS as u64)
        );
        assert_eq!(state.baseline, [0.; 3]);
        let mut resume: State =
            serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap();
        resume.verify("").unwrap();
        assert!(resume.verify("changed").is_err());
        state.commit(&samples);
        resume.commit(&samples);
        assert_eq!(state.weights, resume.weights);
        assert_eq!(state.moment, resume.moment);
        assert_eq!(state.variance, resume.variance);
        resume.champion = resume.weights;
        assert!(resume.verify("").is_err());
        resume.champion = Weights::default();
        resume.losses += 1;
        assert!(resume.verify("").is_err());
    }

    #[test]
    fn ordered_parallel_reduction_preserves_seed_order() {
        let samples = parallel(1027, 5, |i| mix(i as u64));
        assert_eq!(samples, parallel(1027, 1, |i| mix(i as u64)));
    }

    #[test]
    fn published_models_and_holdout_results_match_the_checkpoint() {
        let root = project_root();
        let dir = root.join("reports/training/zero-50m");
        let state: State =
            serde_json::from_slice(&fs::read(dir.join("state.json")).unwrap()).unwrap();
        state.verify(&state.signature).unwrap();
        assert_eq!(state.games, 50_000_000);
        for (name, model, expected, generation) in [
            ("champion", "zero.json", state.champion, state.champion_at),
            ("latest", "zero-latest.json", state.weights, state.games),
        ] {
            let weights = Weights::load(root.join("models").join(model)).unwrap();
            assert_eq!(weights, expected);
            let report: Value =
                serde_json::from_slice(&fs::read(dir.join(format!("{name}.json"))).unwrap())
                    .unwrap();
            assert_eq!(report["signature"], state.signature);
            assert_eq!(report["weights_at_games"], generation);
            assert_eq!(report["training_games"], state.games);
            assert_eq!(
                serde_json::from_value::<Weights>(report["weights"].clone()).unwrap(),
                expected
            );
            assert_eq!(report["valid_games"], 60_000);
        }
    }
}
