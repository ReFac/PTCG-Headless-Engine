//! Learn a complete-game policy from terminal results. See docs/experiments/learn.md.
#[cfg(test)]
use cardlab::{game::Pending, Action};
use cardlab::{
    game::Reason,
    learned::{Weights, PRIOR, WIDTH},
    policy::{parallel_map, Policy, Watchdog},
    Catalog, Deck, Game, Outcome,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{error::Error, fs, sync::Once};

const TRAIN: [usize; 2] = [5, 8];
const TEST: &[usize] = &[2, 4, 13, 14];
const LIMIT: u32 = 1024;
const POPULATION: usize = 16;
const MODEL: &str = "models/battle.json";
const REPORT: &str = "reports/training/battle.json";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn battle(
    c: &Catalog,
    mut game: Game<'_>,
    seed: u64,
    seat: usize,
    w: Weights,
    opponent: Policy,
) -> Outcome {
    let mut ours = ChaCha8Rng::seed_from_u64(seed ^ 0x45f813cc4a2e);
    let mut theirs = ChaCha8Rng::seed_from_u64(seed ^ 0xf3ba4b3ac1);
    let mut watchdog = Watchdog::new(c);
    while game.outcome().is_none() {
        let (policy, rng) = if game.actor() == seat {
            (Policy::Trained(w), &mut ours)
        } else {
            (opponent, &mut theirs)
        };
        watchdog.step(&mut game, policy, rng).expect("self-play");
    }
    if game.ai_timeouts() != [0; 2] {
        // Don't silently train on automatic fallback decisions. Emit one
        // warning across the whole parallel run without changing report JSON.
        static WARNING: Once = Once::new();
        WARNING.call_once(|| {
            eprintln!("AI timeout fallback used (seed {seed}). Check PTCG_AI_TIMEOUT_MS before comparing results.");
        });
    }
    game.outcome().unwrap()
}

// Swap policies, keeping the deck order, deal seed and per-policy RNGs fixed.
fn paired<'a>(
    c: &Catalog,
    deal: &impl Fn(u64) -> Game<'a>,
    seed: u64,
    w: Weights,
    opponent: Policy,
) -> [(usize, Outcome); 2] {
    [0, 1].map(|seat| (seat, battle(c, deal(seed), seed, seat, w, opponent)))
}

