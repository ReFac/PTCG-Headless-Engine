use cardlab::{
    arena::{Arena, Inspect, PlayerOptions},
    policy::{batch, Policy},
    Catalog, Deck, Environment,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::Path,
    process::ExitCode,
};

fn default_limit() -> u32 {
    1024
}
fn default_policies() -> Box<[Policy; 2]> {
    Box::new([Policy::Greedy; 2])
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Pool,
    Coverage,
    Card {
        id: String,
    },
    Validate {
        deck: Deck,
    },
    Reset {
        decks: [Deck; 2],
        seed: u64,
        #[serde(default = "default_limit")]
        limit: u32,
    },
    LearnerReset {
        decks: [Deck; 2],
        learner: usize,
        opponent: Box<Policy>,
        seed: u64,
        #[serde(default = "default_limit")]
        limit: u32,
    },
    PlayerReset {
        decks: [Deck; 2],
        player: usize,
        opponent: Box<Policy>,
        seed: u64,
        #[serde(default = "default_limit")]
        limit: u32,
        #[serde(default)]
        options: PlayerOptions,
    },
    Clock {
        elapsed_ms: u64,
    },
    Concede,
    Inspect {
        target: Inspect,
    },
    Step {
        index: usize,
    },
    Observe,
    Batch {
        decks: [Deck; 2],
        seed: u64,
        games: u32,
        #[serde(default = "default_limit")]
        limit: u32,
        #[serde(default = "default_policies")]
        policies: Box<[Policy; 2]>,
    },
}
fn pool(c: &Catalog) -> Value {
    let cards: Vec<_> = c
        .cards
        .iter()
        .map(|card| {
            let raw = c.source(&card.id).unwrap();
            let mut record = json!(card);
            for key in ["regulation_mark", "subtypes", "stage", "types"] {
                record[key] = raw[key].clone();
            }
            record["ace"] = json!(card.ace());
            record["opening_role"] = json!(card.opening_role());
            if let Some(identity) = c.identity(&card.id) {
                record["canonical_id"] = identity["id"].clone();
                record["names"] = identity["names"].clone();
                record["first_known_release"] = identity["first_known_release"].clone();
                record["printings"] = raw["printings"].clone();
            }
            record
        })
        .collect();
    let mut stats = c.coverage();
    stats.as_object_mut().unwrap().remove("missing");
    stats["cards"] = Value::Array(cards);
    stats["env"] = json!(c.environment());
    stats
}
fn describe(c: &Catalog, id: &str) -> Result<Value, String> {
    let raw = c.source(id);
    if raw.is_none() && c.identity(id).is_none() {
        return Err(format!("unknown card {id}"));
    }
    Ok(
        json!({"source":raw,"compiled":c.lookup(id),"opening_role":c.lookup(id).map(|card|card.opening_role()),"excluded":c.exclusion(id),
              "canonical_id":c.canonical_id(id),"catalog":c.localized(id),"scope":c.scope()}),
    )
}
fn request<'a>(line: &str, c: &'a Catalog, game: &mut Option<Arena<'a>>) -> Result<Value, String> {
    match serde_json::from_str(line).map_err(|e| e.to_string())? {
        Request::Validate { deck } => {
            c.validate(&deck)?;
            return Ok(json!({"valid":true,"deck":c.normalize_deck(&deck)?}));
        }
        Request::Card { id } => return describe(c, &id),
        Request::Pool => return Ok(pool(c)),
        Request::Coverage => return Ok(c.coverage()),
        Request::Reset { decks, seed, limit } => {
            *game = Some(Arena::new(c, [&decks[0], &decks[1]], seed, limit, None)?)
        }
        Request::LearnerReset {
            decks,
            learner,
            opponent,
            seed,
            limit,
        } => {
            *game = Some(Arena::new(
                c,
                [&decks[0], &decks[1]],
                seed,
                limit,
                Some((learner, *opponent)),
            )?)
        }
        Request::PlayerReset {
            decks,
            player,
            opponent,
            seed,
            limit,
            options,
        } => {
            *game = Some(Arena::player(
                c,
                [&decks[0], &decks[1]],
                seed,
                limit,
                (player, *opponent),
                options,
            )?)
        }
        Request::Clock { elapsed_ms } => game.as_mut().ok_or("reset first")?.clock(elapsed_ms)?,
        Request::Inspect { target } => {
            return describe(c, game.as_ref().ok_or("reset first")?.inspect(target)?)
        }
        Request::Concede => game.as_mut().ok_or("reset first")?.concede()?,
        Request::Step { index } => game.as_mut().ok_or("reset first")?.step(index)?,
        Request::Observe => {}
        Request::Batch {
            decks,
            seed,
            games,
            limit,
            policies,
        } => {
            return Ok(json!(batch(
                c,
                [&decks[0], &decks[1]],
                *policies,
                seed,
                limit,
                games
            )?))
        }
    }
    Ok(game.as_ref().ok_or("reset first")?.observe())
}
fn serve(c: &Catalog) -> Result<(), String> {
    let mut game = None;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let reply = request(&line, c, &mut game).unwrap_or_else(|e| json!({"error":e}));
        writeln!(out, "{reply}")
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn deck(path: &str) -> Result<Deck, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn is_project_snapshot(path: &Path, region: &str) -> bool {
    let data = cardlab::library::project_root().join("data");
    if !data.join("catalog/manifest.json").is_file() {
        return false;
    }
    let legacy = data.join(format!("{region}.jsonl"));
    if legacy.is_file() {
        return matches!((path.canonicalize(), legacy.canonicalize()), (Ok(a), Ok(b)) if a == b);
    }
    // Regional aliases have no file to canonicalize after splitting the sets.
    // Match their parent too, so an external en.jsonl still selects raw mode.
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    path.file_name() == legacy.file_name()
        && matches!((parent.canonicalize(), data.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

const USAGE: &str = concat!(
    "PTCG Headless Engine\n",
    "Append [--env profile.json] [--as-of YYYY-MM-DD | --cards local.jsonl] to any command.\n",
    env!("CARGO_BIN_NAME"),
    " card <en|zh-CN> <id>\n",
    env!("CARGO_BIN_NAME"),
    " pool <en|zh-CN>\n",
    env!("CARGO_BIN_NAME"),
    " coverage <en|zh-CN>\n",
    env!("CARGO_BIN_NAME"),
    " check <region> <deck.json>\n",
    env!("CARGO_BIN_NAME"),
    " run <region> <a.json> <b.json> [games=100] [seed=42] [greedy|random] [greedy|random]\n",
    env!("CARGO_BIN_NAME"),
    " serve <region>  (JSONL via stdin/stdout)"
);
fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" {
        println!("{USAGE}");
        return Ok(());
    }
    let mut env = Environment::default();
    let mut path = None;
    let mut date = None;
    let mut custom_env = false;
    while args.len() >= 4 {
        let n = args.len();
        match args[n - 2].as_str() {
            "--env" if !custom_env => {
                env = serde_json::from_str(
                    &std::fs::read_to_string(&args[n - 1]).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
                custom_env = true;
            }
            "--as-of" if date.is_none() => date = Some(args[n - 1].clone()),
            "--cards" if path.is_none() => path = Some(args[n - 1].clone()),
            _ => break,
        }
        args.truncate(n - 2)
    }
    let region = cardlab::library::region_name(args.get(1).ok_or(USAGE)?)?;
    if let Some(r) = &env.region {
        if cardlab::library::region_name(r)? != region {
            return Err("scenario region mismatch".into());
        }
    }
    if let Some(date) = date {
        if env.as_of.as_ref().is_some_and(|d| d != &date) {
            return Err("conflicting as_of dates".into());
        }
        env.as_of = Some(date);
    }
    let c = if let Some(file) = path.filter(|p| !is_project_snapshot(Path::new(p), region)) {
        let raw = Catalog::load_with_environment(file, env)?;
        raw.verify_snapshot_region(region)?;
        raw
    } else {
        Catalog::standard(region, env)?
    };
    match args[0].as_str() {
        "card" if args.len() == 3 => println!("{}", describe(&c, &args[2])?),
        "coverage" if args.len() == 2 => println!("{}", c.coverage()),
        "pool" if args.len() == 2 => println!("{}", pool(&c)),
        "serve" if args.len() == 2 => return serve(&c),
        "check" if args.len() == 3 => {
            c.validate(&deck(&args[2])?)?;
            println!("{}", json!({"valid":true}))
        }
        "run" if (4..=8).contains(&args.len()) => {
            let games = args
                .get(4)
                .map_or(Ok(100), |s| s.parse())
                .map_err(|_| "invalid games")?;
            let seed = args
                .get(5)
                .map_or(Ok(42), |s| s.parse())
                .map_err(|_| "invalid seed")?;
            let bot = |i: usize| {
                args.get(i)
                    .map_or(Ok(Policy::Greedy), |s| s.parse::<Policy>())
            };
            let summary = batch(
                &c,
                [&deck(&args[2])?, &deck(&args[3])?],
                [bot(6)?, bot(7)?],
                seed,
                default_limit(),
                games,
            )?;
            println!("{}", json!(summary))
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
