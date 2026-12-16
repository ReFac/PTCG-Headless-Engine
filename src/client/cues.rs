use super::{battle::routes::played_cards, Target};
use crate::{
    game::{Observation, Phase},
    Action, Catalog, Game,
};

/// Visible events leading into a timeline frame. `slot` and `hand` refer
/// to the previous frame. Hidden hands have no position or draw ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Cue {
    Play {
        seat: usize,
        card: usize,
        hand: Option<usize>,
        target: Target,
    },
    Attack {
        seat: usize,
    },
    Draw {
        seat: usize,
        count: usize,
    },
    Knockout {
        seat: usize,
        /// For a stack that entered this step, use its slot just before removal.
        slot: usize,
        card: usize,
        /// Net damage this step. A delayed or direct knockout can add none.
        amount: usize,
    },
    Damage {
        seat: usize,
        slot: usize,
        /// The same stack's position after switching and removing knockouts.
        after_slot: usize,
        amount: usize,
    },
}

/// Only public declarations belong here. In particular a resolver's index
/// may identify a private card, a cost, or a branch of a pending effect.
pub(super) fn declare(
    out: &mut Vec<Cue>,
    catalog: &Catalog,
    before: &Observation<'_>,
    action: &Action,
    hidden_hand: bool,
) {
    let seat = before.actor;
    if hidden_hand && before.turn == 0 {
        return;
    }
    if matches!(
        action,
        Action::Attack { .. } | Action::Copy { .. } | Action::Borrow { .. } | Action::Machine
    ) {
        out.push(Cue::Attack { seat });
    }
    played_cards(catalog, before, action, |hand, target| {
        let Some(&card) = before.hand.get(hand) else {
            return;
        };
        out.push(Cue::Play {
            seat,
            card,
            hand: (!hidden_hand).then_some(hand),
            // A trainer can fail before its intended target is revealed.
            target: if hidden_hand && matches!(action, Action::Play { .. }) {
                Target::Play
            } else {
                target
            },
        });
    });
}

/// Record actual resolutions, including reactions, checkup and watchdog
/// recovery. No tags are installed during policy evaluation.
pub(super) fn apply(
    game: &mut Game<'_>,
    index: Option<usize>,
    phase: Phase,
    out: Option<&mut Vec<Cue>>,
) -> Result<(), String> {
    let run = |g: &mut Game<'_>| match index {
        Some(i) => g.step(i),
        None => g.timeout_ai_turn(),
    };
    let Some(out) = out else {
        return run(game);
    };
    let before = game.audit_counts();
    if game.turn() == 0 {
        run(game)?;
        // Automatic mulligans are private until the opening is committed.
        // Report the visible deal only, never the underlying draw attempts.
        if phase == Phase::ChooseFirst {
            for (seat, board) in game.observe().boards.iter().enumerate() {
                out.push(Cue::Draw {
                    seat,
                    count: board.hand_count,
                });
            }
            return Ok(());
        }
        if phase == Phase::Setup && game.turn() == 0 {
            return Ok(());
        }
    } else {
        let changes = game.audit_field(run)?;
        for (seat, change) in changes.iter().enumerate() {
            for &(slot, after_slot, added) in &change.damage {
                out.push(Cue::Damage {
                    seat,
                    slot,
                    after_slot,
                    amount: added.into(),
                });
            }
        }
        for (seat, change) in changes.iter().enumerate() {
            for &(slot, card, added) in &change.knockouts {
                out.push(Cue::Knockout {
                    seat,
                    slot,
                    card,
                    amount: added.into(),
                });
            }
        }
    }
    for (seat, (draws, _)) in game.audit_counts().into_iter().enumerate() {
        let count = (draws - before[seat].0) as usize;
        if count > 0 {
            out.push(Cue::Draw { seat, count });
        }
    }
    Ok(())
}
