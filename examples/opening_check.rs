//! Isolate the seven-card starter bandit. All later actions use frozen battle.json.
//! cargo run --locked --release --example opening_check > reports/training/model-audit/opening.json
use cardlab::{
    cards::{Attack, Element, Kind},
    game::{Observation, Reason},
    library::project_root,
    policy::Policy,
    Action, Catalog, Deck, Game, Phase,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs, thread,
    time::{Duration, Instant},
};

const DEALS: usize = 3840;
const LIMIT: u32 = 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct Arm {
    success: u32,
    visits: u32,
}
#[derive(Deserialize)]
struct Bandit {
    train_ranks: Vec<Vec<usize>>,
    arms: BTreeMap<String, Arm>,
}

// Same six cases and Laplace smoothing as tools/opener_ai.py. Only the
// player's seven cards are visible. Kind::Energy excludes special energies.
fn context(attacks: &[Attack], energies: &[Element]) -> &'static str {
    if attacks.iter().any(|a| a.cost.is_empty()) {
        return "free";
    }
    let mut singles = attacks
        .iter()
        .filter(|a| a.cost.len() == 1)
        .map(|a| a.cost[0]);
    if singles.clone().next().is_none() {
        "multi_or_none"
    } else if singles.clone().any(|e| e == Element::Colorless) {
        if energies.is_empty() {
            "colorless_without_energy"
        } else {
            "colorless_with_energy"
        }
    } else if singles.any(|e| energies.contains(&e)) {
        "typed_match"
    } else {
        "typed_missing"
    }
}

impl Bandit {
    fn choose(&self, c: &Catalog, obs: &Observation, rng: &mut impl Rng) -> Option<usize> {
        let energies: Vec<_> = obs
            .hand
            .iter()
            .filter_map(|&i| match c.cards[i].kind {
                Kind::Energy(e) => Some(e),
                _ => None,
            })
            .collect();
        obs.actions
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                let Action::Place { hand } = *a else {
                    return None;
                };
                let card = &c.cards[obs.hand[hand]];
                if !card.basic() {
                    return None;
                }
                let arm = &self.arms[context(&card.stats().attacks, &energies)];
                let score = (arm.success + 1) as f64 / (arm.visits + 2) as f64;
                Some((i, score, rng.gen::<u64>()))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)))
            .map(|t| t.0)
    }
}

struct Trial {
    reward: [i8; 2],
    second: usize,
    attacked_second_turn: bool,
    changed: bool,
}

struct Arena<'a> {
    catalog: &'a Catalog,
    base: Policy,
    opener: &'a Bandit,
}

impl Arena<'_> {
    fn play(
        &self,
        mut g: Game,
        decks: [&Deck; 2],
        seed: u64,
        override_seat: Option<usize>,
    ) -> Result<Trial, &'static str> {
        // A fixed RNG per physical seat makes the untreated replay identical
        // until a starter changes, even when the bandit breaks a tie.
        let mut streams =
            [0x33d8_8472, 0x1173_7851].map(|mask| ChaCha8Rng::seed_from_u64(seed ^ mask));
        let mut tie = ChaCha8Rng::seed_from_u64(seed ^ 0x4cf7_0882);
        let (mut second, mut changed, mut attacked) = (None, false, false);
        let mut turn = 0;
        let mut spent = [Duration::ZERO; 2];
        while g.outcome().is_none() {
            let obs = g.observe();
            let seat = obs.actor;
            if obs.turn != turn {
                turn = obs.turn;
                spent = [Duration::ZERO; 2];
            }
            let start = Instant::now();
            let mut action = self.base.choose(self.catalog, &obs, &mut streams[seat]);
            if obs.phase == Phase::Setup && obs.boards[seat].field.is_empty() {
                second = obs.first.map(|f| 1 - f);
                if override_seat == Some(seat) {
                    if let Some(choice) = self.opener.choose(self.catalog, &obs, &mut tie) {
                        let id = |index: usize| match obs.actions[index] {
                            Action::Place { hand } => Some(obs.hand[hand]),
                            _ => None,
                        };
                        // Moving a different copy of the same card can reorder
                        // the hand. Keep the control copy for an identical pick.
                        if id(action) != id(choice) {
                            changed = true;
                            action = choice;
                        }
                    }
                }
            }
            spent[seat] += start.elapsed();
            if spent[seat] > TIMEOUT {
                return Err("timeout");
            }
            attacked |= turn == 2
                && Some(seat) == second
                && matches!(
                    obs.actions[action],
                    Action::Attack { .. } | Action::Borrow { .. } | Action::Machine
                );
            g.step(action).map_err(|_| "illegal")?;
        }
        let end = g.outcome().unwrap();
        if end.reason == Reason::StepLimit {
            return Err("step_limit");
        }
        if !matches!(
            end.reason,
            Reason::Prizes
                | Reason::EmptyField
                | Reason::VictorySymbol
                | Reason::DeckOut
                | Reason::Simultaneous
        ) {
            return Err("unexpected_outcome");
        }
        g.audit(decks).map_err(|_| "inventory")?;
        Ok(Trial {
            reward: end.reward(),
            second: second.ok_or("no_starter")?,
            attacked_second_turn: attacked,
            changed,
        })
    }
}

