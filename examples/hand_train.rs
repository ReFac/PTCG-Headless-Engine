//! Fit and test the hidden-hand sampler, without policy gradients or test decks.
use cardlab::{
    neural::{
        hand::{HandAudit, HandNet, Lesson},
        Master, TurnGuard,
    },
    Catalog, Game, Phase,
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    io::{BufRead, BufReader},
    thread,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[allow(dead_code)]
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
mod events;
#[allow(dead_code)]
#[path = "master/replay.rs"]
mod replay;

const EPOCHS: usize = 4;
const TRAIN_SEED: u64 = 0xdec1_1611;
const SAMPLES: usize = 128;
const USAGE: &str = "hand_train teachers.jsonl output.json [en|zh-CN]";
const REGIONS: [&str; 2] = ["zh-CN", "en"];

fn selected_regions(args: &[String]) -> Result<&'static [&'static str]> {
    match args {
        [] => Ok(&REGIONS),
        [region] if region == "en" => Ok(&["en"]),
        [region] if region == "zh-CN" => Ok(&["zh-CN"]),
        _ => Err(USAGE.into()),
    }
}

fn evaluate(net: &HandNet, region: &str, c: &Catalog) -> Result<serde_json::Value> {
    let decks: Vec<_> = events::load(c, region, false)?
        .into_iter()
        .map(|(_, d)| d)
        .collect();
    let seed_start = 0xed50_0000_0000_0000u64 | (u64::from(region == "en") << 48);
    let mut audit = HandAudit::default();
    let mut turns = 0;
    let mut eligible = 0;
    let games = 2 * decks.len();
    for i in 0..games {
        let seed = seed_start + i as u64;
        let pair = [
            &decks[i % decks.len()],
            &decks[(i + 1 + 2 * (i / decks.len())) % decks.len()],
        ];
        let mut g = Game::new(c, pair, seed, replay::LIMIT)?;
        let mut guard = TurnGuard::default();
        let mut turn = 0;
        while g.outcome().is_none() {
            if g.turn() != turn && g.observe().phase == Phase::Main {
                turn = g.turn();
                turns += 1;
                let key = seed ^ (u64::from(turn) << 24) ^ 0x4f6e_6573;
                if audit.score_replay(net, &g, key, SAMPLES) {
                    eligible += 1;
                }
            }
            let index = Master::demonstrate(&g);
            g.step(guard.check(&g, index))?;
        }
        g.audit(pair)?;
        if g.outcome().unwrap().reason == cardlab::game::Reason::StepLimit {
            return Err("truncated registered match".into());
        }
    }
    if eligible == 0 {
        return Err("no test positions".into());
    }
    Ok(
        json!({"region":region,"games":games,"decks":decks.len(),"split":"siblings",
        "seed_start":seed_start.to_string(),"turns":turns,"scores":audit.summary()}),
    )
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [log, output, suffix @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let regions = selected_regions(suffix)?;
    let catalogs: Vec<_> = regions
        .iter()
        .map(|region| Catalog::standard(region, Default::default()))
        .collect::<std::result::Result<_, _>>()?;
    let allowed = regions
        .iter()
        .zip(&catalogs)
        .map(|(r, c)| Ok(events::training(c, r)?.into_iter().collect::<BTreeSet<_>>()))
        .collect::<Result<Vec<_>>>()?;
    let mut records = vec![];
    let mut seen = BTreeSet::new();
    let mut games = vec![0usize; regions.len()];
    for line in BufReader::new(fs::File::open(log)?).lines() {
        let row: replay::Replay = serde_json::from_str(&line?)?;
        if !REGIONS.contains(&row.region.as_str()) {
            return Err("invalid replay region".into());
        }
        let Some(region) = regions.iter().position(|&lang| row.region == lang) else {
            continue;
        };
        if row.source != "bot:registered-tactics"
            || row.decks.iter().any(|d| !allowed[region].contains(d))
            || !seen.insert(row.seed)
            || row.seats != [true, true]
        {
            return Err("requires both seats from verified tournament training lists".into());
        }
        games[region] += 1;
        records.push((region, row));
    }
    if games.contains(&0) {
        return Err("missing replays for a requested region".into());
    }
    let workers = thread::available_parallelism()?.get().min(6);
    let mut lessons = thread::scope(|s| {
        let mut tasks = vec![];
        let catalogs = &catalogs;
        for slice in records.chunks(records.len().div_ceil(workers)) {
            tasks.push(s.spawn(move || {
                let mut rows = vec![];
                for (idx, record) in slice {
                    let mut turn = 0;
                    record.play(&catalogs[*idx], |g, _| {
                        if g.turn() != turn && g.observe().phase == Phase::Main {
                            turn = g.turn();
                            if let Some(example) = Lesson::from_replay(g) {
                                rows.push(example)
                            }
                        }
                    })?;
                }
                Ok::<_, String>(rows)
            }));
        }
        let mut lessons = vec![];
        for task in tasks {
            lessons.extend(task.join().map_err(|_| "replay worker panicked")??);
        }
        Ok::<_, String>(lessons)
    })?;
    eprintln!("verified {} deals, {} hands", records.len(), lessons.len());
    let scope = suffix.first().map(String::as_str);
    let (net, nll) = HandNet::fit_region(&mut lessons, EPOCHS, TRAIN_SEED, scope)?;
    fs::write(output, serde_json::to_vec(&net)?)?;
    eprintln!("nll {nll:?}");
    let net: HandNet = serde_json::from_slice(&fs::read(output)?)?;
    net.validate()?;
    let mut eval = vec![];
    for (region, c) in regions.iter().zip(&catalogs) {
        eval.push(evaluate(&net, region, c)?);
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "train":{"regions":regions,"games":games,"training_seed":TRAIN_SEED,
              "hands":lessons.len(),"mean_train_nll":nll},
            "protocol":"First main decision per turn, partial retention evidence and at least one unknown hand slot. Revealed copies excluded. Average over eligible printing rows.",
            "samplers":["master heuristic","conditional hand network"],
            "teacher":"bot:registered-tactics", "samples_per_position":SAMPLES, "evaluation":eval
        }))?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_defaults_to_both_but_explicit_training_never_mixes_regions() {
        assert_eq!(selected_regions(&[]).unwrap(), REGIONS);
        for region in REGIONS {
            assert_eq!(selected_regions(&[region.into()]).unwrap(), [region]);
        }
        assert!(selected_regions(&["cn".into()]).is_err());
        assert!(selected_regions(&["en".into(), "zh-CN".into()]).is_err());
    }
}
