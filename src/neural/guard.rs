//! A runner-level guard for reversible abilities. Neither the legal action
//! list nor the model's raw scores are changed by this guard.
use super::{playout, search::best};
use crate::{mechanics::Power, Action, Game};
use std::collections::HashSet;

#[derive(Default)]
pub struct TurnGuard {
    turn: u32,
    visited: HashSet<Vec<u8>>,
    repetition: super::frontier::repetition::RepetitionGuard,
    line: super::frontier::Line,
    pub repetition_by_seat: [u32; 2],
    pub interventions: usize,
}

impl TurnGuard {
    /// Check a one-step commitment before spending simulation budget.
    pub fn planned(&mut self, g: &Game<'_>, model: &super::Frontier) -> Option<usize> {
        model.planned(g, &mut self.line)
    }

    /// Shared bot-only control for both seats, also used for offline sampling.
    pub fn check_match(&mut self, g: &Game<'_>, index: usize) -> Result<usize, super::PolicyLoop> {
        let action = self.check(g, index);
        let chosen = self.repetition.paired(g, action)?;
        self.repetition_by_seat[g.actor()] += u32::from(chosen != action);
        self.interventions += usize::from(chosen != action);
        Ok(chosen)
    }

    /// One guard per game. A policy's cross-turn history is seat private and
    /// is never shared with its opponent or speculative rollouts.
    pub fn check_frontier(&mut self, g: &Game<'_>, index: usize, model: &super::Frontier) -> usize {
        let action = self.check(g, index);
        if !model.guards_repetition() {
            return action;
        }
        let chosen = self.repetition.check(g, action);
        self.repetition_by_seat[g.actor()] += u32::from(chosen != action);
        self.interventions += usize::from(chosen != action);
        chosen
    }

    /// One guard per game. Apply symmetrically, after choosing an action.
    /// A repeated state *and* action are required. Moving several counters
    /// in a row toward a goal is still legal while the board is changing.
    pub fn check(&mut self, g: &Game<'_>, index: usize) -> usize {
        if self.turn != g.turn() {
            self.turn = g.turn();
            self.visited.clear();
        }
        let mut o = g.observe();
        let Some(Action::Power { slot, .. }) = o.actions.get(index) else {
            return index;
        };
        match o.boards[o.actor].active_powers[*slot] {
            Some(Power::Link(link)) if link.repeats() => (),
            Some(Power::Transfer) => (),
            _ => return index,
        }
        // Ignore the action counter and list of previously used powers.
        // The remaining observation includes current choices and payments.
        o.steps = 0;
        o.used_powers = &[];
        let state = serde_json::to_vec(&(index, &o)).expect("serializable actor view");
        if self.visited.insert(state) {
            return index;
        }
        let scores = playout::scores(&g.catalog().cards, &o);
        let candidates: Vec<_> = o
            .actions
            .iter()
            .enumerate()
            .filter_map(|(i, a)| {
                matches!(
                    a,
                    Action::Attack { .. }
                        | Action::Copy { .. }
                        | Action::Borrow { .. }
                        | Action::Machine
                        | Action::End
                )
                .then_some(i)
            })
            .collect();
        if candidates.is_empty() {
            return index;
        }
        self.interventions += 1;
        candidates[best(candidates.iter().map(|&i| scores[i]))]
    }
}
