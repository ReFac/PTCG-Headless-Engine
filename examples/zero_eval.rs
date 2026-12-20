//! Final evaluation only. Never feed this split or its scores back to training.
//! zero_eval [models/zero.json|initial] [new-report.json|-] [pairs-per-matchup=100]
use cardlab::{
    game::Reason,
    library::project_root,
    policy::{parallel_map, Policy, Watchdog},
    zero::Weights,
    Catalog, Deck, Game, Outcome,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "zero/data.rs"]
mod data;
use data::{FORMAT, HOLDOUT, LIMIT, TRAIN};
const FAMILIES: [&str; 2] = ["沙奈朵", "喷火龙 大比鸟"];

#[derive(Deserialize)]
struct Model {
    format: String,
    weights_at_games: u64,
    signature: String,
    train: Vec<usize>,
    holdout: Vec<usize>,
    games: u64,
    weights: Weights,
}

#[derive(Deserialize)]
struct Entry {
    rank: usize,
    tournament_id: usize,
    archetype: String,
}

fn split(root: &Path, c: &Catalog, model: &Model) -> Result<BTreeMap<usize, (String, Deck)>> {
    if model.format != FORMAT
        || model.holdout != HOLDOUT
        || model.train != TRAIN
        || model.weights_at_games > model.games
    {
        return Err("unexpected model or Fuzhou split".into());
    }
    let (train, signature) = data::training(root, c)?;
    if model.signature != signature {
        return Err("training decks or compiled card data changed".into());
    }
    let mut test = BTreeMap::new();
    for line in fs::read_to_string(root.join("data/recent/decks.jsonl"))?.lines() {
        let entry: Entry = serde_json::from_str(line)?;
        if entry.tournament_id != 3859 || !FAMILIES.contains(&entry.archetype.as_str()) {
            continue;
        }
        let deck = data::read(root, c, entry.rank)?;
        if train.contains(&deck) || test.values().any(|(_, d)| d == &deck) {
            return Err(format!("duplicate or leaked holdout deck at rank {}", entry.rank).into());
        }
        test.insert(entry.rank, (entry.archetype, deck));
    }
    if !test.keys().copied().eq(HOLDOUT) {
        return Err("unexpected holdout archetypes".into());
    }
    Ok(test)
}

type Finish = (Outcome, [u32; 2]);

// The deal and both policy RNG streams are the same on each side of a pair.
fn game(c: &Catalog, mut g: Game<'_>, policies: [Policy; 2], seed: u64, seat: usize) -> Finish {
    let mut rng = [0x1010_0000_0000_0000, 0x2020_0000_0000_0000]
        .map(|mask| ChaCha8Rng::seed_from_u64(seed ^ mask));
    let mut watchdog = Watchdog::new(c);
    while g.outcome().is_none() {
        let agent = g.actor() ^ seat;
        watchdog
            .step(&mut g, policies[agent], &mut rng[agent])
            .expect("bot-only evaluation");
    }
    (g.outcome().unwrap(), g.ai_timeouts())
}

#[derive(Default)]
struct Stats {
    wins: u64,
    losses: u64,
    draws: u64,
    invalid: u64,
    timeout: u64,
    truncated: u64,
    timeouts_by_policy: [u64; 2],
}
impl Stats {
    fn record(&mut self, pair: [Finish; 2]) {
        let timeout = pair.iter().any(|(_, t)| *t != [0; 2]);
        self.timeout += u64::from(timeout);
        self.truncated += u64::from(pair.iter().any(|(o, _)| o.reason == Reason::StepLimit));
        for (seat, (_, t)) in pair.iter().enumerate() {
            self.timeouts_by_policy[0] += u64::from(t[seat]);
            self.timeouts_by_policy[1] += u64::from(t[1 - seat]);
        }
        if timeout
            || pair.iter().any(|(o, _)| {
                !matches!(
                    o.reason,
                    Reason::DeckOut
                        | Reason::Simultaneous
                        | Reason::VictorySymbol
                        | Reason::Prizes
                        | Reason::EmptyField
                )
            })
        {
            self.invalid += 1;
            return;
        }
        for (seat, (o, _)) in pair.into_iter().enumerate() {
            match o.winner {
                Some(winner) if winner == seat => self.wins += 1,
                Some(_) => self.losses += 1,
                None => self.draws += 1,
            }
        }
    }

