//! Local human diagnostics. These controls are never policy actions.
use super::*;
use crate::tournament::{Format, MatchClock, Ruling};

#[derive(Clone)]
pub(super) struct Player {
    pub seat: usize,
    pub both: bool,
    pub clock: Option<MatchClock>,
    pub international: bool,
    pub effects: Vec<CheckEffect>,
    pub after_check: Vec<CheckEffect>,
    pub orders: [Vec<CheckEffect>; 2],
}

impl Game<'_> {
    pub(super) fn international_rules(&self) -> bool {
        self.catalog.scope()["region"]
            .as_str()
            .or_else(|| {
                self.catalog
                    .environment()
                    .region
                    .as_deref()
                    .and_then(|s| crate::library::region_name(s).ok())
            })
            .map_or_else(
                || {
                    self.catalog
                        .cards
                        .first()
                        .is_some_and(|c| !c.id.starts_with("cn-"))
                },
                |region| region == "en",
            )
    }

    /// Enable local controls for a single seat before the first move.
    pub fn enable_player(&mut self, seat: usize, rules: Option<Format>) -> Result<(), String> {
        if seat > 1 || self.steps > 0 {
            return Err("select a player seat at reset".into());
        }
        let international = self.international_rules();
        self.player = Some(Box::new(Player {
            seat,
            both: false,
            clock: rules.map(MatchClock::new).transpose()?,
            international,
            effects: Vec::new(),
            after_check: Vec::new(),
            orders: Default::default(),
        }));
        Ok(())
    }

    /// Both players make their own manual decisions, including during
    /// interruptions on the opponent's turn. No AI watchdog participates.
    pub(crate) fn enable_duel(&mut self) -> Result<(), String> {
        self.enable_player(0, None)?;
        self.player.as_mut().unwrap().both = true;
        Ok(())
    }

    pub(super) fn is_player(&self, seat: usize) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.both || p.seat == seat)
    }

    pub(crate) fn controls(&self) -> Option<(usize, Option<MatchClock>)> {
        self.player.as_ref().map(|p| (p.seat, p.clock))
    }

    /// A local player can watch a bot take individual actions. While the bot
    /// is choosing, including during setup and at termination, expose only the
    /// public table and the player's own hand. Never forward the bot's pending
    /// effect, search results, legal actions or derived private observations.
    pub fn player_view(&self) -> Option<serde_json::Value> {
        Some(self.seat_view(self.player.as_ref()?.seat))
    }

    pub(crate) fn seat_view(&self, seat: usize) -> serde_json::Value {
        use serde_json::json;
        if self.actor == seat && self.outcome.is_none() {
            return json!(self.observe());
        }
        let boards = self.boards_for(seat);
        let truncated = self.outcome.is_some_and(|o| o.reason == Reason::StepLimit);
        json!({
            "actor": self.actor, "first": (self.phase != Phase::ChooseFirst).then_some(self.first),
            "phase": self.phase, "turn": self.turn, "steps": self.steps,
            "max_hp": self.visible_hp(&boards), "boards": boards,
            "stadium": self.stadium, "stadium_partner": self.stadium_partner,
            "hand": self.seats[seat].hand, "coins": self.coins.events,
            "actions": [], "pending": null, "visible_top": [], "inspected_hand": [], "searchable": [],
            "outcome": self.outcome, "terminated": self.outcome.is_some() && !truncated,
            "truncated": truncated, "reward": self.outcome.map_or([0, 0], Outcome::reward)
        })
    }

    pub fn concede(&mut self) -> Result<(), String> {
        let player = self
            .player
            .as_ref()
            .ok_or("concede requires player_reset")?;
        self.concede_as(player.seat)
    }

    pub(crate) fn concede_as(&mut self, seat: usize) -> Result<(), String> {
        if seat > 1 || !self.is_player(seat) {
            return Err("invalid player seat".into());
        }
        if self.outcome.is_some() {
            return Err("match has ended".into());
        }
        self.finish(Some(1 - seat), Reason::Conceded);
        Ok(())
    }

    pub fn debug_hand(&self, seat: usize) -> Option<&[usize]> {
        self.seats.get(seat).map(|s| s.hand.as_slice())
    }

    pub fn debug_prizes(&self, seat: usize) -> Option<&[usize]> {
        self.seats.get(seat).map(|s| s.prizes.as_slice())
    }

    pub fn debug_deck_top(&self, seat: usize, count: usize) -> Option<Vec<usize>> {
        self.seats
            .get(seat)
            .map(|s| s.deck.iter().rev().take(count).copied().collect())
    }

    pub fn debug_draw(&mut self, seat: usize, count: usize) -> Result<usize, String> {
        let s = self.seats.get_mut(seat).ok_or("无效座位")?;
        if self.outcome.is_some() {
            return Err("对局已经结束".into());
        }
        let actual = count.min(s.deck.len());
        s.draw(actual);
        Ok(actual)
    }

    pub fn debug_heal_all(&mut self, seat: usize) -> Result<usize, String> {
        let s = self.seats.get_mut(seat).ok_or("无效座位")?;
        if self.outcome.is_some() {
            return Err("对局已经结束".into());
        }
        let mut healed = 0usize;
        for u in &mut s.field {
            if u.damage > 0 || u.status != Status::default() {
                u.damage = 0;
                u.status = Status::default();
                healed += 1;
            }
        }
        Ok(healed)
    }

    pub fn debug_force_win(&mut self, winner: usize) -> Result<(), String> {
        if winner > 1 {
            return Err("无效座位".into());
        }
        if self.outcome.is_some() {
            return Err("对局已经结束".into());
        }
        self.finish(Some(winner), Reason::Conceded);
        Ok(())
    }

    pub(crate) fn update_clock(&mut self, elapsed_ms: u64) -> Result<(), String> {
        if self.outcome.is_some() {
            return Err("match has ended".into());
        }
        let clock = self
            .player
            .as_mut()
            .and_then(|p| p.clock.as_mut())
            .ok_or("clock requires a timed player_reset")?;
        let result = clock.update(elapsed_ms, self.turn, self.resume == Resume::NextTurn)?;
        self.apply_ruling(result);
        Ok(())
    }

    fn apply_ruling(&mut self, result: Ruling) {
        match result {
            Ruling::Continue => {}
            Ruling::Win(i) => self.finish(Some(i), Reason::Time),
            Ruling::Draw => self.finish(None, Reason::Time),
            Ruling::Tiebreak { .. } => self.finish(None, Reason::TiebreakRequired),
            Ruling::JudgeRequired => self.finish(None, Reason::JudgeRequired),
        }
    }

    pub(super) fn simultaneous(&mut self) {
        if let Some(clock) = self.player.as_mut().and_then(|p| p.clock.as_mut()) {
            let result = clock.simultaneous();
            self.apply_ruling(result);
        } else {
            self.finish(None, Reason::Simultaneous);
        }
    }

    pub(super) fn adjudicate(&mut self, end_turn: bool) -> bool {
        if let Some(clock) = self.player.as_mut().and_then(|p| p.clock.as_mut()) {
            let prizes = self.seats.each_ref().map(|s| s.prizes.len());
            let result = if end_turn {
                clock.end_turn(self.turn, prizes)
            } else {
                clock.after_resolution(prizes)
            };
            self.apply_ruling(result);
        }
        self.outcome.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, fixture, id, zh, zh_fixture};

    fn select(g: &mut Game<'_>, index: usize) {
        choose(g, |a| *a == Action::Resolve { slot: 0, index })
    }

    #[test]
    fn duel_locks_both_claims_before_either_prize_is_revealed() {
        for first in [0, 1] {
            let mut game = zh_fixture();
            game.enable_duel().unwrap();
            game.first = first;
            game.actor = first;
            let other = 1 - first;
            let prize = zh("基本水能量");
            for p in &mut game.seats {
                p.prizes = vec![prize; 2];
            }
            assert!(game.offer_lucky([2, 3]));
            assert_eq!(game.actor, first);
            select(&mut game, 1);
            select(&mut game, 0);
            assert_eq!(game.actor, other);
            assert!(game
                .seats
                .iter()
                .all(|s| s.hand.is_empty() && s.prizes.len() == 2));
            assert_eq!(game.seat_view(first)["actions"], serde_json::json!([]));
            select(&mut game, 0);
            assert!(game.outcome().is_none());
            select(&mut game, 1);
            assert!(game
                .seats
                .iter()
                .all(|s| s.hand.len() == 2 && s.prizes.is_empty()));
            assert_eq!(game.outcome().unwrap().reason, Reason::Simultaneous);
        }
    }

    #[test]
    fn duel_checkup_respects_each_mainland_order_and_only_the_next_english_player() {
        let mut game = zh_fixture();
        game.enable_duel().unwrap();
        for p in &mut game.seats {
            p.field[1] = Unit::new(zh("cn-d32eb73bfd1590f1"), 0);
            p.field[0].status.poisoned = true;
        }
        game.finish_turn();
        assert_eq!(game.actor, 0);
        select(&mut game, 0);
        assert_eq!(game.actor, 1);
        assert_eq!(game.pending, Some(Pending::CheckOrder));
        assert!(game.seats.iter().all(|p| p.field[0].damage == 0));
        select(&mut game, 1);
        assert_eq!(game.seats[0].field[0].damage, 0);
        assert_eq!(game.seats[1].field[0].damage, 10);
        assert_eq!((game.actor, game.turn), (1, 4));
        for first in [0, 1] {
            let mut g = fixture();
            g.enable_duel().unwrap();
            g.first = first;
            g.actor = first;
            g.seats[first].field[0].status.poisoned = true;
            g.seats[1 - first].field[0] = Unit::new(id("sv10-96"), 0);
            g.finish_turn();
            assert_eq!(g.actor, 1 - first);
            assert_eq!(g.pending, Some(Pending::CheckOrder));
            select(&mut g, 1);
            assert_eq!((g.actor, g.turn), (1 - first, 4));
            assert_eq!(g.seats[first].field[0].damage, 30);
        }
    }

    #[test]
    fn duel_keeps_private_prize_inspections_separate() {
        let mut g = zh_fixture();
        g.enable_duel().unwrap();
        for seat in [0, 1] {
            g.actor = seat;
            g.defer(Pending::Item(items::Selection::Program(
                items::program::Stage::AcknowledgePrizes,
            )));
            assert_eq!(
                g.seat_view(seat)["visible_top"],
                serde_json::json!(g.seats[seat].prizes)
            );
            assert_eq!(g.seat_view(1 - seat)["visible_top"], serde_json::json!([]));
        }
    }

    #[test]
    fn simultaneous_claim_hides_opposing_lucky_prize_until_both_commit() {
        for bot in [0, 1] {
            let player = 1 - bot;
            let mut g = zh_fixture();
            g.first = bot;
            g.actor = bot;
            g.enable_player(player, None).unwrap();
            let lucky = zh("cn-91ac4640e59f4c79");
            let fire = zh("基本火能量");
            g.seats[bot].prizes[4..].copy_from_slice(&[fire, lucky]);
            let mut swapped = g.clone();
            swapped.seats[bot].prizes.swap(4, 5);
            for game in [&mut g, &mut swapped] {
                for seat in &mut game.seats {
                    seat.field[0].damage = 130;
                }
                game.finish_turn();
                assert_eq!(game.actor, player);
                assert!(matches!(
                    game.pending,
                    Some(Pending::Claim { remaining: 1, .. })
                ));
            }
            assert_eq!(
                g.observe().boards[bot].hand_count,
                swapped.observe().boards[bot].hand_count
            );
            assert_eq!(
                serde_json::to_value(g.observe()).unwrap(),
                serde_json::to_value(swapped.observe()).unwrap()
            );
            for game in [&mut g, &mut swapped] {
                assert!(game
                    .seats
                    .iter()
                    .all(|p| p.prizes.len() == 6 && p.hand.is_empty()));
                select(game, 0);
                assert!(game.seats.iter().all(|p| p.prizes.len() == 5));
            }
            assert_eq!(g.actor, bot);
            assert_eq!(g.pending, Some(Pending::Ability(Link::LuckyPrize, lucky)));
            choose(&mut g, |a| *a == Action::Skip);
            assert_eq!(g.seats[bot].hand, [lucky]);
            assert_eq!(swapped.seats[bot].hand, [fire]);
            for game in [&g, &swapped] {
                assert_eq!((game.phase, game.actor), (Phase::Promote, player));
                assert_eq!(game.seats[bot].taken_in_turn, 1);
                assert_eq!(game.seats[player].hand.len(), 1);
            }
        }
    }

    #[test]
    fn both_awards_wait_for_last_position_and_extra_lucky_claim_is_not_a_second_joint_claim() {
        let mut g = zh_fixture();
        g.enable_player(0, None).unwrap();
        g.seats[0].prizes[0] = zh("cn-91ac4640e59f4c79");
        g.seats[1].prizes.truncate(3);
        assert!(g.offer_lucky([2, 1]));
        select(&mut g, 0);
        assert!(g.seats.iter().all(|p| p.hand.is_empty()));
        assert_eq!(g.seats[1].prizes.len(), 3);
        select(&mut g, 1);
        assert_eq!(g.seats[1].prizes.len(), 2);
        assert_eq!(g.seats[1].hand.len(), 1);
        assert!(matches!(
            g.pending,
            Some(Pending::Ability(Link::LuckyPrize, _))
        ));
        for seed in 0..32 {
            let mut test = g.clone();
            test.rng = ChaCha8Rng::seed_from_u64(seed);
            select(&mut test, 0);
            if test.audit_coins() == [true] {
                select(&mut test, 0);
                assert_eq!(test.seats[0].prizes.len(), 3);
                assert_eq!(test.seats[1].prizes.len(), 2);
                assert_eq!(test.seats[1].hand.len(), 1);
                assert_eq!(test.phase, Phase::Main);
                return;
            }
        }
        panic!("expected a heads result");
    }

    #[test]
    fn simultaneous_last_prizes_finish_together_and_clamp_each_owners_award() {
        for player in [0, 1] {
            let mut g = zh_fixture();
            g.enable_player(player, None).unwrap();
            for p in &mut g.seats {
                p.prizes = vec![zh("基本水能量")];
            }
            assert!(g.offer_lucky([2, 3]));
            assert_eq!(g.outcome, None);
            assert_eq!(g.actor, player);
            assert_eq!(g.legal(), [Action::Resolve { slot: 0, index: 0 }]);
            select(&mut g, 0);
            assert!(g
                .seats
                .iter()
                .all(|p| p.prizes.is_empty() && p.hand.len() == 1));
            assert_eq!(g.outcome.unwrap().reason, Reason::Simultaneous);
        }

        let mut automatic = zh_fixture();
        assert!(!automatic.offer_lucky([1, 2]));
        assert_eq!(automatic.seats.each_ref().map(|p| p.prizes.len()), [5, 4]);
        assert_eq!(automatic.seats.each_ref().map(|p| p.hand.len()), [1, 2]);
        assert!(automatic.pending.is_none());
    }

    #[test]
    fn prizes_are_selected_blind_as_a_set_and_the_public_mask_follows_the_cards() {
        let mut g = zh_fixture();
        g.enable_player(0, None).unwrap();
        let cards = ["基本水能量", "基本火能量", "梦幻ex", "基本草能量"].map(zh);
        g.seats[0].prizes = cards.to_vec();
        g.seats[0].face_up = 0b1010;
        let mut swapped = g.clone();
        swapped.seats[0].prizes.swap(0, 2);
        for game in [&mut g, &mut swapped] {
            assert!(game.offer_lucky([2, 0]));
            select(game, 2);
            assert!(game.seats[0].hand.is_empty());
            assert_eq!(game.seats[0].prizes.len(), 4);
            assert!(!game
                .legal()
                .contains(&Action::Resolve { slot: 0, index: 2 }));
            assert!(game.step(3).is_err());
        }
        assert_eq!(
            serde_json::to_value(g.observe()).unwrap(),
            serde_json::to_value(swapped.observe()).unwrap()
        );
        select(&mut g, 0);
        assert_eq!(g.seats[0].hand, [cards[0], cards[2]]);
        assert_eq!(g.seats[0].taken_in_turn, 2);
        assert_eq!(
            g.observe().boards[0].face_up_prizes,
            [(0, cards[1]), (1, cards[3])]
        );
        assert_eq!(g.phase, Phase::Main);
        assert!(g.observe().visible_top.is_empty());
    }

    #[test]
    fn only_the_authorized_inspector_sees_positions() {
        let mut g = zh_fixture();
        g.enable_player(0, None).unwrap();
        g.seats[0].prizes.sort_unstable_by(|a, b| b.cmp(a));
        g.defer(Pending::Item(items::Selection::Program(
            items::program::Stage::AcknowledgePrizes,
        )));
        assert_eq!(g.observe().visible_top, g.seats[0].prizes);
        choose(&mut g, |a| *a == Action::Skip);
        assert!(g.observe().visible_top.is_empty());
        assert!(g.observe().boards[0].face_up_prizes.is_empty());
    }

    #[test]
    fn prize_trigger_and_last_knockout_are_resumed_exactly_once() {
        let mut g = zh_fixture();
        g.enable_player(0, None).unwrap();
        g.seats[1].field.truncate(1);
        g.seats[1].field[0].damage = 130;
        g.seats[0].prizes[1] = zh("cn-91ac4640e59f4c79");
        g.finish_turn();
        assert_eq!(
            g.observe().pending,
            Some(Pending::Claim {
                remaining: 1,
                selected: 0
            })
        );
        select(&mut g, 1);
        assert!(matches!(
            g.pending,
            Some(Pending::Ability(Link::LuckyPrize, _))
        ));
        let mut extra = false;
        for seed in 0..32 {
            let mut test = g.clone();
            test.rng = ChaCha8Rng::seed_from_u64(seed);
            select(&mut test, 0);
            if test.audit_coins() == [true] {
                extra = true;
                assert!(matches!(test.pending, Some(Pending::Claim { .. })));
                select(&mut test, 0);
                assert_eq!(test.seats[0].prizes.len(), 4);
                assert_eq!(test.seats[0].taken_in_turn, 2);
            }
            assert_eq!(test.outcome.unwrap().reason, Reason::EmptyField);
            assert_eq!(test.turn, 3);
        }
        assert!(extra);
    }

    #[test]
    fn checkup_order_is_local_in_mainland_and_belongs_to_next_player_in_english() {
        let mut g = zh_fixture();
        g.enable_player(0, None).unwrap();
        g.seats[0].field[1] = Unit::new(zh("cn-d32eb73bfd1590f1"), 0);
        g.seats[0].field[0].status.poisoned = true;
        g.finish_turn();
        assert_eq!(g.actor, 0);
        assert!(matches!(
            &g.observe().check_effects[..],
            [CheckEffect::Conditions, CheckEffect::Blessing { .. }]
        ));
        let mut heal_first = g.clone();
        select(&mut g, 0);
        select(&mut heal_first, 1);
        assert_eq!(g.seats[0].field[0].damage, 0);
        assert_eq!(heal_first.seats[0].field[0].damage, 10);
        assert_eq!((g.actor, g.turn), (1, 4));

        for seat in [0, 1] {
            let mut e = fixture();
            e.enable_player(seat, None).unwrap();
            e.seats[0].field[0].status.poisoned = true;
            e.seats[1].field[0] = Unit::new(id("sv10-96"), 0);
            e.finish_turn();
            if seat == 1 {
                assert_eq!(e.pending, Some(Pending::CheckOrder));
                assert_eq!(e.actor, 1);
                select(&mut e, 1);
            }
            assert_eq!((e.actor, e.turn), (1, 4));
            assert_eq!(e.seats[0].field[0].damage, 30);
        }
    }

    #[test]
    fn both_sides_finish_checkup_before_knockouts_and_off_turn_prize_choice() {
        let mut g = zh_fixture();
        g.enable_player(1, None).unwrap();
        for s in &mut g.seats {
            s.field[0].damage = 120;
            s.field[0].status.poisoned = true;
        }
        g.finish_turn();
        assert_eq!(g.actor, 1);
        assert!(g.seats.iter().all(|p| p.promote));
        assert_eq!(g.seats[0].prizes.len(), 6);
        select(&mut g, 3);
        assert_eq!(g.seats[0].prizes.len(), 5);
        assert_eq!(g.seats[1].prizes.len(), 5);
        assert_eq!(g.phase, Phase::Promote);
        g.step(0).unwrap();
        g.step(0).unwrap();
        assert_eq!((g.actor, g.turn), (1, 4));
        assert_eq!(g.seats[1].taken_in_turn, 0);
    }

    #[test]
    fn time_called_on_first_players_turn_allows_reply_but_no_final_checkup() {
        let mut g = zh_fixture();
        g.enable_player(1, Some(Format::Fuzhou2026)).unwrap();
        g.seats[1].prizes.truncate(2);
        g.update_clock(2_100_000).unwrap();
        g.finish_turn();
        assert_eq!(g.turn, 4);
        g.seats[1].field[0].status.poisoned = true;
        g.finish_turn();
        assert_eq!(g.seats[1].field[0].damage, 0);
        assert_eq!(
            g.outcome,
            Some(Outcome {
                reason: Reason::Time,
                winner: Some(1)
            })
        );
        assert!(g.concede().is_err());
    }
}

