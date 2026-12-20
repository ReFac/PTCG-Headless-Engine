//! Distil bilingual policies exclusively from registered training decks.
//! registered_base NEW_OUTPUT_DIR [GAMES_PER_REGION=1024] [EPOCHS_PER_STAGE=2]
use cardlab::{
    library::project_root,
    neural::{Master, Model, TurnGuard},
    Catalog, Deck,
};
use rand::{seq::SliceRandom, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde_json::json;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    io::{BufWriter, Write},
    path::Path,
    thread,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[allow(dead_code)]
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
pub mod events;
// train::train shares record::plays for exposure accounting. Its optional
// single-card curriculum is never called by this executable.
#[allow(dead_code)]
#[path = "master/pool.rs"]
mod pool;
#[allow(dead_code)]
#[path = "master/record.rs"]
mod record;
#[allow(dead_code)]
#[path = "master/replay.rs"]
mod replay;
#[path = "master/train.rs"]
mod train;
use replay::Replay;

const REGIONS: [&str; 2] = ["zh-CN", "en"];
const USAGE: &str = "registered_base NEW_OUTPUT_DIR [GAMES_PER_REGION=1024] [EPOCHS_PER_STAGE=2]";
const TRANSFER_SEED: u64 = 0x3694_1216;

// A fresh random cycle per round covers both seats before repeating a deck.
fn schedule(size: usize, games: usize, base: u64) -> Result<Vec<[usize; 2]>> {
    if size < 2 || games < size || games > u32::MAX as usize {
        return Err("need at least two decks and one game per registration".into());
    }
    let mut rng = ChaCha8Rng::seed_from_u64(base ^ 0xf9c1);
    let mut indices: Vec<_> = (0..size).collect();
    let mut matches = Vec::with_capacity(games);
    while matches.len() < games {
        indices.shuffle(&mut rng);
        for i in 0..size.min(games - matches.len()) {
            matches.push([indices[i], indices[(i + 1) % size]]);
        }
    }
    Ok(matches)
}

fn lessons(
    c: &Catalog,
    region: &str,
    decks: &[Deck],
    games: usize,
    base: u64,
) -> Result<Vec<Replay>> {
    if decks.iter().collect::<BTreeSet<_>>().len() != decks.len() {
        return Err("duplicate registration in the training split".into());
    }
    let order = schedule(decks.len(), games, base)?;
    let workers = thread::available_parallelism()?.get().min(20);
    let worker = |j: usize| {
        let mut rows = vec![];
        for i in (j..games).step_by(workers) {
            let seed = base + i as u64;
            let mut guard = TurnGuard::default();
            let row = Replay::record(
                "bot:registered-tactics".into(),
                region.to_owned(),
                order[i].map(|a| decks[a].clone()),
                seed,
                [true; 2],
                c,
                |g| guard.check(g, Master::demonstrate(g)),
            )
            .map_err(|e| format!("deal {seed}: {e}"))?;
            rows.push(row);
        }
        Ok::<_, String>(rows)
    };
    let mut rows = thread::scope(|scope| {
        let tasks: Vec<_> = (0..workers)
            .map(|i| scope.spawn(move || worker(i)))
            .collect();
        let mut all = vec![];
        for t in tasks {
            all.extend(t.join().map_err(|_| "demonstration worker panicked")??);
        }
        Ok::<_, String>(all)
    })?;
    rows.sort_unstable_by_key(|r| r.seed);
    Ok(rows)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    if args.is_empty() || args.len() > 3 {
        return Err(USAGE.into());
    }
    let output = Path::new(&args[0]);
    let games = args.get(1).map_or(Ok(1024), |s| s.parse())?;
    let epochs = args.get(2).map_or(Ok(2), |s| s.parse())?;
    if epochs == 0 {
        return Err(USAGE.into());
    }
    fs::create_dir(output)?;
    let zh = Catalog::standard("zh-CN", Default::default())?;
    let en = Catalog::standard("en", Default::default())?;
    let catalogs = [&zh, &en];
    let root = project_root();
    let v1_file = root.join("models/neural.json");
    let v1 = Model::load(&v1_file)?;
    if v1.signature != data::training(&root, &zh)?.1 {
        return Err("expected v1 initialized from the Fuzhou training split".into());
    }
    let log = output.join("teachers.jsonl");
    let master = output.join("master.bin");
    let transfer = output.join("transfer.bin");
    let mut report = vec![];
    let mut writer = BufWriter::new(fs::File::create_new(&log)?);
    for (region, c) in REGIONS.into_iter().zip(catalogs) {
        let decks = events::training(c, region)?;
        let seed = 0xb700_0000_0000_0000u64 | (u64::from(region == "en") << 55);
        let rows = lessons(c, region, &decks, games, seed)?;
        for row in &rows {
            serde_json::to_writer(&mut writer, row)?;
            writeln!(writer)?;
        }
        writer.flush()?;
        let entry = json!({
            "region":region, "training_decks":decks.len(),
            "training_fnv1a64":events::fingerprint(&serde_json::to_vec(&decks)?),
            "games":rows.len(), "seed_start":seed.to_string(),
            "actions":rows.iter().map(|r| r.actions.len()).sum::<usize>(),
        });
        eprintln!("{entry}");
        report.push(entry);
    }
    drop(writer);
    let log = log.to_str().ok_or("expected UTF-8 output directory")?;
    let bootstrap = || Master::bootstrap(&v1, &zh, &catalogs);
    train::train(
        catalogs,
        bootstrap()?,
        bootstrap()?,
        log,
        epochs,
        &master,
        &mut fs::File::create_new(output.join("master.json"))?,
    )?;
    let mut shared = Master::load(&master, &zh)?;
    shared.enable_transfer(TRANSFER_SEED)?;
    train::train(
        catalogs,
        Master::load(&master, &zh)?,
        shared,
        log,
        epochs,
        &transfer,
        &mut fs::File::create_new(output.join("transfer.json"))?,
    )?;
    for c in catalogs {
        Master::load_transfer(&transfer, c)?;
    }
    let summary = json!({
        "parent":"models/neural.json", "parent_fnv1a64":events::fingerprint(&fs::read(v1_file)?),
        "teacher":"bot:registered-tactics", "epochs_per_stage":epochs, "regions":report,
        "teachers_fnv1a64":events::fingerprint(&fs::read(log)?),
        "master_fnv1a64":events::fingerprint(&fs::read(master)?),
        "transfer_fnv1a64":events::fingerprint(&fs::read(transfer)?),
    });
    fs::write(
        output.join("base.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    println!("{summary}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_cover_every_training_registration_on_both_seats() {
        for size in [117, 296] {
            let rows = schedule(size, 1024, 42).unwrap();
            assert_eq!(rows.len(), 1024);
            assert_eq!(rows, schedule(size, 1024, 42).unwrap());
            assert!(rows.iter().all(|[left, right]| left != right));
            for chunk in rows.chunks(size) {
                for side in 0..2 {
                    let seen: BTreeSet<_> = chunk.iter().map(|pair| pair[side]).collect();
                    assert_eq!(seen.len(), chunk.len());
                    assert!(seen.last().is_some_and(|&i| i < size));
                }
            }
            assert!(schedule(size, size - 1, 42).is_err());
        }
        assert!(schedule(1, 2, 42).is_err());
    }
}
