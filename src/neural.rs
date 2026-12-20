//! Joint policy/value network for open-list bot matches. The learned card
//! table is shared between the state encoder and the legal action encoder.
pub mod archetype;
pub mod experts;
mod features;
mod fit;
mod frontier;
mod frontier_tactics;
#[cfg(test)]
pub(crate) use frontier::certified;
pub use frontier::continuation;
pub use frontier::repetition::PolicyLoop;
pub use frontier::{DeckBelief, Frontier, PimcDecision, PimcStop};
pub mod frontier_value;
pub mod season_value;
mod guard;
pub mod hand;
pub mod leaf;
pub mod league;
pub use leaf::LeafMode;
pub mod tokens;
pub use guard::TurnGuard;
mod master;
pub mod mentor;
mod plan;
pub mod planning;
mod playout;
pub mod relations;
mod response;
pub mod rival;
mod search;
mod strategy;
mod tactics;
mod transfer;
pub use master::Master;
pub use plan::DeckPlan;

use crate::{cards::Card, game::Observation, Action, Catalog, Deck};
pub use fit::{Batch, Optimizer, Trajectory};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

const VERSION: &str = "neural-puct-v1";
const H: usize = 128;
const LOGIT_SCALE: f32 = 0.6;
// One shared vector plus nine role-specific offsets per card.
const DECK_ZONE: usize = 9;
const E: usize = H * 10;
const S: usize = features::STATE + 1;
const A: usize = features::ACTION + 1;
// Row-major weights, one contiguous row per input, then the two readouts.
const WA: usize = S * H;
const POLICY: usize = WA + A * H;
const VALUE: usize = POLICY + H;
const TABLE: usize = VALUE + H + 1;
type Hidden = [f32; H];

#[derive(Clone, Serialize, Deserialize)]
pub struct Model {
    format: String,
    pub signature: String,
    pub games: u64,
    pub seed: u64,
    // A cached catalog index is only valid if its card ID still matches.
    tokens: Vec<Option<(String, usize)>>,
    weights: Vec<f32>,
}

struct State {
    x: [f32; S],
    tokens: Vec<(usize, usize, f32)>,
    h: Hidden,
    value: f32,
}
struct Move {
    x: [f32; A],
    tokens: [Option<usize>; 4],
    h: Hidden,
    p: f32,
}
struct Prediction {
    state: State,
    moves: Vec<Move>,
}

#[inline]
fn project<const N: usize>(x: &[f32; N], w: &[f32]) -> Hidden {
    let mut h = [0.; H];
    for (&v, row) in x.iter().zip(w.as_chunks::<H>().0) {
        if v != 0. {
            for i in 0..H {
                h[i] += v * row[i];
            }
        }
    }
    h
}
#[inline]
fn activate(h: &mut Hidden) {
    // Softsign, with derivative (1 - abs(output))^2.
    for v in h {
        *v /= 1. + v.abs();
    }
}