#[cfg(test)]
mod clock_integration {
    use super::*;
    use crate::game::tests::{choose, zh_fixture};

    #[test]
    fn international_timeout_counts_turns_independently_of_actions() {
        for swiss in [true, false] {
            let mut g = zh_fixture();
            let format = if swiss {
                Format::InternationalSwiss { round_minutes: 30 }
            } else {
                Format::InternationalElimination { round_minutes: 30 }
            };
            g.enable_player(1, Some(format)).unwrap();
            g.seats[0].prizes.truncate(4);
            g.update_clock(1_800_000).unwrap();
            for turn in 3..=6 {
                assert_eq!(g.turn, turn);
                assert!(g.outcome.is_none());
                g.update_clock(1_800_000 + u64::from(turn)).unwrap();
                choose(&mut g, |action| *action == Action::End);
            }
            assert_eq!(
                g.outcome,
                Some(Outcome {
                    winner: (!swiss).then_some(0),
                    reason: Reason::Time
                })
            );
            assert_eq!(g.turn, 6);
        }
    }

    #[test]
    fn fuzhou_overtime_waits_for_the_whole_prize_claim() {
        let mut g = zh_fixture();
        g.enable_player(0, Some(Format::Fuzhou2026)).unwrap();
        g.seats[0].prizes.truncate(3);
        g.seats[1].prizes.truncate(4);
        g.update_clock(2_100_000).unwrap();
        g.finish_turn();
        g.finish_turn();
        assert_eq!(g.turn, 5);
        assert!(g.outcome.is_none());
        g.seats[1].field[1].damage = 130;
        g.settle_main();
        assert!(g.outcome.is_none());
        assert!(matches!(
            g.pending,
            Some(Pending::Claim { remaining: 1, .. })
        ));
        g.step(0).unwrap();
        assert_eq!(
            g.outcome,
            Some(Outcome {
                winner: Some(0),
                reason: Reason::Time
            })
        );
        assert_eq!(g.seats[0].prizes.len(), 2);
    }
}
