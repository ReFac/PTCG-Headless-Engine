//! Per-game protection against repeated Academy redraws and Recycle loops.
//! Only the self-play runner can report a policy loop. Rules stay unchanged.
use crate::{
    cards::Kind,
    game::Observation,
    mechanics::{Power, Stadium},
    Action, Game,
};

#[derive(Default)]
struct History {
    turn: u32,
    position: Vec<u8>,
    count: u8,
}

impl History {
    fn repeated(&mut self, turn: u32, position: Vec<u8>) -> bool {
        if turn == self.turn {
            return false;
        }
        self.count = if turn == self.turn + 2 && self.position == position {
            self.count.saturating_add(1)
        } else {
            1
        };
        self.turn = turn;
        self.position = position;
        self.count >= 3
    }
}

/// Keep one guard per game. Even when both seats use it, private observations
/// from one seat never enter the other seat's decision.
#[derive(Default)]
pub struct RepetitionGuard {
    seats: [History; 2],
    academy: [History; 2],
    recycle: [History; 2],
}

/// The two bots keep choosing the same resource loop. This observation
/// belongs to the training runner only and is never a game Outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyLoop {
    pub kind: &'static str,
    pub repeats: u8,
}

// Both actors must repeat their own public position on consecutive turns.
// An evolved unit that returns to the deck and is rebuilt has a new entry
// turn. Its physical cards, HP, damage and status still have to match.
fn public_position(o: &Observation<'_>) -> Vec<u8> {
    let boards = o.boards.each_ref().map(|p| {
        let field = p
            .field
            .iter()
            .map(|u| {
                (
                    &u.stack,
                    &u.energy,
                    u.tool,
                    &u.extra_tools,
                    u.damage,
                    &u.status,
                )
            })
            .collect::<Vec<_>>();
        (
            field,
            p.discard,
            p.deck_count,
            p.hand_count,
            p.prize_count,
            &p.face_up_prizes,
            &p.active_powers,
            p.item_lock_until,
        )
    });
    serde_json::to_vec(&(o.stadium, o.stadium_partner, &o.max_hp, boards)).expect("public board")
}

fn redraw_position(o: &Observation<'_>) -> Vec<u8> {
    let mut hand = o.hand.to_vec();
    hand.sort_unstable();
    let mut state = public_position(o);
    serde_json::to_writer(&mut state, &hand).expect("actor hand");
    state
}

// Only serialize when the controller actually selects Academy. Returning
// a card to the top and drawing it moves it to the end of the hand.
fn position(o: &Observation<'_>) -> Vec<u8> {
    let mut hand = o.hand.to_vec();
    hand.sort_unstable();
    let public = o.boards.each_ref().map(|p| {
        (
            p.field,
            p.discard,
            p.deck_count,
            p.hand_count,
            p.prize_count,
        )
    });
    serde_json::to_vec(&(o.stadium, hand, public)).expect("serializable actor view")
}

fn alternatives(actions: &[Action], scores: &[f32]) -> Option<usize> {
    // Replacing Academy removes the shared redraw engine and leaves the
    // rest of this turn to the planner. Otherwise make progress by attacking
    // or letting the next turn draw a different card.
    actions
        .iter()
        .enumerate()
        .filter_map(|(i, action)| {
            let priority = match action {
                Action::Stadium { .. } | Action::PairStadium { .. } => 2,
                Action::Attack { .. }
                | Action::Borrow { .. }
                | Action::Copy { .. }
                | Action::Machine => 1,
                Action::End => 0,
                _ => return None,
            };
            Some((i, priority))
        })
        .max_by(|&(i, a), &(j, b)| a.cmp(&b).then_with(|| scores[i].total_cmp(&scores[j])))
        .map(|(i, _)| i)
}

// After restoring the next draw, try a damaging attack instead of passing
// again. Copying, drawing or milling could consume that last card.
fn pressure(g: &Game<'_>, o: &Observation<'_>) -> Option<usize> {
    use crate::cards::Effect;
    use crate::game::techniques::{
        commands::{Command, Destination, Source},
        Technique,
    };
    let unit = o.boards[o.actor].field.first()?;
    let moves = &g.catalog().cards[unit.top()].stats().attacks;
    o.actions
        .iter()
        .enumerate()
        .filter_map(|(i, action)| {
            let Action::Attack { attack, .. } = action else {
                return None;
            };
            let m = &moves[*attack];
            let safe = matches!(
                m.effect,
                Effect::Plain
                    | Effect::Pierce
                    | Effect::IgnoreResistance
                    | Effect::Heal(_)
                    | Effect::Reduce(_)
                    | Effect::NoRetreat
                    | Effect::NoAttack
                    | Effect::Process(Technique::Cooldown)
                    | Effect::Process(Technique::Execute(Command::Take(
                        Source::Discard,
                        _,
                        Destination::Rear,
                        _,
                        _
                    )))
            );
            (m.damage > 0 && safe).then_some((m.damage, i))
        })
        .max()
        .map(|(_, i)| i)
}

