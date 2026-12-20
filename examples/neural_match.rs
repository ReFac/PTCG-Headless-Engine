//! Bot-only games with public decklists. Example from the project root:
//! cargo run --release --example neural_match -- decks/fuzhou/05.json decks/fuzhou/08.json 100 42 trained 128 models/neural.json --paired
//! cargo run --release --example neural_match -- --master en decks/en-fire.json decks/en-water.json 2 42 greedy 0 --paired
//! cargo run --release --example neural_match -- --regional en decks/en-fire.json decks/en-water.json 2 42 league 32 --paired
//! --paired counts both games, swaps policies on each deal, and drops an
//! entire pair from scoring on timeout or truncation. sims=0 skips search.
use cardlab::{
    game::Reason,
    library::{project_root, region_name},
    neural::{LeafMode, Master, Model},
    policy::Policy,
    Catalog, Deck, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const USAGE: &str = "neural_match [--master|--transfer|--league|--regional|--experts|--planning|--plan-puct|--plan-gumbel|--plan-short|--leaf-planning|--leaf-distilled|--response zh-CN|en] <deck0.json> <deck1.json> [games=1] [seed=42] [opponent=trained] [sims=128] [model] [--opponent-sims N] [--paired]
Default: zh-CN, models/neural.json. --master selects models/master.bin. --transfer selects models/transfer.bin. --league selects models/league.json with transfer.bin and hand.json. Both decks must match the region.
--regional selects models/league-REGION.json and models/hand-REGION.json with transfer.bin.
--experts selects models/registered/event-REGION.json with tournament-only inference.
--planning selects models/registered/planning-REGION.json with Gumbel and a next-turn horizon.
--plan-puct uses the same checkpoint with the legacy PUCT search and horizon.
--plan-gumbel keeps the legacy horizon. --plan-short uses PUCT and the next-turn horizon.
--leaf-planning and --leaf-distilled use the same long Gumbel search as --plan-gumbel.
The first evaluates leaves with the planning network. The second loads leaf-REGION.json next to the checkpoint.
--response uses deterministic paired search with leaf-REGION.json and rival-REGION.json.
--opponent-sims overrides the second policy budget. Both use sims by default.
PTCG_PLANNING_MODELS overrides the default planning model directory.
For an archived registration, use event:RANK in either deck position (Fuzhou qualifier or Las Vegas Masters, rank > 32).
Opponents: trained, zero, greedy, random, neural[:path.json], master[:path.bin], transfer[:path.bin], league[:path.json], regional[:path.json], experts[:path.json], planning[:path.json], plan-puct[:path.json], plan-gumbel[:path.json], plan-short[:path.json], leaf-planning[:path.json], leaf-distilled[:path.json], response[:path.json].
Omitting the opponent path reuses a matching first model or loads the other model's default.
Use 0..256 simulations, or 0..1024 for response and leaf-distilled. 0 disables search.
--paired requires an even total game count.";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[allow(dead_code)]
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
pub mod events;
#[path = "league/regional.rs"]
mod regional;

enum Bot {
    Network(Model),
    Master(Master),
    Planning(Master, bool, bool),
    Baseline(Policy),
}

const ACTORS: [&str; 12] = [
    "master",
    "transfer",
    "league",
    "regional",
    "experts",
    "planning",
    "plan-puct",
    "plan-gumbel",
    "plan-short",
    "leaf-planning",
    "leaf-distilled",
    "response",
];

fn planning_search(name: &str) -> Option<(bool, bool)> {
    match name {
        "planning" => Some((true, true)),
        "plan-puct" => Some((false, false)),
        "plan-short" => Some((false, true)),
        "plan-gumbel" | "leaf-planning" | "leaf-distilled" | "response" => Some((true, false)),
        _ => None,
    }
}

fn default_model(name: &str, region: &str) -> PathBuf {
    let root = project_root().join("models");
    match name {
        _ if planning_search(name).is_some() => std::env::var_os("PTCG_PLANNING_MODELS")
            .map_or_else(|| root.join("registered"), PathBuf::from)
            .join(format!("planning-{region}.json")),
        "experts" => root.join(format!("registered/event-{region}.json")),
        "regional" => root.join(format!("league-{region}.json")),
        "league" => root.join("league.json"),
        "transfer" => root.join("transfer.bin"),
        "master" => root.join("master.bin"),
        _ => root.join("neural.json"),
    }
}

fn checkpoint(c: &Catalog, region: &str, name: &str, path: &Path) -> Result<Bot> {
    let search = planning_search(name);
    let bot = match name {
        _ if search.is_some() || matches!(name, "league" | "regional" | "experts") => {
            let (mut model, _) = regional::load(
                c,
                region,
                path,
                if search.is_some() { "experts" } else { name },
            )
            .map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(if let Some((gumbel, next)) = search {
                if !model.has_planning() {
                    return Err("expected a planning checkpoint".into());
                }
                match name {
                    "leaf-planning" => model.set_leaf_mode(LeafMode::Planning)?,
                    "leaf-distilled" | "response" => {
                        let leaf = path.with_file_name(format!("leaf-{region}.json"));
                        model.install_leaf(&leaf)?;
                        if name == "response" {
                            model.install_response(
                                &path.with_file_name(format!("rival-{region}.json")),
                            )?;
                        } else {
                            model.set_leaf_mode(LeafMode::Distilled)?;
                        }
                    }
                    _ => {}
                }
                Bot::Planning(model, gumbel, next)
            } else {
                Bot::Master(model)
            })
        }
        "master" => Master::load(path, c).map(Bot::Master),
        "transfer" => Master::load_transfer(path, c).map(Bot::Master),
        _ => Model::load(path).map(Bot::Network),
    };
    bot.map_err(|e| format!("{}: {e}", path.display()).into())
}

fn play(
    g: &mut Game<'_>,
    c: &Catalog,
    bots: [&Bot; 2],
    seed: u64,
    seat: usize,
    sims: [usize; 2],
    budget: Duration,
) -> Result<()> {
    // Randomness follows the policies across paired seats, separate from the deal.
    let mut rng = [0x1276_d546_f190_22c8, 0x2562_85e7_e16f_413c]
        .map(|mask| ChaCha8Rng::seed_from_u64(seed ^ mask));
    let mut guard = bots
        .iter()
        .any(|b| matches!(b, Bot::Master(_) | Bot::Planning(..)))
        .then(cardlab::neural::TurnGuard::default);
    let mut turn = 0;
    let mut spent = [Duration::ZERO; 2];
    while g.outcome().is_none() {
        if turn != g.turn() {
            turn = g.turn();
            spent = [Duration::ZERO; 2];
        }
        let p = g.actor() ^ seat;
        if spent[p] >= budget {
            g.timeout_ai_turn()?;
            continue;
        }
        let now = Instant::now();
        let index = match bots[p] {
            Bot::Network(m) => m.choose(g, &mut rng[p], sims[p]),
            Bot::Master(m) => m.choose(g, &mut rng[p], sims[p]),
            Bot::Planning(m, gumbel, next) => {
                m.choose_with_search(g, &mut rng[p], sims[p], *gumbel, *next)
            }
            Bot::Baseline(b) => b.choose(c, &g.observe(), &mut rng[p]),
        };
        let index = guard.as_mut().map_or(index, |s| s.check(g, index));
        spent[p] += now.elapsed();
        if spent[p] >= budget {
            g.timeout_ai_turn()?;
        } else {
            g.step(index)?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    let selector = args.iter().enumerate().find_map(|(i, arg)| {
        let name = arg.strip_prefix("--")?;
        ACTORS.iter().find(|&&x| x == name).map(|&x| (i, x))
    });
    let (region, primary) = if let Some((i, name)) = selector {
        let region = region_name(args.get(i + 1).ok_or(USAGE)?)?;
        args.drain(i..i + 2);
        (region, name)
    } else {
        ("zh-CN", "neural")
    };
    let other_budget = if let Some(i) = args.iter().position(|a| a == "--opponent-sims") {
        let n = args.get(i + 1).ok_or(USAGE)?.parse::<usize>()?;
        args.drain(i..i + 2);
        Some(n)
    } else {
        None
    };
    let paired = args.last().is_some_and(|s| s == "--paired");
    if paired {
        args.pop();
    }
    if !(2..=7).contains(&args.len()) {
        return Err(USAGE.into());
    }
    let games = args.get(2).map_or(Ok(1), |s| s.parse::<u32>())?;
    let seed = args.get(3).map_or(Ok(42), |s| s.parse::<u64>())?;
    let opponent = args.get(4).map_or("trained", String::as_str);
    let sims = args.get(5).map_or(Ok(128), |s| s.parse::<usize>())?;
    let opponent_sims = other_budget.unwrap_or(sims);
    let model = args
        .get(6)
        .map_or_else(|| default_model(primary, region), PathBuf::from);
    let group = if paired { 2 } else { 1 };
    let max_sims = |name: &str| match name.split(':').next() {
        Some("response" | "leaf-distilled") => 1024,
        _ => 256,
    };
    if games == 0
        || games % group != 0
        || sims > max_sims(primary)
        || opponent_sims > max_sims(opponent)
    {
        return Err(USAGE.into());
    }
    let budget = Duration::from_millis(
        std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?,
    );
    let c = Catalog::standard(region, Default::default())?;
    let read = |name: &str| -> Result<Deck> {
        if let Some(value) = name.strip_prefix("event:") {
            let rank = value.parse::<usize>()?;
            return events::archive(region)?
                .1
                .into_iter()
                .find(|r| r.rank == rank)
                .map(|r| r.deck)
                .ok_or_else(|| format!("no published {region} event list at {rank}").into());
        }
        Ok(serde_json::from_slice(&fs::read(name)?)?)
    };
    let decks = [read(&args[0])?, read(&args[1])?];
    let deal = Game::prepare(&c, decks.each_ref(), 1024)?;
    let first = checkpoint(&c, region, primary, &model)?;
    let second;
    let other = if opponent == primary {
        &first
    } else {
        let (name, path) = opponent
            .split_once(':')
            .map_or((opponent, None), |(n, p)| (n, Some(p)));
        second = if name == "neural" || ACTORS.contains(&name) {
            let path = path.map_or_else(|| default_model(name, region), PathBuf::from);
            checkpoint(&c, region, name, &path)?
        } else {
            Bot::Baseline(opponent.parse()?)
        };
        &second
    };
    let (mut wins, mut draws, mut losses) = (0u32, 0u32, 0u32);
    let (mut steps, mut truncated, mut timeouts) = (0u64, 0u32, [0u64; 2]);
    for i in 0..games / group {
        let s = seed.wrapping_add(u64::from(i));
        let mut rewards = [0; 2];
        let scores = &mut rewards[..group as usize];
        let mut valid = true;
        for (seat, r) in scores.iter_mut().enumerate() {
            let mut g = deal(s);
            play(
                &mut g,
                &c,
                [&first, other],
                s,
                seat,
                [sims, opponent_sims],
                budget,
            )?;
            let out = g.outcome().unwrap();
            steps += u64::from(g.steps());
            truncated += u32::from(out.reason == Reason::StepLimit);
            for (j, n) in g.ai_timeouts().into_iter().enumerate() {
                timeouts[seat ^ j] += u64::from(n);
            }
            valid &= g.ai_timeouts() == [0, 0]
                && matches!(
                    out.reason,
                    Reason::Prizes
                        | Reason::DeckOut
                        | Reason::EmptyField
                        | Reason::VictorySymbol
                        | Reason::Simultaneous
                );
            *r = out.reward()[seat];
        }
        if valid {
            for &r in scores.iter() {
                match r {
                    1 => wins += 1,
                    -1 => losses += 1,
                    _ => draws += 1,
                }
            }
        }
    }
    let valid = wins + draws + losses;
    let unembedded = [&first, other].map(|bot| match bot {
        Bot::Master(m) | Bot::Planning(m, ..) => m
            .unembedded_indices()
            .map(|i| &c.cards[i].id)
            .collect::<Vec<_>>(),
        _ => vec![],
    });
    let report = json!({
        "master_unembedded_catalog_ids_by_policy":unembedded,
        "region":region,"open_decklists":true,"decks":args[..2],"model":model,
        "primary":primary,"opponent":opponent,"perspective":"first policy","sims":sims,"opponent_sims":opponent_sims,"paired":paired,"seed":seed,
        "games":games,"valid_games":valid,"excluded_games":games-valid,"steps":steps,
        "wins":wins,"draws":draws,"losses":losses,"truncated":truncated,
        "win_rate":(valid>0).then(||f64::from(wins)/f64::from(valid)),
        "score_rate":(valid>0).then(||(f64::from(wins)+0.5*f64::from(draws))/f64::from(valid)),
        "timeout_ms":budget.as_millis(),"timeouts_by_policy":timeouts,
    });
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaf_comparisons_only_change_the_estimator() {
        for region in ["en", "zh-CN"] {
            let baseline = default_model("plan-gumbel", region);
            for name in ["plan-gumbel", "leaf-planning", "leaf-distilled"] {
                assert!(ACTORS.contains(&name));
                assert_eq!(planning_search(name), Some((true, false)));
                assert_eq!(default_model(name, region), baseline);
            }
        }
    }

    #[test]
    fn regional_and_shared_checkpoints_do_not_alias() {
        for region in ["en", "zh-CN"] {
            let path = default_model("regional", region);
            assert!(path.ends_with(format!("models/league-{region}.json")));
            let shared = default_model("league", region);
            assert!(shared.ends_with("models/league.json"));
            assert_ne!(path, shared);
        }
    }
}
