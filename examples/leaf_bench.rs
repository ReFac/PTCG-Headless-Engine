//! Paired end-to-end decision latency on frozen, registered training deals.
//! leaf_bench zh-CN|en N_POSITIONS SIMS [--response]
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{league::League, LeafMode, Master, TurnGuard},
    Catalog, Deck, Game,
};
use rand::{seq::SliceRandom, Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, error::Error, fs, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
pub mod data;
#[path = "league/events.rs"]
pub mod events;

const USAGE: &str = "leaf_bench zh-CN|en N_POSITIONS SIMS [--response]
--response compares the distilled controller at SIMS with response at SIMS and 8 * SIMS.";
const NAMES: [&str; 3] = ["legacy", "planning", "distilled"];

// Take exactly one uniform, non-forced decision per completed game. Both
// seats follow the common greedy policy, independent of any search outcome.
fn position<'a>(
    c: &'a Catalog,
    decks: [&Deck; 2],
    model: &Master,
    seed: u64,
) -> Result<Option<Game<'a>>> {
    let mut game = Game::new(c, decks, seed, data::LIMIT)?;
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xbb0e_4e72);
    let mut guard = TurnGuard::default();
    let mut sample = None;
    let mut seen = 0u32;
    while game.outcome().is_none() {
        if game.turn() > 0 && game.legal().len() > 1 {
            seen += 1;
            if rng.gen_range(0..seen) == 0 {
                sample = Some(game.clone());
            }
        }
        let action = guard.check(&game, model.policy(&game));
        game.step(action)?;
    }
    game.audit(decks)?;
    if game.outcome().unwrap().reason == Reason::StepLimit {
        return Ok(None);
    }
    Ok(sample)
}

#[derive(Serialize)]
struct Sample {
    training_indices: [usize; 2],
    deal_seed: String,
    search_seed: String,
    step: u32,
    turn: u32,
    choices: usize,
    decisions: [usize; 3],
    // All columns are in NAMES order regardless of measurement order.
    order: [[usize; 3]; 3],
    elapsed_ns: [[u64; 3]; 3],
}

fn orders(seed: u64) -> [[usize; 3]; 3] {
    let mut row = [0, 1, 2];
    row.shuffle(&mut ChaCha8Rng::seed_from_u64(seed ^ 0x7628_55ef));
    // Each mode goes first, second and last once at every decision.
    std::array::from_fn(|_| {
        row.rotate_left(1);
        row
    })
}

fn measure(
    model: &mut Master,
    response: Option<&Master>,
    game: &Game<'_>,
    ids: [usize; 2],
    seed: u64,
    sims: usize,
) -> Result<Sample> {
    let search = seed ^ 0x5ac9_2ab3_f35d_3164;
    let order = orders(seed);
    let choices = game.legal().len();
    let mut decisions = [0; 3];
    let mut elapsed_ns = [[0; 3]; 3];
    for (round, sequence) in order.iter().enumerate() {
        for &i in sequence {
            let (bot, budget) = match response {
                Some(_) if i == 0 => (&*model, sims),
                Some(new) => (new, if i == 1 { sims } else { 8 * sims }),
                None => {
                    model.set_leaf_mode(
                        [LeafMode::Legacy, LeafMode::Planning, LeafMode::Distilled][i],
                    )?;
                    (&*model, sims)
                }
            };
            let mut rng = ChaCha8Rng::seed_from_u64(search);
            let start = Instant::now();
            let pick = bot.choose_with_search(game, &mut rng, budget, true, false);
            elapsed_ns[round][i] = start.elapsed().as_nanos().try_into()?;
            if pick >= choices || (round != 0 && decisions[i] != pick) {
                return Err("illegal or non-repeatable search decision".into());
            }
            decisions[i] = pick;
        }
    }
    Ok(Sample {
        training_indices: ids,
        deal_seed: seed.to_string(),
        search_seed: search.to_string(),
        step: game.steps(),
        turn: game.turn(),
        choices,
        decisions,
        order,
        elapsed_ns,
    })
}

