//! Record validated demonstrations and distil a bilingual, open-list student.
use cardlab::{
    library::project_root,
    neural::{Master, Model},
    Catalog, Deck,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use std::{
    error::Error,
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
    thread,
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
pub mod events;
#[path = "master/exam.rs"]
mod exam;
#[path = "master/mix.rs"]
mod mix;
#[path = "master/pool.rs"]
mod pool;
#[path = "master/record.rs"]
mod record;
#[path = "league/regional.rs"]
mod regional;
#[path = "master/replay.rs"]
mod replay;
#[path = "master/train.rs"]
mod train;
use replay::Replay;
const REGIONS: [&str; 2] = ["zh-CN", "en"];

fn store(out: &mut impl Write, r: &Replay) -> Result<()> {
    serde_json::to_writer(&mut *out, r)?;
    writeln!(out)?;
    Ok(())
}
fn teachers(c: &Catalog, m: &Model, n: usize, sims: usize) -> Result<Vec<Replay>> {
    let decks = events::training(c, "zh-CN")?;
    if n == 0 || sims == 0 {
        return Err("check teacher, game count and budget".into());
    }
    let workers = thread::available_parallelism()?.get().min(n);
    let mut rows = thread::scope(|scope| {
        let mut threads = vec![];
        for worker in 0..workers {
            let ds = &decks;
            threads.push(scope.spawn(move || {
                let mut rows = vec![];
                for i in (worker..n).step_by(workers) {
                    let seed = 0xc281_0000_0000_0000 + i as u64;
                    let mut deal = ChaCha8Rng::seed_from_u64(seed ^ 0x1a2b);
                    let a = deal.gen_range(0..ds.len());
                    let b = if i % 3 == 0 {
                        a
                    } else {
                        deal.gen_range(0..ds.len())
                    };
                    let mut rng = [1, 2].map(|v| ChaCha8Rng::seed_from_u64(seed ^ (v * 0xeac3)));
                    let r = Replay::record(
                        format!("bot:neural-v1-{sims}"),
                        "zh-CN".into(),
                        [ds[a].clone(), ds[b].clone()],
                        seed,
                        [true; 2],
                        c,
                        |g| m.choose(g, &mut rng[g.actor()], sims),
                    )?;
                    rows.push((i, r));
                }
                Ok::<_, String>(rows)
            }));
        }
        let mut rows = vec![];
        for t in threads {
            rows.extend(t.join().map_err(|_| "teacher thread panicked")??);
        }
        Ok::<_, String>(rows)
    })?;
    rows.sort_by_key(|r| r.0);
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Annotated {
    source: String,
    region: String,
    decks: [Deck; 2],
    seed: u64,
    seats: [bool; 2],
    actions: Vec<serde_json::Value>,
}
fn annotated(file: &str, c: &Catalog) -> Result<Replay> {
    annotate(serde_json::from_slice(&fs::read(file)?)?, c)
}
fn annotate(a: Annotated, c: &Catalog) -> Result<Replay> {
    let r = Replay::record(a.source, a.region, a.decks, a.seed, a.seats, c, |g| {
        a.actions
            .get(g.steps() as usize)
            .and_then(|act| {
                g.legal()
                    .iter()
                    .position(|x| serde_json::to_value(x).as_ref().ok() == Some(act))
            })
            .unwrap_or(usize::MAX)
    })?;
    if r.actions.len() != a.actions.len() {
        return Err("extra actions after game".into());
    }
    Ok(r)
}
// Replay once from the beginning, including non-teacher seats. Emit only the
// acting player's information; diagnostics use RNGs independent of the deal.
fn inspect(row: &Replay, c: &Catalog, step: u32, m: &Master) -> Result<serde_json::Value> {
    use serde_json::json;
    let path = project_root().join("models/hand.json");
    let fallback = if m.hand_network().is_none() && path.try_exists()? {
        let net: cardlab::neural::hand::HandNet = serde_json::from_slice(&fs::read(path)?)?;
        net.validate()?;
        Some(net)
    } else {
        None
    };
    let net = m.hand_network().or(fallback.as_ref());
    let mut output = None;
    row.play(c, |g, label| {
        if g.steps() != step {
            return;
        }
        let o = g.observe();
        let plan = cardlab::neural::DeckPlan::for_actor(g);
        let mut rng = ChaCha8Rng::seed_from_u64(34);
        let describe = |xs: Vec<cardlab::game::HandEstimate>| {
            xs.into_iter()
                .map(|x| {
                    let card = &c.cards[x.card];
                    json!({
                        "card": card.id, "name": card.name, "confirmed": x.confirmed,
                        "probability": x.probability, "expected": x.expected
                    })
                })
                .collect::<Vec<_>>()
        };
        let hand = g.estimate_hand(&mut rng, 1024).map(describe);
        let learned = net.and_then(|n| n.estimate_hand(g)).map(describe);
        let list = plan
            .ids()
            .chunk_by(|a, b| a == b)
            .map(|ids| {
                let id = ids[0];
                json!({
                    "card": c.cards[id].id, "name": c.cards[id].name,
                    "copies": ids.len(), "priority": plan.priority(id)
                })
            })
            .collect::<Vec<_>>();
        let k = m.choose(g, &mut ChaCha8Rng::seed_from_u64(12), 192);
        output = Some(json!({
            "turn": o.turn, "actor": o.actor, "own_deck": list,
            "hand_model_region": net.and_then(|n| n.region()),
            "matchup":m.describe_matchup(g),
            "hand": o.hand.iter().map(|&id| &c.cards[id].id).collect::<Vec<_>>(),
            "remembered_prizes": g.remembered_prizes().iter().map(|&id| &c.cards[id].id).collect::<Vec<_>>(),
            "proven_win": g.proven_win(64).map(|i| &o.actions[i]),
            "opponent_estimate": hand, "neural_opponent_estimate": learned,
            "teacher": o.actions[label],
            "policy": o.actions[m.policy(g)], "search": o.actions[k], "sims": 192
        }));
    })?;
    output.ok_or_else(|| "select a teacher step within this game".into())
}
// Only a registered_base run with these exact training splits may supply
// the cross-play policy or the transfer head for further distillation.
fn registered_path(catalogs: [&Catalog; 2]) -> Result<std::path::PathBuf> {
    let dir = std::env::var_os("PTCG_REGISTERED_MODELS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| project_root().join("models/registered"));
    let path = dir.join("transfer.bin");
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("base.json"))?)?;
    if manifest["teacher"] != "bot:registered-tactics"
        || manifest["parent_fnv1a64"]
            != events::fingerprint(&fs::read(project_root().join("models/neural.json"))?)
        || manifest["transfer_fnv1a64"] != events::fingerprint(&fs::read(&path)?)
    {
        return Err("expected matching registered_base weights and manifest".into());
    }
    for (i, region) in REGIONS.into_iter().enumerate() {
        let decks = events::training(catalogs[i], region)?;
        let entry = &manifest["regions"][i];
        if entry["region"] != region
            || entry["training_fnv1a64"] != events::fingerprint(&serde_json::to_vec(&decks)?)
        {
            return Err(format!("registered_base training split changed for {region}").into());
        }
    }
    Ok(path)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    const USAGE:&str="master registered REGION | teacher GAMES SIMS | mix registered ROUNDS
master init PATH | train LOG EPOCHS MODEL | adapt LOG EPOCHS MODEL
master import REGION TRACE SEAT | annotate REGION FILE | inspect LOG ROW STEP MODEL
Single-card diagnostics only: master exam MODEL ROUND | pool-duel MODEL [--raw]
Training checks both seats against the tournament training split. Adapt continues the registered transfer head.";
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    let a = |i: usize| args.get(i).map(String::as_str).ok_or(USAGE);
    let zh = Catalog::standard(REGIONS[0], Default::default())?;
    let en = Catalog::standard(REGIONS[1], Default::default())?;
    let catalogs = [&zh, &en];
    let teacher = || -> Result<Model> {
        let root = project_root();
        let v1 = Model::load(root.join("models/neural.json"))?;
        if v1.signature != data::training(&root, &zh)?.1 {
            return Err("unexpected v1 training split".into());
        }
        Ok(v1)
    };
    let initial = || -> Result<Master> { Ok(Master::bootstrap(&teacher()?, &zh, &catalogs)?) };
    let region = |s: &str| {
        REGIONS
            .iter()
            .position(|&r| r == s)
            .map(|i| catalogs[i])
            .ok_or("unknown region")
    };
    let mut out = BufWriter::new(std::io::stdout().lock());
    match a(0)? {
        "registered" if args.len() == 2 => {
            let decks = events::training(region(a(1)?)?, a(1)?)?;
            serde_json::to_writer(&mut out, &decks)?;
        }
        "mix" if args.len() == 3 && a(1)? == "registered" => {
            let path = registered_path(catalogs)?;
            let rounds = a(2)?.parse()?;
            for (region, c) in REGIONS.into_iter().zip(catalogs) {
                for row in mix::generate(c, region, &path, rounds)? {
                    store(&mut out, &row)?;
                }
                out.flush()?;
            }
        }
        "pool-duel" => {
            eprintln!("Single-card diagnostic only. No training samples are exported.");
            let v1 = teacher()?;
            let mut results = vec![];
            for (region, c) in REGIONS.into_iter().zip(catalogs) {
                results.push(exam::duels(
                    c,
                    region,
                    Path::new(a(1)?),
                    &v1,
                    args.get(2).is_none_or(|s| s != "--raw"),
                )?);
            }
            serde_json::to_writer(&mut out, &results)?;
        }
        "exam" => {
            eprintln!("Single-card diagnostic only. No training samples are exported.");
            let v1 = teacher()?;
            let mut results = vec![];
            for (region, c) in REGIONS.into_iter().zip(catalogs) {
                results.push(exam::compare(
                    c,
                    region,
                    Path::new(a(1)?),
                    a(2)?.parse()?,
                    &v1,
                )?);
            }
            serde_json::to_writer_pretty(&mut out, &results)?;
        }
        "inspect" => {
            let line: usize = a(2)?.parse()?;
            let raw = BufReader::new(fs::File::open(a(1)?)?)
                .lines()
                .nth(line)
                .ok_or("invalid row index")??;
            let row: Replay = serde_json::from_str(&raw)?;
            let c = region(&row.region)?;
            let path = Path::new(a(4)?);
            let m = if path.extension().is_some_and(|ext| ext == "json") {
                regional::load(c, &row.region, path, "candidate")?.0
            } else {
                Master::load(path, c)?
            };
            serde_json::to_writer_pretty(&mut out, &inspect(&row, c, a(3)?.parse()?, &m)?)?;
        }
        "init" => initial()?.save(Path::new(a(1)?))?,
        "adapt" => {
            let path = registered_path(catalogs)?;
            let output = Path::new(a(3)?);
            if output.try_exists()? {
                let resolved = output.canonicalize()?;
                if resolved == path.canonicalize()?
                    || resolved == Path::new(a(1)?).canonicalize()?
                {
                    return Err("use a separate path for transfer output".into());
                }
            }
            let learner = Master::load_transfer(&path, &zh)?;
            train::train(
                catalogs,
                Master::load_transfer(&path, &zh)?,
                learner,
                a(1)?,
                a(2)?.parse()?,
                output,
                &mut out,
            )?;
        }
        "train" => train::train(
            catalogs,
            initial()?,
            initial()?,
            a(1)?,
            a(2)?.parse()?,
            Path::new(a(3)?),
            &mut out,
        )?,
        "teacher" => {
            for row in teachers(&zh, &teacher()?, a(1)?.parse()?, a(2)?.parse()?)? {
                store(&mut out, &row)?;
            }
        }
        "import" => {
            let seats = match a(3)? {
                "0" => [true, false],
                "1" => [false, true],
                "both" => [true; 2],
                _ => return Err("seat 0, 1 or both".into()),
            };
            store(
                &mut out,
                &replay::import(Path::new(a(2)?), "bot:trace".into(), seats, region(a(1)?)?)?,
            )?;
        }
        "annotate" => store(&mut out, &annotated(a(2)?, region(a(1)?)?)?)?,
        _ => return Err(USAGE.into()),
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardlab::Game;

    #[test]
    fn annotated_actions_must_match_the_original_deal_and_end() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let decks = ["en-fire", "en-water"].map(|stem| {
            serde_json::from_slice(
                &fs::read(project_root().join(format!("decks/{stem}.json"))).unwrap(),
            )
            .unwrap()
        });
        let mut game = Game::new(&c, decks.each_ref(), 10001, data::LIMIT).unwrap();
        let mut actions = Vec::new();
        while game.outcome().is_none() {
            let index = Master::demonstrate(&game);
            actions.push(serde_json::to_value(&game.legal()[index]).unwrap());
            game.step(index).unwrap();
        }
        let input = |actions| Annotated {
            source: "bot:fixture".into(),
            region: "en".into(),
            decks: decks.clone(),
            seed: 10001,
            seats: [true, false],
            actions,
        };
        let verified = annotate(input(actions.clone()), &c).unwrap();
        verified.play(&c, |g, _| assert_eq!(g.actor(), 0)).unwrap();
        actions.push(serde_json::Value::Null);
        assert!(annotate(input(actions.clone()), &c).is_err());
        actions.swap_remove(0);
        assert!(annotate(input(actions), &c).is_err());
    }
}
