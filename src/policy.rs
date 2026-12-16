//! Baselines receive exactly the same public information as remote agents.
mod watchdog;
pub use watchdog::Watchdog;

use crate::{
    cards::{Card, Catalog, Effect, Kind, Trainer},
    game::{Action, Game, Observation, Outcome},
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::thread;

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    Random,
    Greedy,
}
impl std::str::FromStr for Policy {
    type Err = String;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "random" => Ok(Self::Random),
            "greedy" => Ok(Self::Greedy),
            _ => Err("expected greedy or random".into()),
        }
    }
}
// A repeatable transfer must make progress under a stateless policy.
// Move Energy toward the Active Spot and damage toward the Bench.
// Human players and external clients keep every legal direction.
fn reverse_transfer(
    power: Option<crate::mechanics::Power>,
    slot: usize,
    source: usize,
    target: usize,
    index: usize,
) -> bool {
    use crate::{links::Link, mechanics::Power};
    match power {
        Some(Power::Link(Link::SolarTransfer)) => source < target,
        Some(Power::Link(Link::BubbleGathering)) => target < slot,
        // These powers encode the damaged source slot in index.
        Some(Power::Link(Link::StrangeBehavior | Link::RocketBrain)) => target < index,
        _ => false,
    }
}
impl Policy {
    pub fn choose(self, catalog: &Catalog, obs: &Observation<'_>, rng: &mut impl Rng) -> usize {
        self.choose_cards(&catalog.cards, obs, rng)
    }

    fn choose_cards(self, cards: &[Card], obs: &Observation<'_>, rng: &mut impl Rng) -> usize {
        match self {
            Self::Random => return rng.gen_range(0..obs.actions.len()),
            Self::Greedy => {}
        }
        let p = &obs.boards[obs.actor];
        let q = &obs.boards[1 - obs.actor];
        let score = |a: &Action| -> i32 {
            use Action::*;
            match *a {
                Dismiss { slot } => {
                    if slot == 0 && p.field.len() > 1 {
                        1
                    } else {
                        -5
                    }
                }
                Borrow { source, attack, .. } => {
                    10 + i32::from(cards[source].stats().attacks[attack].damage)
                }
                Machine => 30,
                // Repeating Academy without a follow-up draw simply redraws
                // the same card and can lock both greedy policies indefinitely.
                UseStadium
                    if obs.stadium.is_some_and(|(_, id)| {
                        matches!(
                            cards[id].kind,
                            Kind::Stadium(crate::mechanics::Stadium::Academy)
                        )
                    }) && !p
                        .active_powers
                        .iter()
                        .flatten()
                        .any(|power| matches!(power, crate::mechanics::Power::Restart)) =>
                {
                    -1
                }
                Stadium { .. } | PairStadium { .. } | UseStadium => 530,
                Equip { slot, .. } => 500 - slot as i32,
                Resolve { slot, .. } => 100 - slot as i32,
                Skip => 0,
                Power {
                    slot,
                    source,
                    target,
                    index,
                    ..
                } if reverse_transfer(
                    cards[p.field[slot].top()].stats().power,
                    slot,
                    source,
                    target,
                    index,
                ) =>
                {
                    -1000
                }
                Power { slot, count, .. } => match cards[p.field[slot].top()].stats().power {
                    Some(
                        crate::mechanics::Power::Bomb
                        | crate::mechanics::Power::Magnet
                        | crate::mechanics::Power::Blower
                        | crate::mechanics::Power::Poison,
                    ) => -1,
                    Some(crate::mechanics::Power::Recycle)
                        if p.field.len() == 1 || p.deck_count <= 3 =>
                    {
                        -1
                    }
                    Some(crate::mechanics::Power::Squawk) if obs.hand.len() >= 4 => -1,
                    _ => 390 + count as i32,
                },
                Copy { attack, .. } => {
                    10 + i32::from(cards[q.field[0].top()].stats().attacks[attack].damage)
                }
                First { go_first } => i32::from(!go_first),
                Place { hand } => 500 + cards[obs.hand[hand]].stats().hp as i32,
                Ready | StopSearch => 0,
                Pick { card } => {
                    match &cards[card].kind {
                        Kind::Pokemon(s) => {
                            i32::from(s.hp)
                                + if s.evolves_from.as_ref().is_some_and(|n| {
                                    p.field.iter().any(|u| &cards[u.top()].name == n)
                                }) {
                                    300
                                } else {
                                    0
                                }
                        }
                        _ => 10,
                    }
                }
                Ultra { discard, .. } => {
                    if p.field.len() < 3 {
                        220 - 50
                            * discard
                                .iter()
                                .filter(|&&i| matches!(cards[obs.hand[i]].kind, Kind::Energy(_)))
                                .count() as i32
                    } else {
                        -1
                    }
                }
                Bonus { draw } => draw as i32,
                Promote { slot } => {
                    let unit = &p.field[slot];
                    i32::from(obs.max_hp[obs.actor][slot].saturating_sub(unit.damage))
                        + unit.energy.len() as i32 * 90
                }
                Evolve { slot, .. } => 800 - i32::try_from(slot).unwrap(),
                Play { hand, target, .. } => {
                    let Kind::Trainer(t) = cards[obs.hand[hand]].kind else {
                        unreachable!()
                    };
                    match t {
                        Trainer::Turo => -1,
                        Trainer::Nurse | Trainer::Potion => 550 + i32::from(p.field[target].damage),
                        Trainer::Switch if p.field[0].status.special.is_some() => 450,
                        Trainer::Switch | Trainer::EnergySwitch => -1,
                        Trainer::Research | Trainer::Carmine
                            if obs.hand.len() > 4 || p.deck_count < 10 =>
                        {
                            -1
                        }
                        Trainer::Boss | Trainer::Catcher => {
                            let hp = |i: usize| {
                                let u = &q.field[i];
                                obs.max_hp[1 - obs.actor][i].saturating_sub(u.damage)
                            };
                            if hp(target) < hp(0) {
                                400 - i32::from(hp(target))
                            } else {
                                -1
                            }
                        }
                        Trainer::Judge if obs.hand.len() >= 4 => -1,
                        Trainer::Draw3 if p.deck_count < 5 => -1,
                        Trainer::Hammer => 700,
                        _ => 350,
                    }
                }
                Attach { hand, slot } => {
                    let unit = &p.field[slot];
                    let after = [&unit.energy[..], &[obs.hand[hand]]].concat();
                    let holder = crate::special::Holder::new(
                        &cards[unit.top()],
                        p.prize_count > q.prize_count,
                    );
                    let useful = unit.improves_cost(cards, &after, holder);
                    300 + i32::from(useful) * 100 + i32::from(slot == 0) * 50
                        - unit.energy.len() as i32
                }
                Attack { attack, .. } => {
                    let m = &cards[p.field[0].top()].stats().attacks[attack];
                    let bonus = match m.effect {
                        Effect::Scale(..) => obs.attack_info[attack]
                            .scaled_damage
                            .unwrap_or(m.damage)
                            .saturating_sub(m.damage),
                        Effect::Chain(n) | Effect::Aim(n) => n,
                        Effect::Arc(n) => n * u16::from(q.field.len() > 1),
                        Effect::Volley(n) => n * q.field.len() as u16,
                        Effect::Splash(n) => n * (q.field.len() - 1) as u16,
                        Effect::Lunar
                            if !p
                                .field
                                .iter()
                                .skip(1)
                                .any(|u| cards[u.top()].name == "Lunatone") =>
                        {
                            return -1
                        }
                        Effect::CoinBonus(x) => x / 2,
                        Effect::FlipDamage(n, x) => n * x / 2,
                        Effect::Counters(n) => n * (p.field[0].damage / 10),
                        Effect::Inflict(..) => 20,
                        _ => 0,
                    };
                    10 + i32::from(m.damage + bonus)
                }
                Retreat { .. } => -1,
                End => 0,
            }
        };
        obs.actions
            .iter()
            .enumerate()
            .max_by_key(|(_, a)| (score(a), rng.gen::<u32>()))
            .unwrap()
            .0
    }
}
fn workers() -> usize {
    thread::available_parallelism()
        .map_or(1, usize::from)
        .min(16)
}

