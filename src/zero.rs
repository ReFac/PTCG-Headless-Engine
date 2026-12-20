//! A masked softmax policy trained only on terminal results. The scorer receives
//! a subset of the actor's observation, never the game, seed, or either deck.
use crate::{
    cards::{Card, Kind},
    game::{Observation, Reason, Unit},
    policy::Policy,
    Action, Game,
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub const WIDTH: usize = 64;
pub type Vector = [f32; WIDTH];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    action: [f32; 32],
    context: [f32; 32],
}

impl Weights {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Model {
            weights: Weights,
        }
        let model: Model = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        model.weights.validate()?;
        Ok(model.weights)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self
            .vector()
            .iter()
            .any(|x| !x.is_finite() || x.abs() > 12.)
        {
            return Err("invalid zero policy weights".into());
        }
        Ok(())
    }
    pub fn vector(&self) -> Vector {
        let mut v = [0.; WIDTH];
        v[..32].copy_from_slice(&self.action);
        v[32..].copy_from_slice(&self.context);
        v
    }
    pub fn from_vector(v: Vector) -> Self {
        Self {
            action: v[..32].try_into().unwrap(),
            context: v[32..].try_into().unwrap(),
        }
    }

    pub fn choose(&self, cards: &[Card], obs: &Observation<'_>, rng: &mut impl Rng) -> usize {
        let a = obs.actor;
        let v = Visible {
            cards,
            hand: obs.hand,
            own: obs.boards[a].field,
            foe: obs.boards[1 - a].field,
        };
        draw(&self.vector(), &v, &obs.actions, rng, None, &mut Vec::new())
    }
}

pub(crate) struct Visible<'a> {
    pub cards: &'a [Card],
    pub hand: &'a [usize],
    pub own: &'a [Unit],
    pub foe: &'a [Unit],
}

