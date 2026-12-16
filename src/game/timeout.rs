//! Recover from a missing bot decision using only transitions the game permits.
use super::*;

impl Game<'_> {
    /// Number of fallback episodes by seat, including setup and reactions.
    pub fn ai_timeouts(&self) -> [u32; 2] {
        self.ai_timeouts
    }

    /// End the bot's turn, preserving mandatory effects and already paid costs.
    /// During setup or a reaction on another player's turn, only supply the
    /// minimum legal choices until control changes. Never act for the player.
    pub fn timeout_ai_turn(&mut self) -> Result<(), String> {
        if self.outcome.is_some() {
            return Err("match has ended".into());
        }
        let seat = self.actor;
        if self.is_player(seat) {
            return Err("AI timeout cannot act for the player".into());
        }
        self.ai_timeouts[seat] += 1;
        let turn = self.turn;
        while self.outcome.is_none() && self.actor == seat && self.turn == turn {
            // End is always legal in Main. Going through apply preserves
            // checkup, trigger order, cleanup, the step cap and a possible KO.
            if self.phase == Phase::Main {
                self.apply(Action::End);
                continue;
            }
            let mut choices = self.legal();
            if choices.is_empty() {
                self.finish(None, Reason::JudgeRequired);
                break;
            }
            // Decline optional actions first. For mandatory choices (opening
            // Basic, replacement, etc.), keep the engine's deterministic order.
            let index = choices
                .iter()
                .position(|a| {
                    matches!(
                        a,
                        Action::Skip
                            | Action::Ready
                            | Action::StopSearch
                            | Action::Bonus { draw: 0 }
                    )
                })
                .unwrap_or(0);
            self.apply(choices.swap_remove(index));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{catalog, zh_fixture};
    use crate::policy::{Policy, Watchdog};
    use std::time::Duration;

    #[test]
    fn timeout_runs_normal_checkup_and_end_of_turn() {
        let mut game = zh_fixture();
        game.seats[0].field[0].status.poisoned = true;
        let mut reference = game.clone();
        reference.apply(Action::End);
        game.timeout_ai_turn().unwrap();
        assert_eq!(game.ai_timeouts(), [1, 0]);
        assert_eq!(game.turn, 4);
        assert_eq!(game.actor, 1);
        assert_eq!(game.seats[0].field[0].damage, 10);
        assert_eq!(
            serde_json::json!(game.observe()),
            serde_json::json!(reference.observe())
        );
    }

    #[test]
    fn timeout_declines_optional_search_and_resolves_mandatory_search() {
        for (trainer, n) in [(Trainer::FindBasic, 0), (Trainer::FindAny, 1)] {
            let mut g = zh_fixture();
            g.search_for(trainer, 1);
            g.timeout_ai_turn().unwrap();
            assert_eq!(g.actor, 1);
            assert_eq!(g.turn, 4);
            assert_eq!(g.seats[0].hand.len(), n);
            assert_eq!(g.phase, Phase::Main);
            assert!(g.search.is_none());
        }
    }

    #[test]
    fn timeout_during_promotion_never_plays_for_human_or_ends_human_turn() {
        let mut game = zh_fixture();
        game.enable_player(0, None).unwrap();
        game.actor = 1;
        game.phase = Phase::Promote;
        game.seats[1].promote = true;
        game.seats[1].field.remove(0);
        game.resume = Resume::Main;
        game.timeout_ai_turn().unwrap();
        assert!(!game.seats[1].promote);
        assert_eq!((game.actor, game.turn, game.phase), (0, 3, Phase::Main));
        let steps = game.steps;
        assert!(game.timeout_ai_turn().is_err());
        let mut watchdog = Watchdog::with_budget(game.catalog, Duration::ZERO);
        let mut rng = ChaCha8Rng::seed_from_u64(0);
        assert!(watchdog.step(&mut game, Policy::Greedy, &mut rng).is_err());
        assert_eq!(steps, game.steps);
        assert_eq!(game.ai_timeouts(), [0, 1]);
    }

    #[test]
    fn timeout_during_setup_produces_valid_boards_and_obeys_step_cap() {
        let deck: Deck = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let mut game = Game::new(catalog(), [&deck, &deck], 29, 35).unwrap();
        let mut watchdog = Watchdog::with_budget(catalog(), Duration::ZERO);
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        while game.outcome.is_none() {
            let steps = game.steps;
            watchdog.step(&mut game, Policy::Random, &mut rng).unwrap();
            assert!(game.steps > steps);
            game.audit([&deck, &deck]).unwrap();
        }
        assert_eq!(game.steps, 35);
        assert_eq!(game.outcome.unwrap().reason, Reason::StepLimit);
        assert!(game.turn > 1);
        assert!(game.ai_timeouts().iter().all(|&n| n > 0));
        assert!(game.timeout_ai_turn().is_err());
    }

    #[test]
    fn timeout_with_no_legal_choice_requests_a_ruling_instead_of_spinning() {
        let mut game = zh_fixture();
        game.defer(Pending::Claim {
            remaining: 1,
            selected: 0b111111,
        });
        assert!(game.legal().is_empty());
        game.timeout_ai_turn().unwrap();
        assert_eq!(game.outcome.unwrap().reason, Reason::JudgeRequired);
    }
}
