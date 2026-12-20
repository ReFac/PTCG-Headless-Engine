//! Round robin of training registrations under one frozen controller.
//! league_meta PAIRS [environment.json] where weights are keyed by Fuzhou rank.
//! league_meta PAIRS --compare RANK MODEL tests one specialist against the
//! same field, replacing only the model playing the selected registration.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{league::League, Master, TurnGuard},
    Catalog, Deck, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde_json::json;
use std::{
    collections::BTreeMap,
    error::Error,
    fs, thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;
const SEED: u64 = 0xe200_0000_0000_0000;
const N: usize = data::TRAIN.len();
const UNIFORM: [f64; N] = [1. / N as f64; N];
const ITER: usize = 50_000;
const USAGE: &str = "league_meta PAIRS_PER_MATCHUP [rank-weights.json | --compare RANK MODEL]";

fn environment(weights: BTreeMap<usize, f64>) -> Result<[f64; N]> {
    let mut x = [0.; N];
    for (rank, weight) in weights {
        let i = data::TRAIN
            .iter()
            .position(|&r| r == rank)
            .ok_or("unknown or reserved rank")?;
        if weight < 0. || !weight.is_finite() {
            return Err("invalid weight".into());
        }
        x[i] = weight;
    }
    let total = x.iter().sum::<f64>();
    if total <= 0. || !total.is_finite() {
        return Err("invalid weight sum".into());
    }
    Ok(x.map(|v| v / total))
}

fn score(row: &[f64], mix: &[f64]) -> f64 {
    row.iter().zip(mix).map(|(x, y)| x * y).sum()
}

// Symmetric constant-sum game. Against its own mixture every policy scores
// 0.5, so regret against a pure response is the row score minus 0.5.
fn equilibrium<const K: usize>(payoff: &[[f64; K]; K]) -> ([f64; K], f64) {
    let mut regret = [0.; K];
    let mut total = [0.; K];
    for _ in 0..ITER {
        let mass = regret.iter().sum::<f64>();
        let p = if mass == 0. {
            [1. / K as f64; K]
        } else {
            regret.map(|x| x / mass)
        };
        for i in 0..K {
            total[i] += p[i];
            regret[i] = (regret[i] + score(&payoff[i], &p) - 0.5).max(0.);
        }
    }
    let mix = total.map(|x| x / ITER as f64);
    let exploit = payoff
        .iter()
        .map(|row| score(row, &mix))
        .fold(0.5, f64::max)
        - 0.5;
    (mix, exploit)
}

fn play(
    players: [&Master; 2],
    mut game: Game,
    lists: [&Deck; 2],
    seed: u64,
    seat: usize,
    timeout: Duration,
) -> Option<(i8, usize)> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x9d3e);
    let mut guard = TurnGuard::default();
    let mut turn = game.turn();
    let mut start = Instant::now();
    while game.outcome().is_none() {
        if game.turn() != turn {
            turn = game.turn();
            start = Instant::now();
        }
        let pick = guard.check(&game, players[game.actor()].choose(&game, &mut rng, 0));
        if start.elapsed() >= timeout {
            return None;
        }
        game.step(pick).ok()?;
    }
    let out = game.outcome()?;
    use Reason::*;
    if !matches!(
        out.reason,
        Prizes | EmptyField | DeckOut | VictorySymbol | Simultaneous
    ) {
        return None;
    }
    game.audit(lists).ok()?;
    Some((out.reward()[seat], guard.interventions))
}

#[derive(Default)]
struct Stats {
    // [generalist, specialist], each from the selected deck's perspective.
    counts: [[u64; 3]; 2],
    guards: [usize; 2],
    // Histogram of changes in half-points across paired, seat-swapped games.
    changes: [u64; 9],
}

impl Stats {
    fn record(&mut self, side: usize, games: [(i8, usize); 2]) -> i8 {
        let mut sum = 0;
        for (reward, guards) in games {
            self.counts[side][(1 - reward) as usize] += 1;
            self.guards[side] += guards;
            sum += reward;
        }
        sum
    }
}

#[derive(serde::Serialize)]
struct Candidate {
    rank: usize,
    uniform: f64,
    environment: f64,
    vs_equilibrium: f64,
    robust: f64,
    worst: f64,
    nash_weight: f64,
}

