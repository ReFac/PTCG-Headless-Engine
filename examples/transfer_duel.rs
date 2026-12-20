//! Paired transfer evaluation on fresh deals. Each pair reuses both decks,
//! seat assignments and shuffle, swapping only the two decision policies.
//! Compare leaf estimators with the same long-horizon Gumbel search:
//! transfer_duel --audit zh-CN 128 32 500 plan-gumbel leaf-planning leaf-distilled
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{LeafMode, Master, Model, TurnGuard},
    Catalog, Deck, Game,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "league/audit.rs"]
mod audit;
#[path = "zero/data.rs"]
mod data;
#[path = "league/events.rs"]
pub mod events;
#[path = "league/regional.rs"]
mod regional;

const USAGE: &str =
    "transfer_duel MODEL en|zh-CN holdout|all|event|siblings EVEN_PAIRS SIMS master|transfer|masked|neural|league|regional [BLOCK]";
type Lists = Vec<(usize, Deck)>;

fn seed_start(region: &str, split: &str, block: u64) -> Result<u64> {
    // Top byte identifies this experiment and pool. The next 24 bits select
    // independent runs, leaving the low 32 for pair indices.
    let prefix: u64 = match (region, split) {
        ("zh-CN", "holdout") => 0xf4,
        ("zh-CN", "all") => 0xf5,
        ("en", "event") => 0xf6,
        ("zh-CN", "siblings") => 0xf7,
        ("en", "siblings") => 0xf8,
        (_, "event") => return Err("English event decks require en".into()),
        ("en", "holdout" | "all") => return Err("Fuzhou event decks require zh-CN".into()),
        _ => return Err(USAGE.into()),
    };
    if block >= 1 << 24 {
        return Err("block must fit in 24 bits".into());
    }
    Ok((prefix << 56) | (block << 32))
}

fn event_lists(c: &Catalog) -> Result<Lists> {
    let root = project_root().join("decks/en-event");
    (1..=32)
        .map(|rank| {
            let path = root.join(format!("{rank:02}.json"));
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let deck: Deck = serde_json::from_slice(&bytes)?;
            let deck = c
                .normalize_deck(&deck)
                .map_err(|e| format!("rank {rank}: {e}"))?;
            Ok((rank, deck))
        })
        .collect()
}

fn lists(c: &Catalog, region: &str, split: &str) -> Result<Lists> {
    let decks: Lists = match split {
        "event" if region == "en" => event_lists(c)?,
        "siblings" => events::load(c, region, false)?,
        "holdout" | "all" => {
            let root = project_root();
            let mut decks = Vec::new();
            if split == "all" {
                decks.extend(data::TRAIN.into_iter().zip(data::training(&root, c)?.0));
            }
            for rank in data::HOLDOUT {
                decks.push((rank, data::read(&root, c, rank)?));
            }
            decks.sort_by_key(|d| d.0);
            decks
        }
        _ => return Err(USAGE.into()),
    };
    validate_lists(c, split, &decks)?;
    Ok(decks)
}

fn validate_lists(c: &Catalog, split: &str, decks: &Lists) -> Result<()> {
    let mut seen = BTreeSet::new();
    for (rank, deck) in decks {
        c.validate(deck)
            .map_err(|e| format!("{split} deck {rank}: {e}"))?;
        // Each event finish has its own sampling weight, even when players
        // registered exactly the same 60 cards or only changed printings.
        if split != "event" && !seen.insert(c.normalize_deck(deck)?) {
            return Err("duplicate gameplay deck in evaluation".into());
        }
    }
    if decks.len() < 2 {
        return Err("at least two decks required".into());
    }
    Ok(())
}

fn draw(seed: u64, count: usize) -> [usize; 2] {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x7bb8_a01a_eef8_3e9b);
    let a = rng.gen_range(0..count);
    let offset = if seed & 1 == 0 {
        0
    } else {
        rng.gen_range(1..count)
    };
    [a, (a + offset) % count]
}

enum Bot {
    Master(Master),
    Neural(Model),
    Ablation(Master, bool, bool),
    Policy(cardlab::policy::Policy),
}
impl Bot {
    fn planning(mut model: Master, name: &str) -> Result<Self> {
        if !model.has_planning() {
            return Err("expected a planning checkpoint".into());
        }
        if name == "plan-blind" {
            model.use_planning_belief(false);
        }
        let (gumbel, next) = match name {
            "plan-puct" => (false, false),
            "plan-short" => (false, true),
            "plan-gumbel" => (true, false),
            "leaf-planning" | "leaf-distilled" => {
                model.set_leaf_mode(if name == "leaf-planning" {
                    LeafMode::Planning
                } else {
                    LeafMode::Distilled
                })?;
                (true, false)
            }
            "planning" | "plan-general" | "plan-blind" => (true, true),
            _ => return Err("unknown planning policy".into()),
        };
        Ok(Self::Ablation(model, gumbel, next))
    }

