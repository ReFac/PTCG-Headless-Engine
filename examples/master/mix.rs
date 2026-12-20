//! Generate cross-deck demonstrations from the frozen registered transfer model. Every
//! anchor plays another list. Neither the reward nor the opening hand
//! participates in the selection of a deal.
use super::{events, Replay, Result};
use cardlab::{
    neural::{Master, TurnGuard},
    Catalog,
};
use rand::{seq::SliceRandom, Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::{path::Path, thread};

pub(super) fn generate(c: &Catalog, region: &str, path: &Path, rounds: u32) -> Result<Vec<Replay>> {
    let decks = events::training(c, region)?;
    if decks.len() < 2 || rounds == 0 {
        return Err("at least two decks and one round required".into());
    }
    let teacher = Master::load_transfer(path, c)?;
    let base = 0xb800_0000_0000_0000u64 | (u64::from(region == "en") << 55);
    let mut schedule = vec![];
    let mut order: Vec<_> = (0..decks.len()).collect();
    for r in 0..rounds {
        let mut schedule_rng = ChaCha8Rng::seed_from_u64(base ^ r as u64);
        order.shuffle(&mut schedule_rng);
        for (i, &a) in order.iter().enumerate() {
            schedule.push((a, order[(i + 1) % order.len()]));
        }
    }
    let workers = thread::available_parallelism()?.get().min(28);
    let worker = |j: usize| {
        let mut rows = vec![];
        for i in (j..schedule.len()).step_by(workers) {
            let (a, b) = schedule[i];
            let mut accepted = None;
            for attempt in 0..8 {
                let seed = base + 8 * i as u64 + attempt;
                let mut choices =
                    [7, 11].map(|n| ChaCha8Rng::seed_from_u64(seed ^ (n * 0x70cb_607d)));
                let mut guards = TurnGuard::default();
                let row = Replay::record(
                    "bot:registered-cross".into(),
                    region.to_owned(),
                    [decks[a].clone(), decks[b].clone()],
                    seed,
                    [true; 2],
                    c,
                    |g| {
                        let rng = &mut choices[g.actor()];
                        let budget = if rng.gen_ratio(1, 3) { 32 } else { 1 };
                        let index = teacher.choose(g, rng, budget);
                        guards.check(g, index)
                    },
                );
                match row {
                    Ok(row) => {
                        accepted = Some(row);
                        break;
                    }
                    Err(e) if e.starts_with("truncated match") => continue,
                    Err(e) => return Err(format!("deal {seed}: {e}")),
                }
            }
            rows.push((
                i,
                accepted.ok_or_else(|| format!("no terminal deal for anchor {i}"))?,
            ));
        }
        Ok::<_, String>(rows)
    };
    let mut rows = thread::scope(|s| {
        let tasks: Vec<_> = (0..workers).map(|j| s.spawn(move || worker(j))).collect();
        let mut rows = vec![];
        for task in tasks {
            rows.extend(task.join().map_err(|_| "cross-play worker panicked")??);
        }
        Ok::<_, String>(rows)
    })?;
    rows.sort_unstable_by_key(|x| x.0);
    Ok(rows.into_iter().map(|x| x.1).collect())
}