// Sparse feature coordinates. Choice of sign and importance is learned,
// including the preference between playing an action and ending the turn.
#[derive(Default)]
struct Features {
    keys: [u8; 10],
    values: [f32; 10],
    len: usize,
    mass: f32,
}
impl Features {
    #[inline]
    fn push(&mut self, key: u8, value: f32) {
        if value != 0. {
            self.keys[self.len] = key;
            self.values[self.len] = value;
            self.len += 1;
        }
    }
    #[inline]
    fn add(&self, gradient: &mut Vector, scale: f32) {
        for i in 0..self.len {
            gradient[self.keys[i] as usize] += scale * self.values[i];
        }
    }
    fn card(&mut self, v: &Visible<'_>, id: usize) {
        let c = &v.cards[id];
        match &c.kind {
            Kind::Pokemon(s) => {
                self.push(32, 1.);
                self.push(33, s.hp as f32 / 200.);
                self.push(34, s.power.is_some() as u8 as f32);
                self.push(35, c.basic() as u8 as f32);
                self.push(36, s.attacks.iter().any(|m| m.cost.len() <= 1) as u8 as f32);
                self.push(
                    37,
                    v.own
                        .iter()
                        .any(|u| s.evolves_from.as_ref() == Some(&v.cards[u.top()].name))
                        as u8 as f32,
                );
                self.push(38, v.own.iter().any(|u| u.top() == id) as u8 as f32);
            }
            Kind::Energy(_) | Kind::Special(_) => self.push(39, 1.),
            Kind::Trainer(t) if t.supporter() => self.push(40, 1.),
            _ => self.push(41, 1.),
        }
    }
    fn attack(&mut self, v: &Visible<'_>, id: usize, attack: usize) {
        let s = v.cards[id].stats();
        let m = &s.attacks[attack];
        let dmg = m.damage as f32;
        self.push(42, dmg / 150.);
        self.push(43, m.cost.len() as f32 / 3.);
        if let Some(u) = v.foe.first() {
            let them = v.cards[u.top()].stats();
            let weak = them.weakness == Some(s.element);
            self.push(44, weak as u8 as f32);
            self.push(
                45,
                (dmg * if weak { 2. } else { 1. } >= them.hp.saturating_sub(u.damage) as f32) as u8
                    as f32,
            );
        }
    }
    #[inline]
    fn new(v: &Visible<'_>, a: &Action) -> Self {
        use Action::*;
        let mut f = Self::default();
        let hand = v.hand.len() as f32 / 6.;
        let k = match *a {
            First { go_first } => {
                if go_first {
                    0
                } else {
                    1
                }
            }
            Place { hand: i } => {
                f.card(v, v.hand[i]);
                f.push(46, v.own.len() as f32 / 5.);
                if v.own.is_empty() {
                    2
                } else {
                    3
                }
            }
            Ready => 4,
            Bonus { draw } => {
                f.push(47, draw as f32 / 3.);
                5
            }
            Promote { slot } | Retreat { slot, .. } => {
                let u = &v.own[slot];
                let s = v.cards[u.top()].stats();
                f.push(48, s.hp.saturating_sub(u.damage) as f32 / 200.);
                f.push(49, u.energy.len() as f32 / 3.);
                f.push(
                    50,
                    s.attacks.iter().any(|m| m.cost.len() <= u.energy.len()) as u8 as f32,
                );
                if matches!(a, Retreat { .. }) {
                    f.push(51, v.own[0].damage as f32 / 150.);
                    6
                } else {
                    7
                }
            }
            Evolve { slot, .. } => {
                f.push(52, (slot == 0) as u8 as f32);
                8
            }
            Attach { hand: i, slot } => {
                let u = &v.own[slot];
                let s = v.cards[u.top()].stats();
                f.push(53, (slot == 0) as u8 as f32);
                f.push(54, u.energy.len() as f32 / 3.);
                f.push(55, s.hp.saturating_sub(u.damage) as f32 / 200.);
                let energy = &v.cards[v.hand[i]];
                f.push(
                    56,
                    matches!(energy.kind,Kind::Energy(e) if e==s.element) as u8 as f32,
                );
                f.push(
                    57,
                    s.attacks.iter().any(|m| m.cost.len() == 1 + u.energy.len()) as u8 as f32,
                );
                f.push(
                    58,
                    s.attacks.iter().map(|m| m.damage).max().unwrap_or(0) as f32 / 150.,
                );
                9
            }
            Play { hand: i, .. } => {
                f.push(59, hand);
                match v.cards[v.hand[i]].kind {
                    Kind::Trainer(t) if t.supporter() => {
                        f.push(60, hand);
                        10
                    }
                    Kind::Trainer(t) if t.searches() => 11,
                    _ => 12,
                }
            }
            Ultra { .. } => 13,
            Stadium { .. } | PairStadium { .. } => 14,
            UseStadium => 15,
            Equip { slot, .. } => {
                f.push(61, (slot == 0) as u8 as f32);
                16
            }
            Attack { attack, .. } => {
                f.attack(v, v.own[0].top(), attack);
                17
            }
            Copy { attack, .. } => {
                f.attack(v, v.foe[0].top(), attack);
                18
            }
            Borrow { source, attack, .. } => {
                f.attack(v, source, attack);
                19
            }
            Machine => 20,
            Pick { card } => {
                f.card(v, card);
                21
            }
            StopSearch => 22,
            Resolve { slot, .. } => {
                f.push(62, (slot == 0) as u8 as f32);
                if let Some(u) = v.foe.get(slot) {
                    f.push(63, u.damage as f32 / 150.);
                }
                23
            }
            Skip => 24,
            End => 25,
            Dismiss { .. } => 26,
            Power {
                slot,
                source,
                target,
                count,
                ..
            } => {
                f.push(27, count as f32 / 3.);
                f.push(28, (slot == 0) as u8 as f32);
                f.push(29, (target == 0) as u8 as f32);
                f.push(30, (target < source) as u8 as f32);
                31
            }
        };
        f.push(k, 1.);
        f
    }
}