fn comparison_jobs(rank: usize) -> Result<Vec<(usize, usize)>> {
    let i = data::TRAIN
        .iter()
        .position(|&r| r == rank)
        .ok_or("unknown or reserved rank")?;
    Ok((0..N).filter(|&j| j != i).map(|j| (i, j)).collect())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    let pairs = args.first().ok_or(USAGE)?.parse::<u32>()?;
    if pairs == 0 {
        return Err(USAGE.into());
    }
    let mut env = UNIFORM;
    let mut specialist_path = None;
    let jobs: Vec<_> = match &args[1..] {
        [flag, rank, path] if flag == "--compare" => {
            specialist_path = Some(path);
            comparison_jobs(rank.parse()?)?
        }
        [] | [_] => {
            if let Some(path) = args.get(1) {
                env = environment(serde_json::from_slice(&fs::read(path)?)?)?;
            }
            (0..N)
                .flat_map(|i| (i + 1..N).map(move |j| (i, j)))
                .collect()
        }
        _ => return Err(USAGE.into()),
    };
    let timeout = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    let root = project_root();
    let c = Catalog::standard("zh-CN", Default::default())?;
    let (decks, signature) = data::training(&root, &c)?;
    let load = |path: &std::path::Path| -> Result<Master> {
        let actor = League::load_for(path, "zh-CN")?;
        if actor.registered.is_some() {
            return Ok(Master::load_league(
                &c,
                &path.with_file_name("transfer.bin"),
                path,
                &path.with_file_name("hand-zh-CN.json"),
            )?);
        }
        let mut model = Master::load_transfer(&root.join("models/transfer.bin"), &c)?;
        if model.unembedded_indices().next().is_some() {
            return Err("incomplete table".into());
        }
        model.install_league(actor)?;
        Ok(model)
    };
    let generalist = std::env::var("PTCG_LEAGUE_MODEL")
        .unwrap_or_else(|_| "models/registered/league-zh-CN.json".into());
    let model = load(&root.join(&generalist))?;
    let specialist = specialist_path
        .map(|path| load(path.as_ref()))
        .transpose()?;
    let workers = thread::available_parallelism()?.get().min(8);
    let worker = |id| -> std::result::Result<Vec<_>, String> {
        let mut rows = vec![];
        for k in (id..jobs.len()).step_by(workers) {
            let (i, j) = jobs[k];
            let ab = [&decks[i], &decks[j]];
            let ba = [&decks[j], &decks[i]];
            let left = Game::prepare(&c, ab, data::LIMIT)?;
            let right = Game::prepare(&c, ba, data::LIMIT)?;
            let mut stats = Stats::default();
            let base = if specialist.is_some() {
                0xe300_0000_0000_0000 | ((i as u64) << 40) | ((j as u64) << 32)
            } else {
                SEED + ((k as u64) << 32)
            };
            for offset in 0..pairs {
                let seed = base + u64::from(offset);
                let both = |candidate: &Master| -> Option<_> {
                    Some([
                        play([candidate, &model], left(seed), ab, seed, 0, timeout)?,
                        play([&model, candidate], right(seed), ba, seed, 1, timeout)?,
                    ])
                };
                let Some(control) = both(&model) else {
                    continue;
                };
                if let Some(other) = &specialist {
                    // A failure excludes the seed from *both* policies.
                    let Some(treatment) = both(other) else {
                        continue;
                    };
                    let change = stats.record(1, treatment) - stats.record(0, control);
                    stats.changes[(change + 4) as usize] += 1;
                } else {
                    stats.record(0, control);
                }
            }
            rows.push((k, stats, base));
        }
        Ok(rows)
    };
    let mut rows = thread::scope(|s| -> Result<Vec<_>> {
        let tasks: Vec<_> = (0..workers).map(|i| s.spawn(move || worker(i))).collect();
        let mut rows = vec![];
        for t in tasks {
            rows.extend(t.join().map_err(|_| "worker panicked")??);
        }
        Ok(rows)
    })?;
    rows.sort_unstable_by_key(|x| x.0);
    let mut matrix = [[0.5; N]; N];
    let mut invalid = 0;
    let mut matchups = vec![];
    let mut totals = [[0u64; 3]; 2];
    let mut changes = [0u64; 9];
    for (k, stats, base) in rows {
        let [wins, draws, losses] = stats.counts[0];
        let (i, j) = jobs[k];
        let n = wins + draws + losses;
        if n == 0 {
            return Err("matchup has no valid pairs".into());
        }
        let skipped = u64::from(pairs) - n / 2;
        invalid += skipped;
        matrix[i][j] = (wins as f64 + 0.5 * draws as f64) / n as f64;
        matrix[j][i] = 1. - matrix[i][j];
        let ranks = [data::TRAIN[i], data::TRAIN[j]];
        if specialist.is_some() {
            for (count, row) in totals.iter_mut().zip(stats.counts) {
                for (n, add) in count.iter_mut().zip(row) {
                    *n += add;
                }
            }
            for (n, add) in changes.iter_mut().zip(stats.changes) {
                *n += add;
            }
            matchups.push(json!({
                "ranks":ranks,"seed_start":base.to_string(),"wdl":stats.counts,
                "invalid_pairs":skipped,"guard_interventions":stats.guards,"score_changes":stats.changes,
            }));
        } else {
            matchups.push(json!({
                "ranks":ranks,"seed_start":base.to_string(),"wins":wins,"draws":draws,
                "losses":losses,"invalid_pairs":skipped,"guard_interventions":stats.guards[0]
            }));
        }
    }
    if let Some(path) = specialist_path {
        let valid = totals[0].iter().sum::<u64>();
        let scores = totals.map(|[w, d, _]| (w as f64 + 0.5 * d as f64) / valid as f64);
        println!(
            "{}",
            json!({
                "region":"zh-CN","training_signature":signature,"rank":data::TRAIN[jobs[0].0],
                "policy_order":[generalist,path],"opponent":generalist,
                "sims":0,"pairs_per_matchup":pairs,"timeout_ms":timeout.as_millis(),
                "valid_games_per_policy":valid,"invalid_pairs":invalid,"wdl":totals,
                "scores":scores,"score_delta":scores[1]-scores[0],"matchups":matchups,
                "score_changes":changes,"score_changes_unit":"Seeds by specialist minus generalist score over two seats, from -2 to +2 in half-point increments"
            })
        );
        return Ok(());
    }
    let (mix, exploit) = equilibrium(&matrix);
    // Robustness here is the least score against three proposed fields.
    // The worst single matchup is a separate statistic. The solver gap
    // measures convergence on this matrix, not Monte Carlo uncertainty.
    let mut ranking: Vec<_> = matrix
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let uniform = score(row, &UNIFORM);
            let environment = score(row, &env);
            let vs_equilibrium = score(row, &mix);
            Candidate {
                rank: data::TRAIN[i],
                uniform,
                environment,
                vs_equilibrium,
                robust: uniform.min(environment).min(vs_equilibrium),
                worst: row.iter().copied().fold(1., f64::min),
                nash_weight: mix[i],
            }
        })
        .collect();
    ranking.sort_by(|a, b| {
        b.robust
            .total_cmp(&a.robust)
            .then(b.environment.total_cmp(&a.environment))
            .then(b.uniform.total_cmp(&a.uniform))
    });
    let n = u64::from(pairs) * jobs.len() as u64;
    println!(
        "{}",
        json!({
            "region":"zh-CN","training_signature":signature,"ranks":data::TRAIN,
            "environment":env,"model":generalist,"sims":0,
            "pairs_per_matchup":pairs,"valid_games":2*(n-invalid),"invalid_pairs":invalid,
            "timeout_ms":timeout.as_millis(),"matrix":matrix,"nash":mix,"iterations":ITER,
            "exploitability":exploit,"duality_gap":2.*exploit,"ranking":ranking,"matchups":matchups
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opponent_weights_are_normalized_and_holdouts_never_enter() {
        assert!(environment(BTreeMap::new()).is_err());
        assert!(environment(BTreeMap::from([(data::HOLDOUT[0], 1.)])).is_err());
        assert!(environment(BTreeMap::from([(data::TRAIN[0], -1.)])).is_err());
        let w = environment(serde_json::from_str(r#"{"1":3,"4":1}"#).unwrap()).unwrap();
        assert_eq!(w[0], 0.75);
        assert_eq!(w[1], 0.25);
        assert_eq!(w.iter().sum::<f64>(), 1.);
    }

    #[test]
    fn specialist_only_replaces_the_selected_controller() {
        assert!(comparison_jobs(data::HOLDOUT[0]).is_err());
        let jobs = comparison_jobs(17).unwrap();
        assert_eq!(jobs.len(), N - 1);
        for (i, j) in jobs {
            assert_eq!(data::TRAIN[i], 17);
            assert_ne!(i, j);
        }
        let mut stats = Stats::default();
        let gain = stats.record(1, [(1, 0), (1, 1)]) - stats.record(0, [(0, 1), (-1, 1)]);
        assert_eq!(gain, 3);
        assert_eq!(stats.counts, [[0, 1, 1], [2, 0, 0]]);
        assert_eq!(stats.guards, [2, 1]);
    }

    #[test]
    fn equilibrium_handles_dominance_ties_and_counter_cycles() {
        let (p, gap) = equilibrium(&[[0.5, 0.8], [0.2, 0.5]]);
        assert!(p[0] > 0.999 && gap < 1e-4);
        let (p, gap) = equilibrium(&[[0.5; 2]; 2]);
        assert_eq!(p, [0.5, 0.5]);
        assert_eq!(gap, 0.);
        let a = [[0.5, 1., 0.], [0., 0.5, 1.], [1., 0., 0.5]];
        let (p, gap) = equilibrium(&a);
        assert!(p.iter().all(|x| (x - 1. / 3.).abs() < 1e-6));
        assert!(gap < 1e-6);
    }
}