/// Run independent groups of games in parallel. Joining in input order keeps
/// tie breaking and report order stable, even on machines with fewer cores.
pub fn parallel_map<T: Send, R: Send>(
    jobs: impl IntoIterator<Item = T>,
    run: impl Fn(T) -> R + Sync,
) -> Vec<R> {
    let mut jobs = jobs.into_iter();
    let mut results = Vec::new();
    let limit = workers();
    thread::scope(|scope| {
        let run = &run;
        while let Some(first) = jobs.next() {
            let tasks: Vec<_> = jobs
                .by_ref()
                .take(limit - 1)
                .map(|job| scope.spawn(move || run(job)))
                .collect();
            results.push(run(first));
            results.extend(tasks.into_iter().map(|t| t.join().unwrap()));
        }
    });
    results
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub games: u32,
    pub wins: [u32; 2],
    pub draws: u32,
    pub truncated: u32,
    pub steps: u64,
    pub turns: u64,
    #[serde(skip_serializing_if = "no_timeouts")]
    pub ai_timeouts: [u64; 2],
}
fn no_timeouts(counts: &[u64; 2]) -> bool {
    *counts == [0; 2]
}
pub fn play(catalog: &Catalog, game: &mut Game<'_>, policies: [Policy; 2], seed: u64) -> Outcome {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xda92efc6733e435b);
    let mut watchdog = Watchdog::new(catalog);
    while game.outcome().is_none() {
        watchdog
            .step(game, policies[game.actor()], &mut rng)
            .expect("self-play is controlled by policies only");
    }
    game.outcome().unwrap()
}
pub fn batch(
    catalog: &Catalog,
    decks: [&crate::Deck; 2],
    policies: [Policy; 2],
    seed: u64,
    limit: u32,
    games: u32,
) -> Result<Summary, String> {
    if games == 0 {
        return Err("games must be positive".into());
    }
    let deal = Game::prepare(catalog, decks, limit)?;
    let lanes = games.min(workers() as u32);
    let mut total = Summary {
        games,
        ..Summary::default()
    };
    for part in parallel_map(0..lanes, |lane| {
        let mut s = Summary::default();
        for n in (lane..games).step_by(lanes as usize) {
            let seed = seed.wrapping_add(u64::from(n));
            let mut g = deal(seed);
            let outcome = play(catalog, &mut g, policies, seed);
            match outcome.winner {
                Some(i) => s.wins[i] += 1,
                None if outcome.reason == crate::game::Reason::StepLimit => s.truncated += 1,
                None => s.draws += 1,
            }
            s.steps += u64::from(g.steps());
            s.turns += u64::from(g.turn());
            for (sum, n) in s.ai_timeouts.iter_mut().zip(g.ai_timeouts()) {
                *sum += u64::from(n);
            }
        }
        s
    }) {
        for i in 0..2 {
            total.wins[i] += part.wins[i];
            total.ai_timeouts[i] += part.ai_timeouts[i];
        }
        total.draws += part.draws;
        total.truncated += part.truncated;
        total.steps += part.steps;
        total.turns += part.turns;
    }
    Ok(total)
}