fn draw(
    w: &Vector,
    v: &Visible<'_>,
    actions: &[Action],
    rng: &mut impl Rng,
    gradient: Option<&mut Vector>,
    buf: &mut Vec<Features>,
) -> usize {
    if actions.len() == 1 {
        return 0;
    }
    buf.clear();
    let mut max = f32::NEG_INFINITY;
    for a in actions {
        let mut x = Features::new(v, a);
        for j in 0..x.len {
            x.mass += w[x.keys[j] as usize] * x.values[j];
        }
        max = max.max(x.mass);
        buf.push(x);
    }
    let mut total = 0.;
    for x in buf.iter_mut() {
        x.mass = (x.mass - max).exp();
        total += x.mass;
    }
    let mut threshold = rng.gen::<f32>() * total;
    let index = buf
        .iter()
        .position(|x| {
            threshold -= x.mass;
            threshold < 0.
        })
        .unwrap_or_else(|| buf.iter().position(|x| x.mass > 0.).unwrap());
    if let Some(g) = gradient {
        buf[index].add(g, 1.);
        for x in buf {
            x.add(g, -x.mass / total);
        }
    }
    index
}

#[derive(Clone, Copy)]
pub enum Opponent<'a> {
    Greedy,
    Frozen(&'a Vector),
}
pub struct Rollout {
    pub reward: i8,
    pub steps: u32,
    pub gradient: Vector,
}

