//! One policy-facing stream. The driver can coordinate two external bots, or
//! run one fixed opponent in Rust without sending its observations to Python.
use crate::{
    game::{MulliganJudge, Reason},
    policy::{Policy, Watchdog},
    tournament::Format,
    Catalog, Deck, Game,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerOptions {
    pub clock: Option<Format>,
    pub mulligan_judge: Option<MulliganJudge>,
}

/// Select a public or currently authorized position, never a hidden ID.
#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "zone", rename_all = "snake_case", deny_unknown_fields)]
pub enum Inspect {
    Hand {
        index: usize,
    },
    Discard {
        seat: usize,
        index: usize,
    },
    Field {
        seat: usize,
        slot: usize,
    },
    Prize {
        seat: usize,
        index: usize,
    },
    VisibleTop {
        index: usize,
    },
    Stadium {
        #[serde(default)]
        right: bool,
    },
}

struct Opponent {
    learner: usize,
    policy: Policy,
    watchdog: Watchdog,
    rng: ChaCha8Rng,
}

pub struct Arena<'a> {
    game: Game<'a>,
    catalog: &'a Catalog,
    opponent: Option<Opponent>,
}
impl<'a> Arena<'a> {
    pub fn new(
        catalog: &'a Catalog,
        decks: [&Deck; 2],
        seed: u64,
        limit: u32,
        fixed: Option<(usize, Policy)>,
    ) -> Result<Self, String> {
        Self::start(catalog, decks, seed, limit, fixed, None)
    }

    /// A local diagnostic client always has a fixed bot in the other seat.
    pub fn player(
        catalog: &'a Catalog,
        decks: [&Deck; 2],
        seed: u64,
        limit: u32,
        versus: (usize, Policy),
        options: PlayerOptions,
    ) -> Result<Self, String> {
        Self::start(catalog, decks, seed, limit, Some(versus), Some(options))
    }

    fn start(
        catalog: &'a Catalog,
        decks: [&Deck; 2],
        seed: u64,
        limit: u32,
        fixed: Option<(usize, Policy)>,
        options: Option<PlayerOptions>,
    ) -> Result<Self, String> {
        if fixed.is_some_and(|(slot, _)| slot > 1) {
            return Err("learner must be seat 0 or 1".into());
        }
        let mut game = Game::new(catalog, decks, seed, limit)?;
        if let Some(options) = options {
            if let Some(judge) = options.mulligan_judge {
                game = game.with_mulligan_judge(judge);
            }
            game.enable_player(fixed.as_ref().unwrap().0, options.clock)?;
        }
        let mut arena = Self {
            game,
            catalog,
            opponent: fixed.map(|(learner, policy)| Opponent {
                learner,
                policy,
                watchdog: Watchdog::new(catalog),
                rng: ChaCha8Rng::seed_from_u64(seed ^ 0xa21e_17bb_8def_f738),
            }),
        };
        arena.advance();
        Ok(arena)
    }
    fn advance(&mut self) {
        if let Some(bot) = &mut self.opponent {
            while self.game.outcome().is_none() && self.game.actor() != bot.learner {
                bot.watchdog
                    .step(&mut self.game, bot.policy, &mut bot.rng)
                    .expect("fixed opponent is never the human seat");
            }
        }
    }
    pub fn step(&mut self, index: usize) -> Result<(), String> {
        self.game.step(index)?;
        self.advance();
        Ok(())
    }
    pub fn inspect(&self, target: Inspect) -> Result<&str, String> {
        use crate::game::{
            items::{program::Stage, Selection},
            Pending,
        };
        let (seat, _) = self
            .game
            .controls()
            .ok_or("inspect requires player_reset")?;
        if self.game.actor() != seat || self.game.outcome().is_some() {
            return Err("no current player decision".into());
        }
        let v = self.game.observe();
        let id = match target {
            Inspect::Hand { index } => v.hand.get(index).copied(),
            Inspect::Field { seat, slot } => v
                .boards
                .get(seat)
                .and_then(|b| b.field.get(slot))
                .map(|u| u.top()),
            Inspect::Discard { seat, index } => v
                .boards
                .get(seat)
                .and_then(|b| b.discard.get(index))
                .copied(),
            Inspect::Prize { seat: owner, index }
                if owner == seat
                    && v.pending
                        == Some(Pending::Item(Selection::Program(Stage::AcknowledgePrizes))) =>
            {
                v.visible_top.get(index).copied()
            }
            Inspect::Prize { seat, index } => v.boards.get(seat).and_then(|b| {
                b.face_up_prizes
                    .iter()
                    .find(|(i, _)| *i == index)
                    .map(|&(_, id)| id)
            }),
            Inspect::VisibleTop { index } => v.visible_top.get(index).copied(),
            Inspect::Stadium { right } => {
                if right {
                    v.stadium_partner
                } else {
                    v.stadium.map(|(_, id)| id)
                }
            }
        }
        .ok_or("card is not visible at this position")?;
        Ok(&self.catalog.cards[id].id)
    }