    fn choose(&self, c: &Catalog, game: &Game, rng: &mut ChaCha8Rng, sims: usize) -> usize {
        match self {
            Self::Master(m) => m.choose(game, rng, sims),
            Self::Ablation(m, gumbel, next) => {
                m.choose_with_search(game, rng, sims, *gumbel, *next)
            }
            Self::Neural(m) => m.choose(game, rng, sims),
            Self::Policy(p) => p.choose(c, &game.observe(), rng),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Finish {
    W,
    D,
    L,
    Timeout(usize),
    Illegal(usize),
    StepLimit,
    Invalid(Reason),
    Inventory,
}
#[derive(Clone, Copy, Serialize)]
struct Match {
    result: Finish,
    guard: [usize; 2],
    steps: u32,
    turns: u32,
    #[serde(skip)]
    forecasts: u32,
    #[serde(skip)]
    squared_errors: [f64; 2],
}
#[derive(Clone, Copy, Serialize)]
struct Pair {
    decks: [usize; 2],
    games: [Match; 2],
}
impl Pair {
    fn valid(&self) -> bool {
        self.games
            .iter()
            .all(|g| matches!(g.result, Finish::W | Finish::D | Finish::L))
    }
}

struct Duel<'a> {
    bots: [&'a Bot; 2],
    forecasts: bool,
    sims: [usize; 2],
    timeout: Duration,
}
impl Duel<'_> {
    fn play(
        &self,
        c: &Catalog,
        mut g: Game,
        decks: [&Deck; 2],
        seed: u64,
        candidate: usize,
    ) -> Match {
        // These streams follow the policies across the seat swap, independent
        // of the engine's shuffle and coin stream.
        let mut rng = [0x1276_d546_f190_22c8, 0x2562_85e7_e16f_413c]
            .map(|mask| ChaCha8Rng::seed_from_u64(seed ^ mask));
        let mut guard = TurnGuard::default();
        let mut interventions = [0; 2];
        // Paired value measurements before the first choice on each turn.
        // Use both models on exactly the same views, independently of
        // whose turn it is. No evaluation labels enter either search.
        let mut forecasts = Vec::new();
        let mut turn = g.turn();
        let mut spent = [Duration::ZERO; 2];
        let result = loop {
            if let Some(out) = g.outcome() {
                if g.audit(decks).is_err() {
                    break Finish::Inventory;
                }
                break match out.reason {
                    Reason::Prizes
                    | Reason::EmptyField
                    | Reason::VictorySymbol
                    | Reason::DeckOut
                    | Reason::Simultaneous => match out.reward()[candidate] {
                        1 => Finish::W,
                        -1 => Finish::L,
                        _ => Finish::D,
                    },
                    Reason::StepLimit => Finish::StepLimit,
                    other => Finish::Invalid(other),
                };
            }
            if turn != g.turn() {
                turn = g.turn();
                spent = [Duration::ZERO; 2];
                if let (true, [Bot::Master(a), Bot::Master(b)]) = (self.forecasts, self.bots) {
                    forecasts.push((g.actor(), [a.value(&g), b.value(&g)]));
                }
            }
            let agent = g.actor() ^ candidate;
            let start = Instant::now();
            let proposed = self.bots[agent].choose(c, &g, &mut rng[agent], self.sims[agent]);
            let action = guard.check(&g, proposed);
            spent[agent] += start.elapsed();
            interventions[agent] += usize::from(action != proposed);
            if spent[agent] >= self.timeout {
                break Finish::Timeout(agent);
            }
            if g.step(action).is_err() {
                break Finish::Illegal(agent);
            }
        };
        let mut squared_errors = [0.; 2];
        if let Some(out) = g.outcome() {
            for &(seat, values) in &forecasts {
                for (sum, value) in squared_errors.iter_mut().zip(values) {
                    *sum += (f64::from(value) - f64::from(out.reward()[seat])).powi(2);
                }
            }
        }
        Match {
            result,
            forecasts: forecasts.len() as u32,
            squared_errors,
            guard: interventions,
            steps: g.steps(),
            turns: g.turn(),
        }
    }

    fn run(&self, c: &Catalog, decks: &Lists, base: u64, count: usize) -> Result<Vec<Pair>> {
        let cursor = AtomicUsize::new(0);
        let worker = || -> std::result::Result<Vec<_>, String> {
            let mut rows = Vec::new();
            loop {
                let i = cursor.fetch_add(1, Ordering::Relaxed);
                if i >= count {
                    break;
                }
                let seed = base + i as u64;
                let pair = draw(seed, decks.len()).map(|j| &decks[j]);
                let lists = pair.map(|d| &d.1);
                let deal = Game::new(c, lists, seed, data::LIMIT)?;
                let games = [0, 1].map(|seat| self.play(c, deal.clone(), lists, seed, seat));
                rows.push((
                    i,
                    Pair {
                        decks: pair.map(|d| d.0),
                        games,
                    },
                ));
            }
            Ok(rows)
        };
        let threads = thread::available_parallelism()?.get().min(count).min(28);
        thread::scope(|s| {
            let tasks: Vec<_> = (0..threads).map(|_| s.spawn(worker)).collect();
            let mut rows = Vec::with_capacity(count);
            for task in tasks {
                rows.extend(task.join().map_err(|_| "duel worker panicked")??);
            }
            rows.sort_unstable_by_key(|p| p.0);
            Ok(rows.into_iter().map(|p| p.1).collect())
        })
    }
}

// Match master_duel's empirical Bernstein convention. Correlated seat swaps
// stay together. For the combined estimate one observation is a mirror deal
// and a cross-deck deal. Invalid pairs contribute [0,1], never a free win.
fn confidence(rows: &[Pair], width: usize, draw: f64) -> Value {
    let n = rows.len() / width;
    let endpoints = |missing: f64, alpha: f64| {
        let mut sum = 0.;
        let mut squares = 0.;
        for block in rows.chunks_exact(width) {
            let mut points = 0.;
            for pair in block {
                if !pair.valid() {
                    points += 2. * missing;
                    continue;
                }
                for game in pair.games {
                    points += match game.result {
                        Finish::W => 1.,
                        Finish::D => draw,
                        _ => 0.,
                    };
                }
            }
            let x = points / (2 * width) as f64;
            sum += x;
            squares += x * x;
        }
        let mean = sum / n as f64;
        let radius = if n < 2 {
            1.
        } else {
            let v = ((squares - sum * mean) / (n - 1) as f64).max(0.);
            let l = (2. / alpha).ln();
            (2. * v * l / n as f64).sqrt() + 7. * l / (3. * (n - 1) as f64)
        };
        [(mean - radius).max(0.), (mean + radius).min(1.)]
    };
    json!({"blocks":n,"lower_95":endpoints(0.,0.05)[0],
        "ci95":[endpoints(0.,0.025)[0],endpoints(1.,0.025)[1]]})
}

fn summary(rows: &[Pair], width: usize) -> Value {
    let mut forecasts = 0_u64;
    let mut errors = [0.; 2];
    let mut counts = BTreeMap::new();
    let mut invalid = 0;
    let mut guard = [0; 2];
    let mut wins = [0; 2];
    let mut draws = 0;
    let mut anomalies = BTreeMap::new();
    for pair in rows {
        let valid = pair.valid();
        invalid += usize::from(!valid);
        if valid {
            for id in pair.decks {
                *counts.entry(id).or_insert(0) += 1usize;
            }
        }
        for (seat, game) in pair.games.iter().enumerate() {
            if valid {
                forecasts += u64::from(game.forecasts);
                for (s, x) in errors.iter_mut().zip(game.squared_errors) {
                    *s += x;
                }
            }
            for (n, delta) in guard.iter_mut().zip(game.guard) {
                *n += delta;
            }
            match game.result {
                Finish::W => wins[seat] += usize::from(valid),
                Finish::D => draws += usize::from(valid),
                Finish::L => (),
                bad => *anomalies.entry(format!("{bad:?}")).or_insert(0) += 1usize,
            }
        }
    }
    let valid = 2 * (rows.len() - invalid);
    let won: usize = wins.iter().sum();
    json!({"valid_games":valid,"invalid_pairs":invalid,"anomalies":anomalies,"guard_interventions":guard,
        "wins":won,"draws":draws,"losses":valid-won-draws,"wins_by_seat":wins,
        "win_rate":(valid>0).then(||won as f64/valid as f64),
        "score_rate":(valid>0).then(||(won as f64+0.5*draws as f64)/valid as f64),
        "turn_forecasts":forecasts,
        "reward_mse":(forecasts>0).then(||errors.map(|x| x/forecasts as f64)),
        "decks_played":counts.len(),"games_per_deck":counts,
        "confidence":{"win_rate":confidence(rows,width,0.),"score_rate":confidence(rows,width,0.5)}})
}

fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--audit") {
        return audit::run(&args[1..]);
    }
    let [path, region, split, count, search, name, tail @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let block = match tail {
        [] => 0,
        [s] => s.parse()?,
        _ => return Err(USAGE.into()),
    };
    let base = seed_start(region, split, block)?;
    let count = count.parse::<u32>()? as usize;
    if count == 0 || !count.is_multiple_of(2) {
        return Err(USAGE.into());
    }
    let sims = search.parse::<usize>()?;
    if sims > 256 {
        return Err("budget range is 0..=256".into());
    }
    let c = Catalog::standard(region, Default::default())?;
    let decks = lists(&c, region, split)?;
    let load = |path: &Path| -> Result<Master> {
        let model = Master::load(path, &c)?;
        Ok(if name == "masked" {
            model.without_card_inputs()
        } else {
            model
        })
    };
    let root = project_root().join("models");
    let (model, candidate_hand) = if path.ends_with(".json") {
        let (mut model, hand) = regional::load(&c, region, Path::new(path), "candidate")?;
        if model.unembedded_indices().next().is_some() {
            return Err("incomplete candidate base".into());
        }
        if name == "masked" {
            model = model.without_card_inputs();
        }
        (model, Some(hand))
    } else {
        (load(Path::new(path))?, None)
    };
    let regional_model = format!("league-{region}.json");
    let mut opponent_hand = None;
    let (opponent, file, opp_sims) = match name.as_str() {
        "master" | "masked" => (
            Bot::Master(load(&root.join("master.bin"))?),
            "master.bin",
            sims,
        ),
        "transfer" => (
            Bot::Master(load(&root.join("transfer.bin"))?),
            "transfer.bin",
            sims,
        ),
        "league" | "regional" => {
            let file = if name == "league" {
                "league.json"
            } else {
                regional_model.as_str()
            };
            let (shared, files) = regional::load(&c, region, &root.join(file), name)?;
            opponent_hand = Some(files);
            (Bot::Master(shared), file, sims)
        }
        "neural" => (
            Bot::Neural(Model::load(root.join("neural.json"))?),
            "neural.json",
            if sims == 0 { 0 } else { 128 },
        ),
        _ => return Err(USAGE.into()),
    };
    let timeout = std::env::var("PTCG_AI_TIMEOUT_MS").map_or(Ok(10000), |s| s.parse())?;
    let primary = Bot::Master(model);
    let duel = Duel {
        bots: [&primary, &opponent],
        forecasts: true,
        sims: [sims, opp_sims],
        timeout: Duration::from_millis(timeout),
    };
    let candidate_hash = fingerprint(&fs::read(path)?);
    let opponent_hash = fingerprint(&fs::read(root.join(file))?);
    let deck_hashes: BTreeMap<_, _> = decks
        .iter()
        .map(|(id, d)| (*id, fingerprint(&serde_json::to_vec(d).unwrap())))
        .collect();
    let components = |[transfer, hand]: &[std::path::PathBuf; 2]| -> Result<Value> {
        let key = hand
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("invalid hand filename")?;
        Ok(json!({
            "transfer.bin": fingerprint(&fs::read(transfer)?),
            (key): fingerprint(&fs::read(hand)?),
        }))
    };
    let candidate_components = candidate_hand.as_ref().map(components).transpose()?;
    let opponent_components = opponent_hand.as_ref().map(components).transpose()?;
    let records = duel.run(&c, &decks, base, count)?;
    let (mirror, cross): (Vec<_>, Vec<_>) = records
        .iter()
        .copied()
        .partition(|p| p.decks[0] == p.decks[1]);
    let mut report = json!({
        "league_components":candidate_components,
        "region":region, "split":split, "open_decklists":true,
        "transfer":matches!(&duel.bots[0],Bot::Master(m) if m.has_transfer()),
        "model_fnv1a64":candidate_hash,"opponent":name,"opponent_fnv1a64":opponent_hash,
        "sims":sims,"opponent_sims":opp_sims,"raw_policy":sims==0,
        "seed_start":base.to_string(),"seed_block":block,"pairs":count,"games":count*2,
        "deck_count":decks.len(),"deck_fnv1a64":deck_hashes,"decks_fnv1a64":fingerprint(&serde_json::to_vec(&decks)?),
        "deck_ids": match split.as_str() {
            "event" => "English event rank (distinct by registration)",
            "siblings" => "held-out tournament registration rank in data/events",
            _ => "Fuzhou rank",
        },
        "timeout_ms":timeout,"step_limit":data::LIMIT,"policy_order":["candidate",name],
        "record_format":"Seed = seed_start + index. Games ordered by candidate seat. Results from candidate perspective. Guard counts and timeout/illegal indices in policy order.",
        "confidence_method":"Empirical Bernstein, mirror/cross blocks for combined rates and seat pairs for each stratum. Invalid pairs assigned worst-case endpoints.",
        "summary":summary(&records,2),"mirror":summary(&mirror,1),"distinct":summary(&cross,1),"records":records,
    });
    if let Some(files) = opponent_components {
        report["opponent_league_components"] = files;
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out, &report)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaces_are_disjoint_and_schedules_reproducible() {
        let mut prefixes = BTreeSet::new();
        for (region, split) in [
            ("zh-CN", "holdout"),
            ("zh-CN", "all"),
            ("en", "event"),
            ("zh-CN", "siblings"),
            ("en", "siblings"),
        ] {
            for block in [0, 1, (1 << 24) - 1] {
                let base = seed_start(region, split, block).unwrap();
                assert!(prefixes.insert(base >> 32));
                for i in 0..128 {
                    let [a, b] = draw(base + i, 64);
                    assert_eq!([a, b], draw(base + i, 64));
                    assert!(a < 64 && b < 64);
                    assert_eq!(a == b, i % 2 == 0);
                }
            }
        }
        assert!(seed_start("en", "holdout", 0).is_err());
        assert!(seed_start("zh-CN", "event", 0).is_err());
        assert!(seed_start("en", "train", 0).is_err());
        assert!(seed_start("zh-CN", "novel", 1 << 24).is_err());
    }

    #[test]
    fn identical_event_decks_count_by_finish_but_still_require_legal_cards() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let deck: Deck = serde_json::from_str(include_str!("../decks/en-fire.json")).unwrap();
        let mut registered = (1..=32).map(|rank| (rank, deck.clone())).collect::<Lists>();
        validate_lists(&c, "event", &registered).unwrap();
        assert!(validate_lists(&c, "novel", &registered).is_err());
        registered[31].1.clear();
        assert!(validate_lists(&c, "event", &registered).is_err());
    }

