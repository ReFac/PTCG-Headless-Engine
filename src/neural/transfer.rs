//! A second policy/value network with no card table. It receives the frozen
//! student's forecasts, public features and the rollout heuristic as advice.
//! All learned interactions in this head are shared across both catalogs.
use super::*;
use crate::{cards::Kind, special};

impl Model {
    pub(super) fn transfer_state(
        &self,
        cards: &[Card],
        o: &Observation<'_>,
        plan: &DeckPlan,
        base: &State,
    ) -> State {
        let mut x = base.x;
        let a = o.actor;
        let us = &o.boards[a];
        // Reuse low-frequency flags in this head. Preserve the original
        // tensor for the frozen model and never send a card ID to this one.
        x[6] = base.value;
        x[7] = us.field.first().map_or(0., |u| plan.priority(u.top()));
        x[12] = us
            .field
            .iter()
            .skip(1)
            .map(|u| plan.priority(u.top()))
            .fold(0., f32::max);
        x[13] = o.hand.iter().map(|&i| plan.priority(i)).fold(0., f32::max);
        x[22] = o
            .hand
            .iter()
            .filter(|&&i| {
                let Kind::Pokemon(s) = &cards[i].kind else {
                    return false;
                };
                us.field
                    .iter()
                    .any(|u| s.evolves_from.as_ref() == Some(&cards[u.top()].name))
            })
            .count() as f32
            / 3.;
        x[23] = o
            .hand
            .iter()
            .filter(|&&i| matches!(cards[i].kind, Kind::Energy(_) | Kind::Special(_)))
            .count() as f32
            / 4.;
        for (k, side) in [a, 1 - a].into_iter().enumerate() {
            let own = &o.boards[side];
            let other = &o.boards[1 - side];
            let y = &mut x[24 + k * 20..44 + k * 20];
            let Some(defender) = other.field.first() else {
                continue;
            };
            let def = cards[defender.top()].stats();
            let need = o.max_hp[1 - side][0].saturating_sub(defender.damage);
            let mut ready = 0.;
            let mut near = 0.;
            for (slot, u) in own.field.iter().enumerate() {
                let s = cards[u.top()].stats();
                let holder = features::holder(cards, o, side, u);
                for (i, attack) in s.attacks.iter().enumerate() {
                    let quote = o.attack_info.get(i).filter(|_| side == a && slot == 0);
                    let missing = quote.map_or_else(
                        || special::missing_for(cards, &u.energy, &attack.cost, holder),
                        |t| t.missing,
                    );
                    let d = quote.and_then(|v| v.scaled_damage).unwrap_or(attack.damage);
                    let d = d
                        .saturating_mul(1 + u16::from(def.weakness == Some(s.element)))
                        .saturating_sub(
                            u16::from(def.resistance == Some(s.element)) * def.resistance_amount,
                        );
                    // This is an observable threat estimate, not the actual
                    // engine damage calculation. No assumed draw or coin.
                    let potential = (d.min(need) as f32 / 250.)
                        + if d >= need && need != 0 {
                            def.prizes as f32 / 3.
                        } else {
                            0.
                        };
                    if missing == 0 {
                        ready = f32::max(ready, potential);
                    }
                    if missing <= 1 {
                        near = f32::max(near, potential);
                    }
                }
            }
            y[6] = near;
            y[13] = ready;
            y[19] = f32::from(def.prizes >= own.prize_count || other.field.len() == 1);
        }
        let h = project(&x, &self.weights[..WA]);
        self.read_state(x, vec![], h)
    }

    pub(super) fn transfer(
        &self,
        cards: &[Card],
        o: &Observation<'_>,
        plan: &DeckPlan,
        base: Prediction,
    ) -> Prediction {
        let state = self.transfer_state(cards, o, plan, &base.state);
        let scores = tactics::scores(cards, o, plan);
        let best = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let peak = base.moves.iter().map(|m| m.p).fold(0., f32::max);
        let moves = base
            .moves
            .into_iter()
            .zip(&o.actions)
            .zip(scores)
            .map(|((old, act), score)| {
                let mut x = old.x;
                let roles = features::ids(cards, o, act);
                let priority = |i: usize| roles[i].map_or(0., |id| plan.priority(id));
                x[48] = priority(0);
                x[49] = priority(2);
                x[50] = roles[0].map_or(0., |id| {
                    plan.ids().iter().filter(|&&k| k == id).count().min(4) as f32 / 4.
                });
                x[51] = priority(3);
                x[52] = (score - best) / 8.;
                x[53] = (old.p / peak).max(1e-6).ln() / 8.;
                x[54] = f32::from(score == best);
                let h = project(&x, &self.weights[WA..POLICY]);
                self.read_move(x, [None; 4], h, &state.h)
            })
            .collect();
        Prediction::normalize(state, moves)
    }
}