    pub fn concede(&mut self) -> Result<(), String> {
        self.game.concede()
    }
    pub fn clock(&mut self, elapsed_ms: u64) -> Result<(), String> {
        self.game.update_clock(elapsed_ms)
    }
    pub fn observe(&self) -> Value {
        let mut view = self.view();
        if self.game.ai_timeouts() != [0; 2] {
            view["ai_timeouts"] = json!(self.game.ai_timeouts());
        }
        if let Some((player, clock)) = self.game.controls() {
            view["player"] = json!(player);
            view["can_concede"] = json!(self.game.outcome().is_none());
            view["clock"] = json!(clock);
        }
        view
    }
    fn view(&self) -> Value {
        if let (Some(bot), Some(outcome)) = (&self.opponent, self.game.outcome()) {
            // At timeout the opponent can still be inspecting private cards.
            // Never return its incomplete decision, even at a terminal step.
            let truncated = outcome.reason == Reason::StepLimit;
            return json!({"phase":"finished","actor":bot.learner,"actions":[],"outcome":outcome,
                "reward":outcome.reward(),"terminated":!truncated,"truncated":truncated,
                "steps":self.game.steps(),"turn":self.game.turn()});
        }
        json!(self.game.observe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_uses_the_same_visibility_as_the_pending_decision() {
        let c = crate::game::tests::catalog();
        let deck: Deck = serde_json::from_str(include_str!("../decks/en-fire.json")).unwrap();
        let mut arena = Arena::player(
            c,
            [&deck, &deck],
            26,
            1024,
            (0, Policy::Greedy),
            PlayerOptions::default(),
        )
        .unwrap();
        while arena.game.turn() == 0 {
            arena.step(0).unwrap();
        }
        let before = arena.observe();
        let id = before["hand"][0].as_u64().unwrap() as usize;
        assert_eq!(
            arena.inspect(Inspect::Hand { index: 0 }).unwrap(),
            c.cards[id].id
        );
        for seat in 0..=2 {
            assert!(arena.inspect(Inspect::Prize { seat, index: 0 }).is_err());
        }
        assert!(arena.inspect(Inspect::Field { seat: 1, slot: 0 }).is_ok());
        assert!(arena.inspect(Inspect::VisibleTop { index: 0 }).is_err());
        assert_eq!(arena.observe(), before);
        arena.concede().unwrap();
        assert!(arena.inspect(Inspect::Hand { index: 0 }).is_err());
    }
    #[test]
    fn external_bot_never_receives_its_opponents_turn_or_terminal_secrets() {
        let catalog = crate::game::tests::zh_catalog();
        let a = serde_json::from_str(include_str!("../decks/fuzhou/05.json")).unwrap();
        let b = serde_json::from_str(include_str!("../decks/fuzhou/08.json")).unwrap();
        let decks = [&a, &b];
        assert!(Arena::new(catalog, decks, 0, 30, Some((2, Policy::Random))).is_err());
        for learner in [0, 1] {
            for limit in [1, 8, 1024] {
                let mut env =
                    Arena::new(catalog, decks, 75, limit, Some((learner, Policy::Greedy))).unwrap();
                loop {
                    let view = env.observe();
                    assert_eq!(view["actor"], learner);
                    assert!(env.step(usize::MAX).is_err());
                    assert_eq!(env.observe(), view);
                    if view["phase"] == "finished" {
                        for key in ["hand", "visible_top", "searchable", "pending", "boards"] {
                            assert!(view.get(key).is_none())
                        }
                        assert_eq!(view["truncated"], limit < 1024);
                        break;
                    }
                    assert!(view["hand"].is_array());
                    env.step(0).unwrap();
                }
            }
        }
    }
}