impl RepetitionGuard {
    /// Independent of the selected search variant. Give each seat a chance
    /// to convert its position before reporting a recurring policy deadlock.
    pub fn paired(&mut self, g: &Game<'_>, index: usize) -> Result<usize, PolicyLoop> {
        let o = g.observe();
        let a = o.actor;
        let cards = &g.catalog().cards;
        let (kind, histories) = match o.actions.get(index) {
            Some(Action::End)
                if o.boards[a].deck_count > 0
                    && [&self.academy[a], &self.recycle[a]]
                        .iter()
                        .any(|h| h.turn == o.turn && h.count >= 3) =>
            {
                return Ok(pressure(g, &o).unwrap_or(index));
            }
            Some(Action::UseStadium)
                if o.stadium.is_some_and(|(_, id)| {
                    matches!(cards[id].kind, Kind::Stadium(Stadium::Academy))
                }) =>
            {
                if o.boards[a].deck_count > 0 {
                    return Ok(if self.seats[a].repeated(o.turn, redraw_position(&o)) {
                        Self::redirect(g, &o, index)
                    } else {
                        index
                    });
                }
                ("academy", &mut self.academy)
            }
            Some(Action::Power { slot, .. })
                if o.boards[a].deck_count <= 2
                    && o.boards[a].active_powers[*slot] == Some(Power::Recycle) =>
            {
                ("recycle", &mut self.recycle)
            }
            _ => return Ok(index),
        };
        if !histories[a].repeated(o.turn, public_position(&o)) {
            return Ok(index);
        }
        if let Some(win) = g.proven_win(512) {
            return Ok(win);
        }
        // Keep the survival action available when the draw pile is empty.
        // First try to develop the board without ending the turn.
        if o.boards[a].deck_count > 0 || o.hand.len() > 1 {
            let scores = super::super::playout::scores(cards, &o);
            if let Some((i, _)) = o
                .actions
                .iter()
                .enumerate()
                .filter(|(_, action)| {
                    matches!(
                        action,
                        Action::Attach { .. }
                            | Action::Evolve { .. }
                            | Action::Equip { .. }
                            | Action::Place { .. }
                    )
                })
                .max_by(|(i, _), (j, _)| scores[*i].total_cmp(&scores[*j]))
            {
                return Ok(i);
            }
        }
        let count = histories[a].count;
        // Different cards can sustain opposite halves of the same loop.
        // Each seat must still repeat one specific action throughout.
        for (family, other) in [
            ("academy", &self.academy[1 - a]),
            ("recycle", &self.recycle[1 - a]),
        ] {
            let repeats = other.count.min(count);
            if repeats >= 4 && other.turn + 1 == o.turn {
                return Err(PolicyLoop {
                    kind: if family == kind { kind } else { "mixed" },
                    repeats,
                });
            }
        }
        Ok(index)
    }

    pub fn check(&mut self, g: &Game<'_>, index: usize) -> usize {
        let o = g.observe();
        let cards = &g.catalog().cards;
        if o.actions.get(index) != Some(&Action::UseStadium)
            || !o
                .stadium
                .is_some_and(|(_, id)| matches!(cards[id].kind, Kind::Stadium(Stadium::Academy)))
            || !self.stalled(&o)
        {
            return index;
        }
        Self::redirect(g, &o, index)
    }

    fn redirect(g: &Game<'_>, o: &Observation<'_>, index: usize) -> usize {
        if let Some(win) = g.proven_win(512) {
            return win;
        }
        let scores = super::super::playout::scores(&g.catalog().cards, o);
        alternatives(&o.actions, &scores).unwrap_or(index)
    }

    fn stalled(&mut self, o: &Observation<'_>) -> bool {
        // With zero cards, using Academy can be the only way to survive.
        o.boards[o.actor].deck_count > 0 && self.seats[o.actor].repeated(o.turn, position(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalog, Deck};

    #[test]
    fn it_requires_three_consecutive_own_turns_without_progress() {
        let mut h = History::default();
        for t in [1, 1, 3, 7, 9] {
            assert!(!h.repeated(t, vec![9]));
        }
        assert!(h.repeated(11, vec![9]));
        assert!(!h.repeated(13, vec![8]));
    }

    #[test]
    fn reorder_is_ignored_but_progress_and_empty_decks_are_protected() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let d: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        let mut g = Game::new(&c, [&d, &d], 42, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let mut hand = g.observe().hand.to_vec();
        hand.reverse();
        let mut guard = RepetitionGuard::default();
        let mut o = g.observe();
        let key = redraw_position(&o);
        let mut field = o.boards[o.actor].field.to_vec();
        field[0].previous_move = Some((o.turn, 0, field[0].top()));
        field[0].entered += 2;
        o.boards[o.actor].field = &field;
        assert_eq!(key, redraw_position(&o));
        assert!(!guard.stalled(&o));
        o.turn += 2;
        o.hand = &hand;
        assert_eq!(key, redraw_position(&o));
        assert!(!guard.stalled(&o));
        o.turn += 2;
        assert!(guard.stalled(&o));
        o.turn += 2;
        o.boards[1 - o.actor].prize_count -= 1;
        assert_ne!(key, redraw_position(&o));
        assert!(!guard.stalled(&o));
        o.turn += 2;
        assert!(!guard.stalled(&o));
        o.turn += 2;
        o.boards[o.actor].deck_count = 0;
        assert!(!guard.stalled(&o));
    }

    #[test]
    fn only_legal_alternatives_can_break_a_loop() {
        let actions = [
            Action::UseStadium,
            Action::End,
            Action::Machine,
            Action::Stadium { hand: 0 },
        ];
        let scores = [100., 1., 1., 1.];
        for n in 1..=4 {
            let chosen = alternatives(&actions[..n], &scores[..n]);
            assert_eq!(chosen, (n > 1).then_some(n - 1));
        }
    }
}