impl Model {
    /// Random, symmetry-breaking hidden weights and zero card vectors.
    /// No old weights, demonstrations, deck ranks or card priorities.
    pub fn fresh(seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut weights = vec![0.; TABLE];
        for w in &mut weights[..POLICY] {
            *w = rng.gen_range(-0.098..0.098);
        }
        for w in &mut weights[POLICY..TABLE - 1] {
            *w = rng.gen_range(-0.045..0.045);
        }
        Self {
            format: VERSION.into(),
            signature: String::new(),
            games: 0,
            seed,
            tokens: vec![],
            weights,
        }
    }
    pub fn for_training(seed: u64, c: &Catalog, decks: &[Deck], signature: String) -> Self {
        let mut m = Self::fresh(seed);
        let ids: BTreeSet<_> = decks.iter().flat_map(|d| d.keys()).collect();
        m.signature = signature;
        m.tokens.resize(c.cards.len(), None);
        for (index, card) in c.cards.iter().enumerate() {
            if ids.contains(&card.id) {
                let pos = m.weights.len();
                m.tokens[index] = Some((card.id.clone(), pos));
                m.weights.resize(pos + E, 0.);
            }
        }
        m
    }
    pub fn parameter_count(&self) -> usize {
        self.weights.len()
    }
    pub fn card_count(&self) -> usize {
        (self.weights.len() - TABLE) / E
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let m: Self = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        m.validate()?;
        Ok(m)
    }
    pub fn validate(&self) -> Result<(), String> {
        let mut off = TABLE;
        for (id, pos) in self.tokens.iter().flatten() {
            if id.is_empty() || *pos != off {
                return Err("invalid card vector table".into());
            }
            off += E;
        }
        if self.format != VERSION
            || off != self.weights.len()
            || self.weights.iter().any(|w| !w.is_finite() || w.abs() > 32.)
        {
            return Err("invalid neural model".into());
        }
        Ok(())
    }
    fn token(&self, cards: &[Card], id: usize) -> Option<usize> {
        let (name, pos) = self.tokens.get(id)?.as_ref()?;
        (cards.get(id)?.id == *name).then_some(*pos)
    }
    fn embed(&self, h: &mut Hidden, pos: usize, zone: usize, scale: f32) {
        let base = &self.weights[pos..pos + H];
        let start = pos + (zone + 1) * H;
        let role = &self.weights[start..start + H];
        for i in 0..H {
            h[i] += scale * (role[i] + 0.25 * base[i]);
        }
    }
    fn state(&self, cards: &[Card], obs: &Observation<'_>) -> State {
        self.deck_state(cards, obs, &[])
    }
    fn deck_state(&self, cards: &[Card], obs: &Observation<'_>, list: &[usize]) -> State {
        let mut x = [0.; S];
        x[..features::STATE].copy_from_slice(&features::state(cards, obs));
        x[S - 1] = 1.;
        let mut h = project(&x, &self.weights[..WA]);
        let mut tokens = Vec::with_capacity(32 + list.len());
        // Use the shared card vector for the registered list. Multiplicity
        // matters. No role offset (e.g. "in hand") applies to the list.
        for group in list.chunk_by(|a, b| a == b) {
            if let Some(pos) = self.token(cards, group[0]) {
                let scale = 0.055 * group.len() as f32;
                for (x, w) in h.iter_mut().zip(&self.weights[pos..]) {
                    *x += scale * w;
                }
                tokens.push((DECK_ZONE, pos, scale));
            }
        }
        let mut add = |zone: usize, id: usize, weight: f32| {
            if let Some(pos) = self.token(cards, id) {
                self.embed(&mut h, pos, zone, weight);
                tokens.push((zone, pos, weight));
            }
        };
        let us = &obs.boards[obs.actor];
        let them = &obs.boards[1 - obs.actor];
        for &id in obs.hand {
            add(0, id, 0.4);
        }
        for u in us.field {
            add(1, u.top(), 0.6);
        }
        for u in them.field {
            add(2, u.top(), 0.6);
        }
        for &id in us.discard {
            add(3, id, 0.15);
        }
        if let Some(active) = us.field.first() {
            add(4, active.top(), 1.);
            for &id in &active.energy {
                add(4, id, 0.25);
            }
        }
        self.read_state(x, tokens, h)
    }
    fn read_state(&self, x: [f32; S], tokens: Vec<(usize, usize, f32)>, mut h: Hidden) -> State {
        activate(&mut h);
        let mut value = self.weights[TABLE - 1];
        for (&v, &w) in h.iter().zip(&self.weights[VALUE..]) {
            value += v * w;
        }
        State {
            x,
            tokens,
            h,
            value: value.tanh(),
        }
    }
    fn action(&self, cards: &[Card], obs: &Observation<'_>, act: &Action, ctx: &Hidden) -> Move {
        let mut x = [0.; A];
        x[..features::ACTION].copy_from_slice(&features::action(cards, obs, act));
        x[A - 1] = 1.;
        let tokens =
            features::ids(cards, obs, act).map(|id| id.and_then(|id| self.token(cards, id)));
        let mut h = project(&x, &self.weights[WA..POLICY]);
        for (k, t) in tokens.iter().enumerate() {
            if let Some(pos) = t {
                self.embed(&mut h, *pos, 5 + k, 1.);
            }
        }
        self.read_move(x, tokens, h, ctx)
    }
    fn read_move(
        &self,
        x: [f32; A],
        tokens: [Option<usize>; 4],
        mut h: Hidden,
        ctx: &Hidden,
    ) -> Move {
        activate(&mut h);
        // Bilinear state/action interaction: a card can be good with one
        // partner, yet expendable with another in the same deck.
        let mut p = 0.;
        for i in 0..H {
            p += h[i] * (ctx[i] + self.weights[POLICY + i]);
        }
        Move {
            x,
            tokens,
            h,
            p: p * LOGIT_SCALE,
        }
    }
    fn predict(&self, cards: &[Card], obs: &Observation<'_>) -> Prediction {
        self.deck_predict(cards, obs, &[])
    }
    fn deck_predict(&self, cards: &[Card], obs: &Observation<'_>, list: &[usize]) -> Prediction {
        let state = self.deck_state(cards, obs, list);
        let moves: Vec<_> = obs
            .actions
            .iter()
            .map(|a| self.action(cards, obs, a, &state.h))
            .collect();
        Prediction::normalize(state, moves)
    }
}
impl Prediction {
    fn normalize(state: State, mut moves: Vec<Move>) -> Self {
        let peak = moves.iter().map(|a| a.p).fold(f32::NEG_INFINITY, f32::max);
        let mut mass = 0.;
        for a in &mut moves {
            a.p = (a.p - peak).exp();
            mass += a.p;
        }
        for a in &mut moves {
            a.p /= mass;
        }
        Prediction { state, moves }
    }
}