    fn merge(&mut self, other: &Self) {
        self.wins += other.wins;
        self.losses += other.losses;
        self.draws += other.draws;
        self.invalid += other.invalid;
        self.timeout += other.timeout;
        self.truncated += other.truncated;
        for i in 0..2 {
            self.timeouts_by_policy[i] += other.timeouts_by_policy[i];
        }
    }

    fn report(&self) -> Value {
        let games = self.wins + self.losses + self.draws;
        let pairs = games / 2 + self.invalid;
        let net = self.wins as f64 - self.losses as f64;
        let points = self.wins as f64 + 0.5 * self.draws as f64;
        let rate = |x: f64| (games != 0).then(|| x / games as f64);
        // Each independent seed gives one margin in [-1, 1]. Hoeffding's
        // two-sided 95% bound includes every possible invalid-pair outcome.
        let n = pairs as f64;
        let center = net / (2.0 * n);
        let radius = (2.0 * 40_f64.ln() / n).sqrt() + self.invalid as f64 / n;
        json!({
            "attempted_pairs": pairs, "valid_games": games, "valid_pairs": games/2,
            "wins": self.wins, "losses": self.losses, "draws": self.draws,
            "win_rate": rate(self.wins as f64), "score_rate": rate(points),
            "paired_margin": rate(net),
            "paired_margin_ci95": [(center-radius).max(-1.), (center+radius).min(1.)],
            "score_if_invalid_lost": points / (2.0*n),
            "invalid_pairs": self.invalid, "timeout_pairs": self.timeout,
            "truncated_pairs": self.truncated, "timeouts_by_policy": self.timeouts_by_policy
        })
    }
}

fn initial(root: &Path, c: &Catalog) -> Result<Model> {
    Ok(Model {
        format: FORMAT.to_owned(),
        signature: data::training(root, c)?.1,
        weights_at_games: 0,
        train: TRAIN.to_vec(),
        holdout: HOLDOUT.to_vec(),
        games: 0,
        weights: Weights::default(),
    })
}

