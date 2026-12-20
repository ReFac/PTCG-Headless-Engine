//! Independent native worlds for open-list PIMC. The current actor can see
//! everything used for conditioning. No true hidden order seeds a shuffle.
use super::*;

impl Game<'_> {
    /// Prepare the prior once from this exact root. Draw a fresh world for
    /// each tree. A missing sample means the observation policy must play.
    pub(crate) fn pimc_world(&self, prior: &HandPrior, rng: &mut impl Rng) -> Option<Self> {
        if self.player.is_some() || self.retry.is_some() || self.outcome.is_some() {
            return None;
        }
        let world = match self.phase {
            Phase::ChooseFirst => {
                let mut world = self.opening_world(rng)?;
                for (i, seat) in world.seats.iter_mut().enumerate() {
                    seat.deck.clone_from(&self.decklists[i]);
                }
                world
            }
            Phase::Setup | Phase::Bonus => self.pimc_opening(rng)?,
            Phase::Resolve => self.pimc_resolution(prior, rng, false)?,
            _ => prior.sample(self, rng)?,
        };
        // All three trees must use the same action indexing. An unmodelled
        // dependency on a hidden choice cannot silently shift a visit count.
        (world.legal() == self.legal()).then_some(world)
    }

    fn pimc_opening(&self, rng: &mut impl Rng) -> Option<Self> {
        if self.turn != 0 || self.mulligan_judge.is_some() {
            return None;
        }
        let a = self.actor;
        let b = 1 - a;
        let view = self.boards_for(a);
        let foe = &view[b];
        let cards = &self.catalog.cards;
        let mut world = self.clone();
        world.rng = ChaCha8Rng::seed_from_u64(rng.gen());
        let mut pool = self.unknown_pool(a)?;
        pool.shuffle(rng);
        let own = &mut world.seats[a];
        if pool.len() != own.deck.len() + own.prizes.len() || foe.hand_count != 7 {
            return None;
        }
        own.prizes = pool.split_off(own.deck.len());
        own.deck = pool;
        let mut other = Seat {
            deck: self.decklists[b].clone(),
            ..Default::default()
        };
        // If the opponent announced an extra mulligan, only that fact is
        // public. Generate its unseen failed seven, then sample the retries.
        if foe.mulligan_announced {
            let mut failed: Vec<_> = other
                .deck
                .iter()
                .copied()
                .filter(|&id| !cards[id].basic())
                .collect();
            if failed.len() < 7 {
                return None;
            }
            failed.shuffle(rng);
            failed.truncate(7);
            other.reveals.push(failed);
        }
        other.prepare(cards, &mut world.rng, None);
        if !foe.mulligan_announced {
            other.reveals.clear();
        }
        other.reveals.splice(..0, foe.reveals.iter().cloned());
        other.mulligans = other.reveals.len();
        // Public setup order determines whether the other seat already
        // committed. Do not copy a hidden starter or hidden bench size.
        let committed = self.phase == Phase::Bonus
            || self.bonus_taken[a]
            || (!foe.mulligan_announced
                && (foe.mulligans, b != self.first) < (view[a].mulligans, a != self.first));
        if committed {
            let starter = other
                .hand
                .iter()
                .position(|&id| cards[id].opening_role().can_place(true))?;
            other.field.push(Unit::new(other.hand.remove(starter), 0));
        }
        world.seats[b] = other;
        world.bonus_taken[b] = false;
        Some(world)
    }

    /// The visible part of the opposing draw pile only. These are physical
    /// copies in addition to the public board, not past reveal events.
    pub(crate) fn pimc_foe_top(&self) -> Vec<usize> {
        self.pimc_windows().map(|(_, foe)| foe).unwrap_or_default()
    }

    /// Separate both seats' current inspection windows. The protocol sends
    /// top-ten through the public return log and Flute through the board.
    fn pimc_windows(&self) -> Option<(Vec<Id>, Vec<Id>)> {
        use techniques::commands::{Command, InspectDeck};
        if self.phase != Phase::Resolve {
            return None;
        }
        let b = 1 - self.actor;
        let mut own_top = self.visible_top();
        let mut other_top = self.trainer_reveal(b);
        match self.pending? {
            Pending::Borrow(borrow::Selection::Source(borrow::Invocation::TopTen)) => {
                let foe = &self.seats[b];
                let start = foe
                    .revealed_returns
                    .len()
                    .checked_sub(foe.deck.len().min(10))?;
                other_top = foe.revealed_returns[start..].to_vec();
            }
            Pending::Ability(Link::PsychicVision, _) => {
                if !self.seats[b].deck.is_empty() {
                    other_top.push(*own_top.first()?);
                    own_top.remove(0);
                }
            }
            Pending::Ability(Link::StarGazing, _)
            | Pending::Process(Technique::Execute(Command::Plan(
                InspectDeck::EnemyShuffle | InspectDeck::Reorder(true, ..),
            ))) => other_top = std::mem::take(&mut own_top),
            _ => {}
        }
        Some((own_top, other_top))
    }

    /// V20 uses the PIMC window and inspection rules plus the same hand
    /// posterior for ordinary choices such as discarded energy or damage targets.
    pub(crate) fn forecast_resolution_world(
        &self,
        prior: &HandPrior,
        rng: &mut impl Rng,
    ) -> Option<Self> {
        if self.phase != Phase::Resolve
            || self.player.is_some()
            || self.retry.is_some()
            || self.outcome.is_some()
        {
            return None;
        }
        let world = self.pimc_resolution(prior, rng, true)?;
        (world.legal() == self.legal()).then_some(world)
    }

    fn pimc_resolution(
        &self,
        prior: &HandPrior,
        rng: &mut impl Rng,
        infer_fallback: bool,
    ) -> Option<Self> {
        use items::{
            program::{Instruction, Stage},
            Selection as Item,
        };
        use techniques::commands::{Command, InspectDeck, Source};
        let pending = self.pending?;
        let a = self.actor;
        let b = 1 - a;
        if (0..2).any(|seat| self.unclaimed_prizes(seat).next().is_some()) {
            return None;
        }
        let mut base = self.clone();
        let inspected = self.inspected_hand();
        let (mut own_top, other_top) = self.pimc_windows()?;
        let mut bottom = false;
        let reserved = pending == Pending::Item(Item::Codebreaking { second: true });
        let full = !reserved
            && (self.deck_choice() || matches!(pending, Pending::Item(s) if s.full_search()));
        match pending {
            // The current view lacks an earlier privately reserved choice.
            Pending::Item(Item::Program(Stage::Arrange(_, 1..)))
            | Pending::Process(Technique::Execute(Command::Plan(InspectDeck::Stack(1..))))
            | Pending::Claim { .. } => return None,
            _ if reserved => {
                // Infer the first pick from registration, hand, public zones,
                // known prizes and the *remaining* eligible multiset. Never
                // read the pinned slot of the live deck.
                if self.remembered_prizes().len() != self.seats[a].prizes.len() {
                    return None;
                }
            }
            _ if full => own_top.clear(),
            _ if !inspected.is_empty() => {
                // The observed hand is a sorted multiset. Pin all copies,
                // never the original ordering or a hidden payment index.
                base.seats[b].known_hand.clone_from(&inspected);
            }
            Pending::Item(Item::Program(Stage::AcknowledgePrizes)) => {
                base.seats[a].known_prizes = std::mem::take(&mut own_top);
            }
            Pending::Item(Item::Program(Stage::Look(Instruction::Dusk, ..))) => bottom = true,
            Pending::Recon
            | Pending::Attract
            | Pending::Generator(_)
            | Pending::Ability(
                Link::PsychicVision
                | Link::StarGazing
                | Link::TopDragon
                | Link::TopThree
                | Link::MetalMaker
                | Link::EvolveAttach
                | Link::FullBloom
                | Link::EnergizedSteps
                | Link::EnergizingPresent
                | Link::RulersRoar
                | Link::Snack,
                _,
            )
            | Pending::Process(Technique::Execute(
                Command::Take(Source::Top(_), ..)
                | Command::Plan(
                    InspectDeck::EnemyShuffle
                    | InspectDeck::Reorder(..)
                    | InspectDeck::Discard
                    | InspectDeck::Bottom
                    | InspectDeck::CollectOrDraw(_),
                ),
            ))
            | Pending::Item(
                Item::Pokegear | Item::Program(Stage::Look(..) | Stage::Arrange(_, 0)),
            ) => {}
            Pending::Borrow(_)
            | Pending::Follow(_)
            | Pending::CheckOrder
            | Pending::KnockoutOrder
            | Pending::AttachmentOrder { .. }
            | Pending::Item(Item::Program(Stage::Venue(..) | Stage::Hand(..) | Stage::Field(..)))
            | Pending::Arena(arena::Decision::Surf)
            | Pending::Share(_)
            | Pending::BurnVenue
            | Pending::Blower
            | Pending::City(_)
            | Pending::Charge(..)
            | Pending::Restore(_) => {}
            _ if infer_fallback => {
                if !other_top.is_empty() {
                    return None;
                }
                return self.extended_resolution(Some(prior), rng);
            }
            _ => return self.extended_resolution_world(rng),
        }
        base.pending = None;
        base.phase = if full { Phase::Search } else { Phase::Main };
        // With a newly inspected hand or an enemy peek, use a uniform
        // conditional sample. The cached distribution predates that evidence.
        let mut world = if !inspected.is_empty() || !other_top.is_empty() {
            base.sample_world(rng)?
        } else {
            prior.sample(&base, rng)?
        };
        if !other_top.is_empty() {
            let foe = &mut world.seats[b];
            let n = foe.hand.len().checked_sub(foe.known_hand.len())?;
            for id in &foe.known_hand {
                let index = foe.hand.iter().position(|x| x == id)?;
                foe.hand.swap_remove(index);
            }
            foe.deck.append(&mut foe.hand);
            condition_top(foe, &other_top, rng)?;
            foe.hand.extend(foe.deck.drain(..n));
            foe.hand.extend_from_slice(&foe.known_hand);
            foe.hand.shuffle(rng);
        }
        if reserved {
            let mut ids = world.seats[a].deck.clone();
            for id in own_top {
                let i = ids.iter().position(|&x| x == id)?;
                ids.swap_remove(i);
            }
            if ids.len() != 1 {
                return None;
            }
            own_top = ids;
        }
        if !own_top.is_empty() {
            let seat = &mut world.seats[a];
            condition_top(seat, &own_top, rng)?;
            if bottom {
                seat.deck.reverse();
            }
        }
        world.phase = self.phase;
        world.pending = self.pending;
        (world.visible_top() == self.visible_top()
            && world.inspected_hand() == inspected
            && world.trainer_reveal(b) == self.trainer_reveal(b))
        .then_some(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neural::hand::HandNet;
    use items::{
        program::{Instruction, Stage},
        Selection as Item,
    };
    use techniques::commands::{Command, InspectDeck};

    fn hand(g: &Game<'_>) -> HandPrior {
        let net = HandNet::uniform_for_test("en");
        net.prepare(g)
    }

    fn state(g: &Game<'_>) -> Vec<u8> {
        serde_json::to_vec(&g.observe()).unwrap()
    }

    fn compare(g: &Game<'_>, alt: &Game<'_>) {
        let before = state(g);
        assert_eq!(state(alt), before);
        let sample = |root: &Game<'_>, seed, forecast| {
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let w = if forecast {
                root.forecast_resolution_world(&hand(root), &mut rng)
            } else {
                root.pimc_world(&hand(root), &mut rng)
            }
            .unwrap_or_else(|| panic!("{:?} {:?}", g.phase, g.pending));
            assert_eq!(w.inventory(), g.inventory());
            assert_eq!(state(&w), before, "{:?} {:?}", g.phase, g.pending);
            (
                w.seats.map(|p| {
                    (
                        p.hand,
                        p.deck,
                        p.prizes,
                        p.known_prizes,
                        p.field.into_iter().map(|u| u.stack).collect::<Vec<_>>(),
                    )
                }),
                w.rng,
            )
        };
        for forecast in [false, true] {
            if forecast && g.phase != Phase::Resolve {
                continue;
            }
            for seed in 0..3 {
                assert_eq!(sample(g, seed, forecast), sample(alt, seed, forecast));
            }
            assert_ne!(sample(g, 0, forecast), sample(g, 1, forecast));
        }
        assert_eq!(state(g), before);
    }

    fn game(seed: u64) -> Game<'static> {
        let d: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        Game::new(crate::game::tests::catalog(), [&d; 2], seed, 1024).unwrap()
    }

    fn place(g: &mut Game<'_>) {
        let i = g
            .legal()
            .iter()
            .position(|a| *a == Action::Ready)
            .unwrap_or(0);
        g.step(i).unwrap();
    }

    #[test]
    fn forecast_uses_the_hand_posterior_without_changing_legacy_samples() {
        let mut g = game(72);
        while g.turn == 0 {
            place(&mut g);
        }
        g.apply(Action::End);
        let b = 1 - g.actor;
        g.seats[b].known_hand = vec![g.seats[b].hand[0]];
        assert!(g.retention_slots().is_some());
        assert!(g
            .forecast_resolution_world(&hand(&g), &mut ChaCha8Rng::seed_from_u64(0))
            .is_none());
        let mut alt = g.clone();
        let p = &mut alt.seats[b];
        std::mem::swap(&mut p.hand[1], &mut p.deck[0]);
        p.prizes.reverse();
        for pending in [
            Pending::Spread(1),
            Pending::Rod(3),
            Pending::Item(Item::CrispinHand),
        ] {
            g.defer(pending);
            alt.defer(pending);
            compare(&g, &alt);
            let prior = hand(&g);
            let mut base = g.clone();
            base.phase = if matches!(pending, Pending::Item(_)) {
                Phase::Search
            } else {
                Phase::Main
            };
            base.pending = None;
            let mut differs = false;
            for seed in 0..8 {
                let rng = || ChaCha8Rng::seed_from_u64(seed);
                let zones = |w: Game<'_>| w.seats.map(|p| (p.hand, p.deck, p.prizes));
                let expected = zones(prior.sample(&base, &mut rng()).unwrap());
                let legacy = zones(base.sample_world(&mut rng()).unwrap());
                let forecast = g.forecast_resolution_world(&prior, &mut rng()).unwrap();
                assert_eq!(zones(forecast), expected);
                assert_eq!(
                    zones(g.extended_resolution_world(&mut rng()).unwrap()),
                    legacy
                );
                differs |= expected[b].0 != legacy[b].0;
            }
            assert!(differs);
        }
    }

    #[test]
    fn all_opening_stages_hide_the_other_seat_and_true_shuffle() {
        let mut bonus = false;
        let mut hidden = false;
        let mut announced = false;
        for seed in 0..64 {
            let mut g = game(seed);
            while g.turn == 0 {
                let mut alt = g.clone();
                alt.rng = ChaCha8Rng::seed_from_u64(1285);
                for p in &mut alt.seats {
                    p.deck.reverse();
                    p.prizes.reverse();
                }
                let q = &mut alt.seats[1 - g.actor];
                q.hand.reverse();
                if !q.field.is_empty() {
                    hidden = true;
                    std::mem::swap(&mut q.field[0].stack[0], &mut q.hand[0]);
                }
                announced |= g.boards_for(g.actor)[1 - g.actor].mulligan_announced;
                bonus |= g.phase == Phase::Bonus;
                compare(&g, &alt);
                place(&mut g);
            }
            if bonus && hidden && announced {
                break;
            }
        }
        assert!(bonus && hidden && announced);
    }

    #[test]
    fn both_ends_of_both_decks_hand_and_prize_evidence_survive_sampling() {
        let mut g = game(72);
        while g.turn == 0 {
            place(&mut g);
        }
        g.apply(Action::End);
        let a = g.actor;
        let b = 1 - a;
        g.seats[b].known_hand = vec![g.seats[b].hand[0]];
        g.seats[a].face_up = 1;
        g.seats[b].face_up = 1;
        g.seats[a].known_prizes = g.seats[a].prizes.clone();
        g.seats[a].known_prizes.sort_unstable();
        let mut alt = g.clone();
        alt.rng = ChaCha8Rng::seed_from_u64(789);
        for seat in &mut alt.seats {
            seat.prizes[1..].reverse();
            let len = seat.deck.len();
            seat.deck[8..len - 10].reverse();
        }
        alt.seats[b].hand.reverse();
        alt.seats[b].known_prizes = alt.seats[b].prizes.clone();
        alt.seats[b].known_prizes.sort_unstable();
        compare(&g, &alt);
        for pending in [
            Pending::Recon,
            Pending::Ability(Link::PsychicVision, 0),
            Pending::Ability(Link::StarGazing, 0),
            Pending::Item(Item::Program(Stage::Look(Instruction::Dusk, 7, 1, 0))),
            Pending::Item(Item::Program(Stage::Look(Instruction::Flute, 5, 1, 0))),
            Pending::Item(Item::Program(Stage::AcknowledgePrizes)),
            Pending::Item(Item::Program(Stage::Venue(Stadium::Academy, None))),
            Pending::Item(Item::Codebreaking { second: false }),
            Pending::Item(Item::Codebreaking { second: true }),
            Pending::Process(Technique::Execute(Command::Plan(InspectDeck::Reorder(
                true, 3, 1,
            )))),
            Pending::Process(Technique::Execute(Command::Plan(InspectDeck::HandTools))),
        ] {
            g.defer(pending);
            alt.defer(pending);
            compare(&g, &alt);
        }
        g.seats[a].known_prizes.clear();
        for pending in [
            Pending::Item(Item::Codebreaking { second: true }),
            Pending::Item(Item::Program(Stage::Arrange(2, 1))),
            Pending::Process(Technique::Execute(Command::Plan(InspectDeck::Stack(1)))),
            Pending::Claim {
                remaining: 1,
                selected: 0,
            },
        ] {
            g.defer(pending);
            assert!(g
                .pimc_world(&hand(&g), &mut ChaCha8Rng::seed_from_u64(123))
                .is_none());
            assert!(g
                .forecast_resolution_world(&hand(&g), &mut ChaCha8Rng::seed_from_u64(123))
                .is_none());
        }
    }

    #[test]
    fn opponent_window_is_additive_to_public_hand_and_prizes() {
        let mut g = game(133);
        while g.turn == 0 {
            place(&mut g);
        }
        let b = 1 - g.actor;
        let foe = &mut g.seats[b];
        foe.known_hand = vec![foe.hand[0]];
        foe.face_up = 1;
        let top: Vec<_> = foe.deck.iter().rev().take(10).copied().collect();
        foe.revealed_returns.push(foe.prizes[0]); // earlier, unrelated reveal
        foe.revealed_returns.extend_from_slice(&top);
        assert!(g.pimc_foe_top().is_empty());
        for (pending, count) in [
            (
                Pending::Borrow(borrow::Selection::Source(borrow::Invocation::TopTen)),
                10,
            ),
            (Pending::Ability(Link::PsychicVision, 0), 1),
            (Pending::Ability(Link::StarGazing, 0), 2),
            (
                Pending::Item(Item::Program(Stage::Look(Instruction::Flute, 5, 1, 0))),
                5,
            ),
            (
                Pending::Process(Technique::Execute(Command::Plan(InspectDeck::Reorder(
                    true, 3, 0,
                )))),
                3,
            ),
            (Pending::Recon, 0),
        ] {
            g.defer(pending);
            assert_eq!(g.pimc_foe_top(), top[..count]);
            let mut alt = g.clone();
            let opponent = &mut alt.seats[b];
            std::mem::swap(&mut opponent.hand[1], &mut opponent.deck[0]);
            std::mem::swap(&mut opponent.prizes[1], &mut opponent.deck[1]);
            compare(&g, &alt);
            let world = g
                .pimc_world(&hand(&g), &mut ChaCha8Rng::seed_from_u64(9))
                .unwrap();
            let foe = &world.seats[b];
            assert_eq!(
                foe.deck
                    .iter()
                    .rev()
                    .copied()
                    .take(count)
                    .collect::<Vec<_>>(),
                top[..count]
            );
            assert!(foe.hand.contains(&g.seats[b].known_hand[0]));
            assert_eq!(foe.prizes[0], g.seats[b].prizes[0]);
        }
    }
}