#[derive(Serialize, Deserialize)]
struct Model {
    seed: u64,
    train: [usize; 2],
    population: usize,
    pairs: u32,
    games: u64,
    best_returns: Vec<i32>,
    weights: Weights,
}
fn train(c: &Catalog, d: &[Deck], seed: u64, generations: u32, pairs: u32) -> Model {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x839d14a2);
    let matchups = [[&d[0]; 2], [&d[1]; 2], [&d[0], &d[1]]]
        .map(|decks| Game::prepare(c, decks, LIMIT).expect("validated decks"));
    let mut weights = PRIOR;
    let mut sd = WIDTH;
    let mut best_returns = vec![];
    for generation in 0..generations {
        let candidates: Vec<_> = (0..POPULATION)
            .map(|_| weights.sample(sd, &mut rng))
            .collect();
        let opponents = [Policy::Greedy, Policy::Trained(weights)];
        let mut results = parallel_map(candidates, |w| {
            let mut score = 0;
            for i in 0..pairs {
                let opponent = opponents[i as usize % 2];
                let base = (generation as u64 * pairs as u64 + i as u64) * matchups.len() as u64;
                for (j, deal) in matchups.iter().enumerate() {
                    let s = seed.wrapping_add(base + j as u64);
                    for (seat, outcome) in paired(c, deal, s, w, opponent) {
                        score += i32::from(outcome.reward()[seat]);
                    }
                }
            }
            (score, w)
        });
        results.sort_by_key(|(x, _)| std::cmp::Reverse(*x));
        let elites: Vec<_> = results.iter().take(POPULATION / 4).map(|x| x.1).collect();
        weights.fit(&mut sd, &elites);
        best_returns.push(results[0].0);
        eprintln!(
            "Generation {} best net wins {} / {}",
            generation + 1,
            results[0].0,
            6 * pairs
        );
    }
    Model {
        seed,
        train: TRAIN,
        population: POPULATION,
        pairs,
        games: generations as u64 * POPULATION as u64 * pairs as u64 * 6,
        best_returns,
        weights,
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct Tally {
    wins_by_seat: [u32; 2],
    losses: u32,
    draws: u32,
    truncated: u32,
}
impl Tally {
    fn record(&mut self, outcome: Outcome, seat: usize) {
        match outcome.winner {
            Some(x) if x == seat => self.wins_by_seat[seat] += 1,
            Some(_) => self.losses += 1,
            None if outcome.reason == Reason::StepLimit => self.truncated += 1,
            _ => self.draws += 1,
        }
    }
    fn merge(&mut self, row: &Self) {
        for seat in 0..2 {
            self.wins_by_seat[seat] += row.wins_by_seat[seat];
        }
        self.losses += row.losses;
        self.draws += row.draws;
        self.truncated += row.truncated;
    }
    fn wins(&self) -> u32 {
        self.wins_by_seat.iter().sum()
    }
    fn report(&self, opponent: &str) -> Value {
        let wins = self.wins();
        let games = wins + self.draws + self.losses + self.truncated;
        json!({
            "opponent": opponent, "games": games, "wins": wins, "wins_by_seat": self.wins_by_seat,
            "losses": self.losses, "draws": self.draws, "truncated": self.truncated,
            "win_rate": wins as f64 / games as f64
        })
    }
}

fn evaluate(c: &Catalog, d: &[Deck], model: &Model, pairs: u32, seed: u64) -> Value {
    let opponents = [
        ("greedy", Policy::Greedy),
        ("random", Policy::Random),
        ("prior", Policy::Trained(PRIOR)),
    ];
    let jobs = TEST
        .iter()
        .enumerate()
        .flat_map(|(k, &rank)| opponents.map(|(label, policy)| (k, rank, label, policy)));
    let rows = parallel_map(jobs, |(k, rank, label, opponent)| {
        let deal = Game::prepare(c, [&d[k + TRAIN.len()]; 2], LIMIT).expect("validated decks");
        let mut row = Tally::default();
        for i in 0..pairs {
            let s = seed.wrapping_add(k as u64 * pairs as u64 + i as u64);
            for (seat, outcome) in paired(c, &deal, s, model.weights, opponent) {
                row.record(outcome, seat);
            }
        }
        (rank, label, row)
    });
    let mut totals = std::collections::BTreeMap::<&str, Tally>::new();
    let mut results = Vec::with_capacity(rows.len());
    for (rank, label, row) in rows {
        totals.entry(label).or_default().merge(&row);
        let mut v = row.report(label);
        v["rank"] = json!(rank);
        results.push(v);
    }
    let summary: Vec<_> = totals
        .iter()
        .map(|(key, stats)| stats.report(key))
        .collect();
    json!({
        "train": TRAIN, "test": TEST, "training_games": model.games, "step_limit": LIMIT, "seed": seed,
        "pairs_per_matchup": pairs, "evaluation_games": results.len()*pairs as usize*2,
        "results": results, "summary": summary
    })
}

// Evaluate every ordered seat assignment, including mirrors. The same seeds
// and seat-specific tie breaking give identical lists identical schedules.
fn round_robin(c: &Catalog, decks: &[Deck], w: Weights, seed: u64, pairs: u32) -> Vec<Tally> {
    let results = parallel_map(decks.iter().enumerate(), |(i, left)| {
        let mut rows = vec![Tally::default(); decks.len()];
        for (j, right) in decks.iter().enumerate() {
            let deal = Game::prepare(c, [left, right], LIMIT).expect("validated decks");
            for n in 0..pairs {
                let s = seed.wrapping_add(u64::from(n));
                let result = battle(c, deal(s), s, 0, w, Policy::Trained(w));
                rows[i].record(result, 0);
                rows[j].record(result, 1);
            }
        }
        rows
    });
    let mut totals = vec![Tally::default(); decks.len()];
    for rows in results {
        for (total, row) in totals.iter_mut().zip(rows) {
            total.merge(&row);
        }
    }
    totals
}

fn read_deck(c: &Catalog, rank: usize) -> Result<Deck> {
    let path = format!("decks/fuzhou/{rank:02}.json");
    let deck: Deck = serde_json::from_str(&fs::read_to_string(&path)?)?;
    c.validate(&deck).map_err(|e| format!("{path}: {e}"))?;
    Ok(deck)
}

fn league(c: &Catalog, args: &[String]) -> Result<()> {
    #[derive(Deserialize)]
    struct Entry {
        tournament_id: u32,
        rank: usize,
        deck_id: u64,
        archetype: String,
    }
    let model: Model = serde_json::from_str(&fs::read_to_string(MODEL)?)?;
    let seed = args.get(1).map_or(Ok(1_000_000_000u64), |s| s.parse())?;
    let pairs = args.get(2).map_or(Ok(64u32), |s| s.parse())?;
    if !(1..=u32::MAX / 128).contains(&pairs) {
        return Err("invalid league pair count".into());
    }
    let mut entries: Vec<Entry> = fs::read_to_string("data/recent/decks.jsonl")?
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    entries.sort_by_key(|e| e.rank);
    if entries.len() != 32
        || entries
            .iter()
            .enumerate()
            .any(|(i, e)| e.rank != i + 1 || e.tournament_id != 3859)
    {
        return Err("expected all 32 placements from Fuzhou 3859".into());
    }
    let decks = entries
        .iter()
        .map(|e| read_deck(c, e.rank))
        .collect::<Result<Vec<_>>>()?;
    let rows = round_robin(c, &decks, model.weights, seed, pairs);
    let mut table: Vec<_> = entries
        .iter()
        .zip(&rows)
        .map(|(e, t)| (2 * t.wins() + t.draws, e, t))
        .collect();
    table.sort_by_key(|(points, ..)| std::cmp::Reverse(*points));
    let mut csv = String::from(
        "\u{feff}模拟排名,赛事名次,牌组编号,牌组类型,局数,胜,负,和,截断,胜率,得分率,随机种子\r\n",
    );
    let games = 64 * pairs;
    let mut position = 1;
    for (i, &(points, e, t)) in table.iter().enumerate() {
        if i > 0 && points != table[i - 1].0 {
            position = i + 1;
        }
        let name = e.archetype.replace('"', "\"\"");
        let rate = t.wins() as f64 * 100.0 / games as f64;
        let score = points as f64 * 50.0 / games as f64;
        csv.push_str(&format!(
            "{position},{},{},\"{name}\",{games},{},{},{},{},{rate:.3}%,{score:.3}%,{seed}\r\n",
            e.rank,
            e.deck_id,
            t.wins(),
            t.losses,
            t.draws,
            t.truncated
        ));
    }
    fs::create_dir_all("reports/training")?;
    fs::write("reports/training/league.csv", csv)?;
    println!(
        "{}",
        json!({"report":"reports/training/league.csv","seed":seed,
        "games":1024*u64::from(pairs), "games_per_rank":games, "pairs_per_opponent":pairs})
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let c = Catalog::standard("zh-CN", Default::default())?;
    if args.first().is_some_and(|x| x == "league") && args.len() <= 3 {
        return league(&c, &args);
    }
    let mut d = vec![];
    for rank in TRAIN.iter().chain(TEST) {
        let deck = read_deck(&c, *rank)?;
        if d.contains(&deck) {
            return Err("duplicated functional deck".into());
        }
        d.push(deck);
    }
    let fitting = args.first().is_some_and(|x| x == "train");
    let model = if fitting && args.len() <= 4 {
        let seed = args.get(1).map_or(Ok(42), |s| s.parse())?;
        let generations = args.get(2).map_or(Ok(12), |s| s.parse())?;
        let pairs = args.get(3).map_or(Ok(32), |s| s.parse())?;
        if generations == 0 || pairs < 2 || pairs % 2 != 0 {
            return Err("need generations > 0 and positive even pairs".into());
        }
        train(&c, &d[..TRAIN.len()], seed, generations, pairs)
    } else if args.first().is_some_and(|x| x == "eval") && args.len() <= 3 {
        serde_json::from_str(&fs::read_to_string(MODEL)?)?
    } else {
        return Err(
            "usage: learn train [seed=42] [generations=12] [pairs=32] | eval [seed] [pairs=500] | league [seed=1000000000] [pairs=64]"
                .into(),
        );
    };
    let mut seed = model.seed ^ (1 << 63);
    let mut pairs = 500;
    if !fitting {
        if let Some(s) = args.get(1) {
            seed = s.parse()?
        }
        if let Some(s) = args.get(2) {
            pairs = s.parse()?
        }
    }
    if pairs == 0 || pairs > u32::MAX / (2 * TEST.len() as u32) {
        return Err("invalid evaluation pair count".into());
    }
    let report = serde_json::to_string_pretty(&evaluate(&c, &d, &model, pairs, seed))?;
    if fitting {
        fs::create_dir_all("models")?;
        fs::create_dir_all("reports/training")?;
        fs::write(
            MODEL,
            format!("{}\n", serde_json::to_string_pretty(&model)?),
        )?;
        fs::write(REPORT, format!("{report}\n"))?;
    }
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_finish_a_full_generation_with_both_seats_and_opponents() {
        let c = Catalog::load("data/zh-CN.jsonl").unwrap();
        let decks = TRAIN.map(|rank| read_deck(&c, rank).unwrap());
        let model = train(&c, &decks, 17, 1, 2);
        assert_eq!(model.games, POPULATION as u64 * 2 * 3 * 2);
        assert_eq!(model.best_returns.len(), 1);
    }

    #[test]
    fn shared_seeds_give_identical_decks_the_same_record() {
        let c = Catalog::load("data/zh-CN.jsonl").unwrap();
        let a = read_deck(&c, TRAIN[0]).unwrap();
        let b = read_deck(&c, TRAIN[1]).unwrap();
        let decks = [a.clone(), b, a];
        let rows = round_robin(&c, &decks, PRIOR, 17, 4);
        assert_eq!(rows[0], rows[2]);
        assert_eq!(rows, round_robin(&c, &decks, PRIOR, 17, 4));
        for row in &rows {
            assert_eq!(row.wins() + row.losses + row.draws + row.truncated, 24);
        }
        assert_eq!(
            rows.iter().map(Tally::wins).sum::<u32>(),
            rows.iter().map(|r| r.losses).sum::<u32>()
        );
    }

    #[test]
    fn unrelated_resolution_indices_are_opaque() {
        let c = Catalog::load("data/zh-CN.jsonl").unwrap();
        let d = read_deck(&c, TRAIN[0]).unwrap();
        let g = Game::new(&c, [&d, &d], 17, LIMIT).unwrap();
        let mut obs = g.observe();
        obs.actions = vec![
            Action::Resolve {
                slot: usize::MAX,
                index: usize::MAX,
            },
            Action::Skip,
        ];
        obs.pending = Some(Pending::Trim(0));
        assert_eq!(
            PRIOR.choose(&c.cards, &obs, &mut ChaCha8Rng::seed_from_u64(123)),
            0
        );
    }
}
