//! Emit one row per turn at the same boundary as four-turn search.
//! Never mix sibling/evaluation decks into distillation or its validation.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{LeafMode, Master, TurnGuard},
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

struct Deal {
    seed: u64,
    ids: [usize; 2],
}
struct Sample {
    data: Vec<f32>,
    rows: usize,
    guard: usize,
    truncated: bool,
}
fn play(
    c: &Catalog,
    decks: &[Deck],
    bot: &Master,
    deal: &Deal,
) -> std::result::Result<Sample, String> {
    let lists = deal.ids.map(|i| &decks[i]);
    let mut g = Game::new(c, lists, deal.seed, data::LIMIT)?;
    let mut guard = TurnGuard::default();
    let mut last_turn = 0;
    let mut rows = vec![];
    // Include positions reached by the fast rollout policy, alternating
    // which side pilots it. Labels are always the planning teacher's.
    let style = deal.seed % 4;
    while g.outcome().is_none() {
        if g.turn() != last_turn {
            rows.push((g.actor(), bot.leaf_value(&g), bot.leaf_inputs(&g)));
            last_turn = g.turn();
        }
        let i = if g.legal().len() == 1 {
            0
        } else if style >= 2 && g.actor() == (style as usize & 1) {
            Master::demonstrate(&g)
        } else {
            bot.policy(&g)
        };
        g.step(guard.check(&g, i))?;
    }
    g.audit(lists)?;
    let result = g.outcome().unwrap();
    let truncated = result.reason == Reason::StepLimit;
    if truncated {
        rows.clear();
    }
    let n = rows.len();
    let mut data = Vec::with_capacity(n * (2 + cardlab::neural::leaf::INPUTS));
    for (actor, teacher, x) in rows {
        data.extend_from_slice(&[f32::from(result.reward()[actor]), teacher]);
        data.extend_from_slice(&x);
    }
    Ok(Sample {
        data,
        rows: n,
        guard: guard.interventions,
        truncated,
    })
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [region, train, valid, out] = args.as_slice() else {
        return Err("leaf_samples zh-CN|en TRAIN_GAMES VALIDATION_GAMES NEW_OUTPUT".into());
    };
    // --verify regenerates only the validation games, then checks the
    // deployed evaluator on every turn against the exported PyTorch output.
    let verify = train == "--verify";
    let counts = [
        if verify { 1 } else { train.parse::<u32>()? },
        valid.parse::<u32>()?,
    ];
    if counts.contains(&0) {
        return Err("both splits required".into());
    }
    let root = project_root().join("models/registered");
    let c = Catalog::standard(region, Default::default())?;
    let decks = events::training(&c, region)?;
    let actor = root.join(format!("planning-{region}.json"));
    let mut net = Master::load_league(
        &c,
        &root.join("transfer.bin"),
        &actor,
        &root.join(format!("hand-{region}.json")),
    )?;
    let mut split: Vec<_> = (0..decks.len()).collect();
    let prefix = 0xc700_0000_0000_0000 | (u64::from(region == "en") << 55);
    split.shuffle(&mut ChaCha8Rng::seed_from_u64(prefix));
    let (valid, train) = split.split_at(decks.len().div_ceil(8));
    let mut expected = vec![];
    let mut checked = 0;
    let mut error = 0f32;
    let mut file = if verify {
        let dir = std::path::Path::new(out);
        net.install_leaf(&dir.join(format!("models/leaf-{region}.json")))?;
        net.set_leaf_mode(LeafMode::Distilled)?;
        expected = fs::read(dir.join(format!("pred-{region}.bin")))?;
        None
    } else {
        net.set_leaf_mode(LeafMode::Planning)?;
        Some(BufWriter::new(fs::File::create_new(out)?))
    };
    let workers = thread::available_parallelism()?.get().min(26);
    let mut stats = vec![];
    for (part, (pool, n)) in [train, valid].into_iter().zip(counts).enumerate() {
        if verify && part == 0 {
            continue;
        }
        let seed = prefix | ((part as u64) << 48);
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x8fe1);
        let mut total = 0;
        let mut skipped = 0;
        let mut guard = 0;
        let mut rows = Vec::new();
        for first in (0..n).step_by(512) {
            let batch: Vec<_> = (first..first.saturating_add(512).min(n))
                .map(|i| {
                    let ids = [
                        pool[i as usize % pool.len()],
                        *pool.choose(&mut rng).unwrap(),
                    ];
                    Deal {
                        seed: seed + u64::from(i),
                        ids,
                    }
                })
                .collect();
            let games = thread::scope(|s| {
                let workers: Vec<_> = batch
                    .chunks(batch.len().div_ceil(workers))
                    .map(|chunk| {
                        s.spawn(|| {
                            chunk
                                .iter()
                                .map(|d| play(&c, &decks, &net, d))
                                .collect::<std::result::Result<Vec<_>, _>>()
                        })
                    })
                    .collect();
                workers
                    .into_iter()
                    .map(|h| h.join().expect("rollout thread"))
                    .collect::<std::result::Result<Vec<_>, _>>()
            })?;
            for g in games.into_iter().flatten() {
                total += g.rows;
                skipped += usize::from(g.truncated);
                guard += g.guard;
                rows.push(g.rows);
                if let Some(f) = &mut file {
                    for x in g.data {
                        f.write_all(&x.to_le_bytes())?;
                    }
                } else {
                    for row in g
                        .data
                        .as_chunks::<{ 2 + cardlab::neural::leaf::INPUTS }>()
                        .0
                    {
                        let v = f32::from_le_bytes(
                            expected
                                .get(checked * 4..checked * 4 + 4)
                                .ok_or("missing predictions")?
                                .try_into()?,
                        );
                        let delta = (v - row[1]).abs();
                        if !delta.is_finite() || delta > 0.00005 {
                            return Err("Rust/PyTorch leaf mismatch".into());
                        }
                        error = error.max(delta);
                        checked += 1;
                    }
                }
            }
        }
        stats.push(
            json!({"training_indices":pool,"games":n,"seed":seed.to_string(),
            "turns_per_game":rows,"samples":total,"guard":guard,"skipped":skipped}),
        );
        eprintln!("{region} split {part} {n} games {total} samples {skipped} skipped");
    }
    if let Some(mut f) = file {
        f.flush()?;
    } else {
        if checked == 0 || expected.len() != checked * 4 {
            return Err("incorrect prediction count".into());
        }
        println!(
            "{}",
            json!({"region":region,"checked":checked,"max_error":error})
        );
        return Ok(());
    }
    println!(
        "{}",
        json!({"region": region,"teacher_fnv1a64":events::fingerprint(&fs::read(actor)?),
        "training_fnv1a64":events::fingerprint(&serde_json::to_vec(&decks)?),"splits":stats})
    );
    Ok(())
}