/// Only built-in bounded local scorers. Do not dispatch user callbacks here.
pub fn rollout(
    mut game: Game<'_>,
    seat: usize,
    w: &Vector,
    other: Opponent<'_>,
    seed: u64,
    budget: Duration,
    train: bool,
) -> Result<Rollout, Reason> {
    let mut ours = ChaCha8Rng::seed_from_u64(seed ^ 0xad23773ce8a00723);
    let mut theirs = ChaCha8Rng::seed_from_u64(seed ^ 0x4a18c2e2199e5b35);
    let mut gradient = [0.; WIDTH];
    let mut buf = Vec::new();
    let mut turn = 0;
    let mut spent = [Duration::ZERO; 2];
    while game.outcome().is_none() {
        let a = game.actor();
        if game.turn() != turn {
            turn = game.turn();
            spent = [Duration::ZERO; 2];
        }
        let start = Instant::now();
        let action = if a != seat && matches!(other, Opponent::Greedy) {
            let mut obs = game.observe();
            let index = Policy::Greedy.choose(game.catalog(), &obs, &mut theirs);
            obs.actions.swap_remove(index)
        } else {
            let mut actions = game.legal();
            let view = game.zero_view();
            let index = if a == seat {
                draw(
                    w,
                    &view,
                    &actions,
                    &mut ours,
                    train.then_some(&mut gradient),
                    &mut buf,
                )
            } else {
                let Opponent::Frozen(weights) = other else {
                    unreachable!()
                };
                draw(weights, &view, &actions, &mut theirs, None, &mut buf)
            };
            actions.swap_remove(index)
        };
        spent[a] += start.elapsed();
        if spent[a] >= budget {
            game.timeout_ai_turn().expect("AI-controlled match");
            return Err(Reason::Time);
        }
        game.apply(action);
    }
    let out = game.outcome().unwrap();
    match out.reason {
        Reason::Prizes
        | Reason::EmptyField
        | Reason::DeckOut
        | Reason::VictorySymbol
        | Reason::Simultaneous => Ok(Rollout {
            reward: out.reward()[seat],
            steps: game.steps(),
            gradient,
        }),
        _ => Err(out.reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalog, Deck};

    #[test]
    fn initial_policy_is_uniform_and_gradient_is_derivative_of_log_probability() {
        let view = Visible {
            cards: &[],
            hand: &[],
            own: &[],
            foe: &[],
        };
        let actions = [
            Action::First { go_first: true },
            Action::First { go_first: false },
        ];
        let mut w = Weights::default().vector();
        assert_eq!(w, [0.; WIDTH]);
        let mut buf = Vec::new();
        let mut g = [0.; WIDTH];
        let mut rng = ChaCha8Rng::seed_from_u64(123);
        draw(&w, &view, &actions, &mut rng, None, &mut buf);
        assert_eq!([buf[0].mass, buf[1].mass], [1., 1.]);
        w[0] = 0.73;
        w[1] = -0.25;
        let i = draw(&w, &view, &actions, &mut rng, Some(&mut g), &mut buf);
        let log_p = |delta: f32| {
            let scores = [w[0] + delta, w[1]];
            scores[i] - (scores[0].exp() + scores[1].exp()).ln()
        };
        let numeric = (log_p(0.001) - log_p(-0.001)) / 0.002;
        assert!((g[0] - numeric).abs() < 0.0002);
        assert!((g[1] + numeric).abs() < 0.0002);
        assert_eq!(g[2..], [0.; WIDTH - 2]);
        let old = g;
        draw(&w, &view, &actions[..1], &mut rng, Some(&mut g), &mut buf);
        assert_eq!(g, old);
        for x in [f32::NAN, f32::INFINITY, -12.1, 12.1] {
            w[0] = x;
            assert!(Weights::from_vector(w).validate().is_err());
        }
    }

    #[test]
    fn training_and_public_policy_see_the_same_actions_and_make_the_same_decisions() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let decks: [Deck; 2] = [
            include_str!("../decks/fuzhou/05.json"),
            include_str!("../decks/fuzhou/08.json"),
        ]
        .map(|data| serde_json::from_str(data).unwrap());
        let deal = Game::prepare(&c, [&decks[0], &decks[1]], 1024).unwrap();
        let w = std::array::from_fn(|i| ((i as i32 % 7) - 3) as f32 * 0.63);
        let policy = Policy::Zero(Weights::from_vector(w));
        let mut buf = Vec::new();
        for seed in 0..8 {
            let mut game = deal(seed);
            let mut scorer = ChaCha8Rng::seed_from_u64(seed);
            let mut public = scorer.clone();
            let mut gradient = [0.; WIDTH];
            while game.outcome().is_none() {
                let obs = game.observe();
                let mut actions = game.legal();
                let view = game.zero_view();
                assert_eq!(actions, obs.actions);
                assert_eq!(view.hand, obs.hand);
                assert_eq!(view.own.len(), obs.boards[obs.actor].field.len());
                assert_eq!(view.foe.len(), obs.boards[1 - obs.actor].field.len());
                if game.turn() == 0 {
                    assert!(view.foe.is_empty());
                }
                let i = draw(
                    &w,
                    &view,
                    &actions,
                    &mut scorer,
                    Some(&mut gradient),
                    &mut buf,
                );
                assert_eq!(i, policy.choose(&c, &obs, &mut public));
                game.apply(actions.swap_remove(i));
            }
            assert!(gradient.iter().all(|x| x.is_finite()));
            assert_eq!(scorer.gen::<u64>(), public.gen::<u64>());
        }
        let pair = Opponent::Frozen(&w);
        let run = |budget, train| rollout(deal(0), 0, &w, pair, 0, budget, train);
        assert!(matches!(run(Duration::ZERO, true), Err(Reason::Time)));
        let a = run(Duration::from_secs(10), true).unwrap();
        let b = run(Duration::from_secs(10), false).unwrap();
        assert_eq!((a.reward, a.steps), (b.reward, b.steps));
        assert_ne!(a.gradient, [0.; WIDTH]);
        assert_eq!(b.gradient, [0.; WIDTH]);
        let short = Game::new(&c, [&decks[0], &decks[1]], 0, 1).unwrap();
        assert!(matches!(
            rollout(short, 0, &w, pair, 0, Duration::from_secs(10), true),
            Err(Reason::StepLimit)
        ));
    }
}