fn statistics(mut times: Vec<u64>) -> Value {
    times.sort_unstable();
    let n = times.len();
    let midpoint = (times[(n - 1) / 2] as f64 + times[n / 2] as f64) / 2.;
    json!({
        "calls": n,
        "mean_us": times.iter().map(|&v| v as f64).sum::<f64>() / n as f64 / 1000.,
        "median_us": midpoint / 1000.,
        "p95_us": times[(95 * n).div_ceil(100) - 1] as f64 / 1000.,
    })
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [region, positions, sims, flags @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let paired = match flags {
        [] => false,
        [flag] if flag == "--response" => true,
        _ => return Err(USAGE.into()),
    };
    let positions: usize = positions.parse()?;
    let sims: usize = sims.parse()?;
    if !matches!(region.as_str(), "zh-CN" | "en")
        || positions == 0
        || !(2..=256).contains(&sims)
        || (paired && sims > 128)
    {
        return Err(USAGE.into());
    }
    let catalog = Catalog::standard(region, Default::default())?;
    let decks = events::training(&catalog, region)?;
    let hash = events::fingerprint(&serde_json::to_vec(&decks)?);
    let root = std::env::var_os("PTCG_PLANNING_MODELS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| project_root().join("models/registered"));
    let files = [
        "transfer.bin".to_owned(),
        format!("planning-{region}.json"),
        format!("hand-{region}.json"),
        format!("leaf-{region}.json"),
    ];
    let paths = files.each_ref().map(|s| root.join(s));
    let net = League::load_for(&paths[1], region)?;
    if !net.has_planning() || net.registered.is_none_or(|r| r.training_fnv1a64 != hash) {
        return Err("expected a planning model for this training pool".into());
    }
    let mut hashes = BTreeMap::new();
    for (file, path) in files.iter().zip(&paths) {
        hashes.insert(file.clone(), events::fingerprint(&fs::read(path)?));
    }
    let mut model = Master::load_league(&catalog, &paths[0], &paths[1], &paths[2])?;
    model.install_leaf(&paths[3])?;
    let mut names = NAMES.map(str::to_string);
    let response = if paired {
        let file = format!("rival-{region}.json");
        let path = root.join(&file);
        let mut new = Master::load_league(&catalog, &paths[0], &paths[1], &paths[2])?;
        new.install_leaf(&paths[3])?;
        new.install_response(&path)?;
        model.set_leaf_mode(LeafMode::Distilled)?;
        hashes.insert(file, events::fingerprint(&fs::read(path)?));
        names = [
            format!("leaf-distilled@{sims}"),
            format!("response@{sims}"),
            format!("response@{}", 8 * sims),
        ];
        Some(new)
    } else {
        None
    };

    let mut samples = Vec::new();
    let mut skipped = 0;
    let base = 0xc600_0000_0000_0000 | (u64::from(region == "en") << 55);
    let mut warmed = false;
    for seed in base.. {
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x391b_70bd);
        let ids = std::array::from_fn(|_| rng.gen_range(0..decks.len()));
        let Some(game) = position(&catalog, ids.map(|i| &decks[i]), &model, seed)? else {
            skipped += 1;
            continue;
        };
        let sample = measure(&mut model, response.as_ref(), &game, ids, seed, sims)?;
        // Warm all paths on a separate deal, never included in the summary.
        if !warmed {
            warmed = true;
            continue;
        }
        samples.push(sample);
        if samples.len() == positions {
            break;
        }
    }
    let mut stats = BTreeMap::new();
    let mut disagreements = [[0usize; 3]; 3];
    for (i, name) in names.iter().enumerate() {
        let times = samples
            .iter()
            .flat_map(|s| s.elapsed_ns.map(|row| row[i]))
            .collect();
        stats.insert(name, statistics(times));
        for (j, count) in disagreements[i].iter_mut().enumerate() {
            *count = samples
                .iter()
                .filter(|s| s.decisions[i] != s.decisions[j])
                .count();
        }
    }
    let report = json!({
        "region":region, "positions":positions, "sims":sims,
        "search":if paired { "response" } else { "gumbel-long" },
        "training_fnv1a64":hash, "model_fnv1a64":hashes, "skipped_deals":skipped,
        "modes":names, "warmup_calls_per_mode":3, "stats":stats,
        "disagreements":disagreements, "samples":samples,
    });
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_takes_each_slot_once_per_position() {
        for seed in 0..64 {
            let rows = orders(seed);
            for i in 0..3 {
                let mut column = rows.map(|row| row[i]);
                column.sort_unstable();
                assert_eq!(column, [0, 1, 2]);
            }
        }
    }

    #[test]
    fn median_and_nearest_rank_tail_are_in_microseconds() {
        let stats = statistics((1..=20).rev().map(|v| v * 1000).collect());
        assert_eq!(
            stats,
            json!({"calls":20, "mean_us":10.5, "median_us":10.5, "p95_us":19.0})
        );
    }
}