fn evaluate(input: &Path, pairs: u32) -> Result<Value> {
    let root = project_root();
    let c = Catalog::standard("zh-CN", Default::default())?;
    let model = if input == Path::new("initial") {
        initial(&root, &c)?
    } else {
        serde_json::from_slice(&fs::read(input)?)?
    };
    model.weights.validate()?;
    let decks = split(&root, &c, &model)?;
    let trained = cardlab::learned::Weights::load(root.join("models/battle.json"))?;
    let opponents = [
        ("greedy", Policy::Greedy),
        ("trained", Policy::Trained(trained)),
        ("random", Policy::Random),
    ];
    let mut jobs = Vec::new();
    for (&a, (family, left)) in &decks {
        for (&b, (other, right)) in decks.range(a..) {
            if a == b || family != other {
                // Reserve the high bits 11 for final testing. No seed sharing
                // across matchups for a given baseline.
                let base = (3_u64 << 62) | ((jobs.len() as u64) << 32);
                jobs.push(([a, b], base, Game::prepare(&c, [left, right], LIMIT)?));
            }
        }
    }
    let mut summary = BTreeMap::new();
    let mut results = vec![];
    let mut valid_games = 0;
    for (name, opponent) in opponents {
        let policies = [Policy::Zero(model.weights), opponent];
        let rows = parallel_map(&jobs, |(ranks, base, deal)| {
            let mut stats = Stats::default();
            for i in 0..pairs {
                let seed = *base + u64::from(i);
                stats.record([0, 1].map(|seat| game(&c, deal(seed), policies, seed, seat)));
            }
            (*ranks, *base, stats)
        });
        let mut total = Stats::default();
        for (ranks, base, stats) in rows {
            total.merge(&stats);
            results.push(json!({"ranks": ranks, "seed_start": base.to_string(), "opponent": name, "stats": stats.report()}));
        }
        valid_games += total.wins + total.losses + total.draws;
        summary.insert(name, total.report());
    }
    let families: BTreeMap<_, _> = decks
        .iter()
        .map(|(rank, (family, _))| (*rank, family))
        .collect();
    Ok(json!({
        "region":"zh-CN", "tournament":3859, "training_games":model.games,
        "signature":model.signature,"weights_at_games":model.weights_at_games,
        "train":model.train, "holdout":families, "step_limit":LIMIT,
        "pairs_per_matchup":pairs, "evaluation_games":results.len() as u64 * u64::from(pairs)*2,
        "valid_games": valid_games,
        "margin_method":"win rate minus loss rate, paired Hoeffding 95% including worst-case missing outcomes",
        "timeouts_order":["zero","opponent"], "weights":model.weights, "trained_weights":trained,
        "summary":summary,"matchups":results,
    }))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| project_root().join("models/zero.json"));
    let output = args.next().unwrap_or_else(|| "-".into());
    let pairs: u32 = args.next().map_or(Ok(100), |n| n.parse())?;
    if args.next().is_some() || pairs == 0 {
        return Err("usage: zero_eval [model|initial] [new-report.json|-] [positive-pairs]".into());
    }
    let report = evaluate(&input, pairs)?;
    if output == "-" {
        println!("{report:#}");
    } else {
        let mut file = fs::File::create_new(output)?;
        writeln!(file, "{report:#}")?;
        println!("{}", report["summary"]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_two_complete_archetypes_and_reject_train_overlap() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let root = project_root();
        let mut model = initial(&root, &c).unwrap();
        let decks = split(&root, &c, &model).unwrap();
        let counts = FAMILIES.map(|f| decks.values().filter(|(family, _)| family == f).count());
        assert_eq!(counts, [6, 2]);
        model.signature.push('1');
        assert!(split(&root, &c, &model).is_err());
        model.signature.pop();
        model.train.push(HOLDOUT[0]);
        assert!(split(&root, &c, &model).is_err());
    }

    fn win(seat: usize) -> Finish {
        (
            Outcome {
                winner: Some(seat),
                reason: Reason::Prizes,
            },
            [0; 2],
        )
    }

    #[test]
    fn a_timeout_or_cutoff_drops_both_games_even_if_zero_won() {
        let mut s = Stats::default();
        s.record([win(0), (win(1).0, [1, 2])]);
        s.record([
            win(0),
            (
                Outcome {
                    winner: None,
                    reason: Reason::StepLimit,
                },
                [0; 2],
            ),
        ]);
        let v = s.report();
        assert_eq!(v["valid_games"], 0);
        assert_eq!(v["invalid_pairs"], 2);
        assert_eq!(v["timeouts_by_policy"], json!([2, 1]));
        assert!(v["win_rate"].is_null());
        assert_eq!(v["paired_margin_ci95"], json!([-1., 1.]));
    }

    #[test]
    fn paired_margin_follows_the_policy_in_both_seats() {
        let mut s = Stats::default();
        for _ in 0..100 {
            s.record([win(0), win(1)]);
        }
        let mut rest = Stats::default();
        rest.record([win(0), win(0)]);
        rest.record(
            [(
                Outcome {
                    winner: None,
                    reason: Reason::Simultaneous,
                },
                [0; 2],
            ); 2],
        );
        s.merge(&rest);
        let v = s.report();
        assert_eq!(v["valid_pairs"], 102);
        assert_eq!(v["wins"], 201);
        assert_eq!(v["losses"], 1);
        assert_eq!(v["draws"], 2);
        assert_eq!(v["paired_margin"], json!(200. / 204.));
        assert!(v["paired_margin_ci95"][0].as_f64().unwrap() > 0.);
    }
}