    fn pair(decks: [usize; 2], results: [Finish; 2]) -> Pair {
        Pair {
            decks,
            games: results.map(|result| Match {
                result,
                guard: [1, 0],
                steps: 50,
                turns: 5,
                forecasts: 1,
                squared_errors: [0.5, 1.0],
            }),
        }
    }

    #[test]
    fn invalid_games_remove_both_seats_and_preserve_anomalies() {
        use Finish::*;
        let rows = [
            pair([1, 1], [W, L]),
            pair([2, 3], [D, W]),
            pair([4, 4], [W, Timeout(1)]),
            pair([4, 1], [Illegal(0), StepLimit]),
        ];
        let s = summary(&rows, 2);
        assert_eq!(s["valid_games"], 4);
        assert_eq!(s["wins"], 2);
        assert_eq!(s["turn_forecasts"], 4);
        assert_eq!(s["reward_mse"], json!([0.5, 1.0]));
        assert_eq!(s["score_rate"], 0.625);
        assert_eq!(s["invalid_pairs"], 2);
        assert_eq!(s["guard_interventions"], json!([8, 0]));
        assert_eq!(s["anomalies"]["Timeout(1)"], 1);
        assert_eq!(s["anomalies"]["Illegal(0)"], 1);
        assert_eq!(s["games_per_deck"], json!({"1":2,"2":1,"3":1}));
        assert_eq!(s["confidence"]["win_rate"]["blocks"], 2);
        let invalid = summary(&rows[2..], 2);
        assert!(invalid["win_rate"].is_null());
        assert_eq!(invalid["confidence"]["win_rate"]["ci95"], json!([0., 1.]));
    }

    #[test]
    fn uncertainty_counts_the_pair_not_the_individual_seats() {
        let low = vec![pair([1, 1], [Finish::W, Finish::L]); 1000];
        let varied: Vec<_> = (0..1000)
            .map(|i| pair([1, 1], [if i % 2 == 0 { Finish::W } else { Finish::L }; 2]))
            .collect();
        let bound = |rows: &[Pair]| confidence(rows, 1, 0.)["lower_95"].as_f64().unwrap();
        assert!(bound(&low) > bound(&varied));
    }
}
