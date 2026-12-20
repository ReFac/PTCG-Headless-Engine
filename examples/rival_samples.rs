//! Distil the no-search planning policy. Select whole, registered decks
//! first, with both seats on the same side of the student split.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{
        rival::{Rival, DIM, WIDTH},
        DeckPlan, Master, TurnGuard,
    },
    Catalog, Deck, Game,
};
use rand::{seq::SliceRandom, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde_json::json;
use std::{
    error::Error,
    fs,
    io::{BufWriter, Write},
    thread,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
pub mod data;
#[path = "league/events.rs"]
pub mod events;

#[derive(Default)]
struct Batch {
    bytes: Vec<u8>,
    seen: usize,
    outside: usize,
    single: usize,
    correct: usize,
}
fn play(
    c: &Catalog,
    bot: &Master,
    lists: [&Deck; 2],
    seed: u64,
) -> std::result::Result<Option<Batch>, String> {
    let mut batch = Batch::default();
    let mut g = Game::new(c, lists, seed, data::LIMIT)?;
    let mut guard = TurnGuard::default();
    while g.outcome().is_none() {
        let mut pick = 0;
        let o = g.observe();
        if o.actions.len() > 1 {
            pick = bot.policy(&g);
            if g.turn() > 0 {
                batch.seen += 1;
                let rows = Rival::examples(&c.cards, &o, &DeckPlan::for_actor(&g));
                let label = rows.iter().position(|(id, _)| *id == pick);
                match label {
                    None => batch.outside += 1,
                    Some(_) if rows.len() == 1 => batch.single += 1,
                    Some(k) => {
                        batch.correct += usize::from(k == 0);
                        let start = batch.bytes.len();
                        for v in [rows.len() as f32, k as f32] {
                            batch.bytes.extend_from_slice(&v.to_le_bytes());
                        }
                        for (_, x) in rows {
                            for v in x {
                                batch.bytes.extend_from_slice(&v.to_le_bytes());
                            }
                        }
                        batch.bytes.resize(start + (2 + WIDTH * DIM) * 4, 0);
                    }
                }
            }
        }
        g.step(guard.check(&g, pick))?;
    }
    g.audit(lists)?;
    Ok(
        (g.outcome().unwrap().reason != Reason::StepLimit && guard.interventions == 0)
            .then_some(batch),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [region, dir] = args.as_slice() else {
        return Err("rival_samples zh-CN|en NEW_DIRECTORY".into());
    };
    let dir = std::path::Path::new(dir);
    fs::create_dir(dir)?;
    let mut file = BufWriter::new(fs::File::create_new(dir.join("samples.bin"))?);
    let root = project_root().join("models/registered");
    let c = Catalog::standard(region, Default::default())?;
    let decks = events::training(&c, region)?;
    let actor = root.join(format!("planning-{region}.json"));
    let bot = Master::load_league(
        &c,
        &root.join("transfer.bin"),
        &actor,
        &root.join(format!("hand-{region}.json")),
    )?;
    let seed = 0xc900_0000_0000_0000 | (u64::from(region == "en") << 55);
    let mut ids: Vec<_> = (0..decks.len()).collect();
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    ids.shuffle(&mut rng);
    let (hold, train) = ids.split_at(ids.len().div_ceil(8));
    let mut stats = vec![];
    let threads = thread::available_parallelism()?.get().min(22);
    for (part, (pool, n)) in [(train, 2048), (hold, 256)].into_iter().enumerate() {
        let prefix = seed | ((part as u64) << 48);
        let mut counts = [0; 5];
        for start in (0..n).step_by(256) {
            let deals: Vec<_> = (start..start + 256)
                .map(|i| {
                    let a = pool[i % pool.len()];
                    let b = *pool.choose(&mut rng).unwrap();
                    ([&decks[a], &decks[b]], prefix + i as u64)
                })
                .collect();
            let runs = thread::scope(|s| {
                let jobs: Vec<_> = deals
                    .chunks(deals.len().div_ceil(threads))
                    .map(|slice| {
                        s.spawn(|| {
                            slice
                                .iter()
                                .map(|&(lists, seed)| play(&c, &bot, lists, seed))
                                .collect::<std::result::Result<Vec<_>, _>>()
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .map(|h| h.join().expect("simulation thread"))
                    .collect::<std::result::Result<Vec<_>, _>>()
            })?;
            for row in runs.into_iter().flatten() {
                let Some(b) = row else {
                    counts[0] += 1;
                    continue;
                };
                counts[1] += b.seen;
                counts[2] += b.outside;
                counts[3] += b.single;
                counts[4] += b.correct;
                file.write_all(&b.bytes)?;
            }
        }
        let [excluded, decisions, outside, unambiguous, top1] = counts;
        let rows = decisions - outside - unambiguous;
        stats.push(
            json!({"training_indices":pool,"seed":prefix.to_string(),"games":n,
            "excluded":excluded,"decisions":decisions,"outside":outside,"unambiguous":unambiguous,
            "top1":top1,"rows":rows}),
        );
        eprintln!("{region} split {part}: {decisions} choices, {rows} training rows");
    }
    file.flush()?;
    fs::write(
        dir.join("samples.json"),
        serde_json::to_vec(&json!({"region":region,
        "teacher_fnv1a64":events::fingerprint(&fs::read(actor)?),
        "training_fnv1a64":events::fingerprint(&serde_json::to_vec(&decks)?),
        "splits":stats}))?,
    )?;
    Ok(())
}
