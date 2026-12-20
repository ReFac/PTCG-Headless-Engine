//! The four most recent public declarations, newest first. Never store
//! setup, search or resolution choices, a hand index, a target or a draw.
use super::{Action, Game, Phase};

#[derive(Clone, Copy, Default)]
pub(super) struct Declaration {
    actor: u8,
    kind: u8,
    turn: u32,
    cards: u8,
    prizes: u8,
}

impl Game<'_> {
    pub(super) fn declare(&mut self, action: &Action) {
        if self.phase != Phase::Main || self.turn == 0 {
            return;
        }
        let kind = match action {
            Action::Place { .. } => 1,
            Action::Evolve { .. } => 2,
            Action::Attach { .. } => 3,
            Action::Retreat { .. } => 4,
            Action::Attack { .. }
            | Action::Copy { .. }
            | Action::Borrow { .. }
            | Action::Machine => 5,
            Action::End => 6,
            Action::Power { .. } => 7,
            Action::Stadium { .. } | Action::PairStadium { .. } => 8,
            Action::UseStadium => 9,
            Action::Equip { .. } => 10,
            Action::Play { .. } | Action::Ultra { .. } => 11,
            Action::Dismiss { .. } => 12,
            _ => return,
        };
        let seat = &self.seats[self.actor];
        self.recent.rotate_right(1);
        self.recent[0] = Declaration {
            actor: self.actor as u8,
            kind,
            turn: self.turn,
            cards: seat.hand.len() as u8,
            prizes: seat.prizes.len() as u8,
        };
    }
    pub(crate) fn encode_recent(&self, out: &mut [[f32; 32]]) {
        for (mark, row) in self.recent.iter().zip(out) {
            if mark.kind == 0 {
                continue;
            }
            row[0] = 1.;
            row[mark.kind as usize] = 1.;
            row[13] = if mark.actor as usize == self.actor {
                1.
            } else {
                -1.
            };
            row[14] = self.turn.saturating_sub(mark.turn).min(4) as f32 / 4.;
            row[15] = f32::from(mark.cards) / 20.;
            row[16] = f32::from(mark.prizes) / 6.;
        }
    }
}