fn stats(values: &[f64]) -> Value {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let half =
        1.96 * (values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n * (n - 1.))).sqrt();
    json!({"mean":mean,"normal_ci95":[mean-half,mean+half]})
}

fn run(
    region: &str,
    folder: &str,
    ranks: Vec<usize>,
    opener: &Bandit,
    seed: u64,
) -> Result<Value, String> {
    let c = Catalog::standard(region, Default::default())?;
    let arena = Arena {
        catalog: &c,
        base: "trained".parse()?,
        opener,
    };
    let mut lists = Vec::new();
    for i in &ranks {
        let file = project_root().join(format!("decks/{folder}/{i:02}.json"));
        let raw = fs::read(file).map_err(|e| e.to_string())?;
        let deck = c.normalize_deck(&serde_json::from_slice(&raw).map_err(|e| e.to_string())?)?;
        c.validate(&deck)?;
        lists.push(deck);
    }
    let n = lists.len();
    assert!(DEALS.is_multiple_of(2 * n));
    let one = |j: usize| {
        // Alternate mirrors and distinct ranks. Balance both seats per cycle.
        let a = (j / 2) % n;
        let b = if j.is_multiple_of(2) {
            a
        } else {
            (a + 1 + (j / (2 * n)) % (n - 1)) % n
        };
        let decks = [&lists[a], &lists[b]];
        let start = Game::prepare(&c, decks, LIMIT).expect("validated");
        let seed = seed + j as u64;
        let group = [None, Some(0), Some(1)].map(|seat| arena.play(start(seed), decks, seed, seat));
        (seed, [ranks[a], ranks[b]], group)
    };
    let groups: Vec<_> = thread::scope(|s| {
        let workers: Vec<_> = (0..4)
            .map(|k| {
                let one = &one;
                s.spawn(move || (k..DEALS).step_by(4).map(one).collect::<Vec<_>>())
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    let mut invalid = BTreeMap::<_, usize>::new();
    let mut excluded = vec![];
    let mut scores = vec![];
    let mut wins = [0; 3];
    let mut changed = [0; 2];
    let mut second_win_delta = vec![];
    let mut second_attack_delta = vec![];
    let mut attacks = [0; 2];
    for (deal, pair, group) in groups {
        for reason in group.iter().filter_map(|r| r.as_ref().err()) {
            *invalid.entry(*reason).or_default() += 1;
        }
        let [Ok(control), Ok(left), Ok(right)] = group else {
            excluded.push(json!({"seed":deal.to_string(), "ranks":pair,
                "errors_control_left_right":group.each_ref().map(|r|r.as_ref().err())}));
            continue;
        };
        let swap = [&left, &right];
        let mut sum = 0.;
        let seat = control.second;
        for (i, t) in swap.iter().enumerate() {
            assert_eq!(t.second, seat);
            if !t.changed {
                assert_eq!(t.reward, control.reward);
                assert_eq!(t.attacked_second_turn, control.attacked_second_turn);
            }
            let reward = t.reward[i];
            sum += (1. + f64::from(reward)) * 0.5;
            wins[(1 - reward) as usize] += 1;
            changed[usize::from(i == seat)] += usize::from(t.changed);
        }
        scores.push(sum * 0.5);
        attacks[0] += usize::from(control.attacked_second_turn);
        attacks[1] += usize::from(swap[seat].attacked_second_turn);
        second_attack_delta.push(
            f64::from(swap[seat].attacked_second_turn) - f64::from(control.attacked_second_turn),
        );
        second_win_delta.push(f64::from(swap[seat].reward[seat] - control.reward[seat]) * 0.5);
    }
    if scores.len() < 2 {
        return Err("insufficient valid deals".into());
    }
    Ok(
        json!({"region":region,"ranks":ranks,"seed_start":seed.to_string(),"valid_triples":scores.len(),
        "invalid_triples":DEALS-scores.len(),"individual_errors":invalid,"excluded":excluded,"wins_draws_losses":wins,
        "score_bounds_including_invalid":[scores.iter().sum::<f64>()/DEALS as f64,
            (scores.iter().sum::<f64>()+excluded.len() as f64)/DEALS as f64],
        "changed_starter_first_second":changed,"swapped_score":stats(&scores),
        "going_second_attack_count_control_bandit":attacks,
        "going_second_attack_rate_delta":stats(&second_attack_delta),"going_second_score_delta":stats(&second_win_delta)}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bandit: Bandit =
        serde_json::from_slice(&fs::read(project_root().join("models/opener.json"))?)?;
    let holdout: Vec<_> = (1..=32)
        .filter(|r| !bandit.train_ranks.iter().flatten().any(|t| t == r))
        .collect();
    assert_eq!(holdout, [2, 10, 14, 21, 25, 29]);
    let results = [
        run("zh-CN", "fuzhou", holdout, &bandit, 0x6fb9_1011_0000_0000)?,
        run(
            "en",
            "en-event",
            (1..=32).collect(),
            &bandit,
            0x6fb9_1012_0000_0000,
        )?,
    ];
    let report = json!({"comparison":"opener.json overrides only the first Basic selection. Both players otherwise use battle.json. Each deal is run untreated and with the intervention on each seat separately.",
        "groups":"Fuzhou held out from the opener and battle policy, Las Vegas transfer. Half mirrors, half different ranks.",
        "method":"Wins score 1, draws 0.5. Aggregate by deal. Exclude whole triple on any error. Normal 95% intervals are conditional on these deck pools. Attack counts represent declared attacks.",
        "deals_per_region":DEALS,"step_limit":LIMIT,"turn_timeout_ms":TIMEOUT.as_millis(),"results":results});
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardlab::cards::{Effect, Element::*};

    #[test]
    fn six_original_contexts_and_move_priority() {
        let hit = |cost| Attack {
            name: String::new(),
            cost,
            damage: 0,
            effect: Effect::Plain,
        };
        let moves = [
            hit(vec![Fire, Fire]),
            hit(vec![Water]),
            hit(vec![Colorless]),
            hit(vec![]),
        ];
        assert_eq!(context(&[], &[]), "multi_or_none");
        assert_eq!(context(&moves[..1], &[Fire]), "multi_or_none");
        assert_eq!(context(&moves[..2], &[Fire]), "typed_missing");
        assert_eq!(context(&moves[..2], &[Fire, Water]), "typed_match");
        assert_eq!(context(&moves[..3], &[]), "colorless_without_energy");
        assert_eq!(context(&moves[..3], &[Water]), "colorless_with_energy");
        assert_eq!(context(&moves, &[]), "free");
    }
}
