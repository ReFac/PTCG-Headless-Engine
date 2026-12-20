//! Extra determinizations for the open-list planner. No change to the
//! sampler used by the frozen policies or to the rules of the live game.
use super::*;
use crate::neural::hand::HandPrior;
mod pimc;

/// Restrict an already sampled draw pile to an observed top window. Unseen
/// prizes are exchangeable with the tail until the actor knows their multiset.
/// Never call this on the live seats.
fn condition_top(seat: &mut Seat, top: &[Id], rng: &mut impl Rng) -> Option<()> {
    let n = seat.deck.len().checked_sub(top.len())?;
    let free = seat.known_prizes.is_empty();
    let mut pool = std::mem::take(&mut seat.deck);
    if free {
        for (i, id) in seat.prizes.iter().enumerate() {
            if seat.face_up & (1 << i) == 0 {
                pool.push(*id);
            }
        }
    }
    for id in top {
        let i = pool.iter().position(|x| x == id)?;
        pool.swap_remove(i);
    }
    pool.shuffle(rng);
    if free {
        for (i, id) in seat.prizes.iter_mut().enumerate() {
            if seat.face_up & (1 << i) == 0 {
                *id = pool.pop()?;
            }
        }
    }
    if pool.len() != n {
        return None;
    }
    pool.extend(top.iter().rev().copied());
    seat.deck = pool;
    Some(())
}

impl Game<'_> {
    /// A synthetic opening. Only the actor's hand and committed starters
    /// are conditioned on. The opposing face-down setup is replayed from a
    /// fresh legal seven, even if the other seat already committed.
    pub(crate) fn opening_world(&self, rng: &mut impl Rng) -> Option<Self> {
        if self.player.is_some()
            || self.turn != 0
            || self.retry.is_some()
            || self.mulligan_judge.is_some()
            || !matches!(self.phase, Phase::ChooseFirst | Phase::Setup)
        {
            return None;
        }
        let mut b = self.clone();
        b.rng = ChaCha8Rng::seed_from_u64(rng.gen());
        if self.phase == Phase::ChooseFirst {
            return Some(b);
        }
        let a = self.actor;
        let view = self.boards_for(a);
        let foe = &view[1 - a];
        if self.bonus_taken[a]
            || !view[a].field.is_empty()
            || foe.mulligan_announced
            || foe.hand_count != 7
            || self.seats[a].hand.len() != 7
        {
            return None;
        }
        let mut pool = self.unknown_pool(a)?;
        pool.shuffle(rng);
        let own = &mut b.seats[a];
        if pool.len() != own.deck.len() + own.prizes.len() {
            return None;
        }
        own.prizes = pool.split_off(own.deck.len());
        own.deck = pool;
        let mut opponent = Seat {
            deck: self.decklists[1 - a].clone(),
            ..Default::default()
        };
        opponent.prepare(&self.catalog.cards, &mut b.rng, None);
        opponent.mulligans = foe.mulligans;
        opponent.reveals = foe.reveals.to_vec();
        b.seats[1 - a] = opponent;
        b.bonus_taken = [false; 2];
        Some(b)
    }

    /// Only explicitly audited decisions. Never treat a pinned top card,
    /// a concealed payment, or a partially revealed prize as a free shuffle.
    pub(crate) fn resolution_world(&self, rng: &mut impl Rng) -> Option<Self> {
        self.sample_resolution(self.resolution_phase()?, &[], None, rng)
    }

    fn resolution_phase(&self) -> Option<Phase> {
        use items::Selection as S;
        if self.phase != Phase::Resolve
            || self.player.is_some()
            || self.retry.is_some()
            || !self.inspected_hand().is_empty()
        {
            return None;
        }
        let full = match self.pending? {
            Pending::Item(
                S::Program(items::program::Stage::Find(..))
                | S::CrispinHand
                | S::CrispinAttach(_)
                | S::Orb
                | S::Trolley(_)
                | S::ColressStadium
                | S::ColressEnergy
                | S::Pro(_),
            )
            | Pending::MachineEvo(_)
            | Pending::Turbo(_)
            | Pending::Pump(..)
            | Pending::FirePump(..) => true,
            Pending::Item(S::Trumpet(_) | S::Sada(_) | S::Retrieval { .. } | S::Scrapper(_))
            | Pending::Jewels
            | Pending::Hawk
            | Pending::Spread(_)
            | Pending::Snipe(_)
            | Pending::Arc(_)
            | Pending::BreakEnergy
            | Pending::Shadow
            | Pending::Trim(_) => false,
            _ => return None,
        };
        // item_private returns a sorted full-deck multiset for the listed
        // searches. All other visible_top modes can encode an ordered peek.
        if !self.visible_top().is_empty()
            && !matches!(self.pending, Some(Pending::Item(s)) if full && s.full_search())
        {
            return None;
        }
        Some(if full { Phase::Search } else { Phase::Main })
    }

    /// Extra audited choices for the new planner. Opponent peeks, reordered
    /// stacks, prize claims and other unreviewed choices still use the policy.
    pub(crate) fn extended_resolution_world(&self, rng: &mut impl Rng) -> Option<Self> {
        self.extended_resolution(None, rng)
    }

    fn extended_resolution(&self, prior: Option<&HandPrior>, rng: &mut impl Rng) -> Option<Self> {
        use extra::Follow;
        use items::{
            program::{Instruction, Stage},
            Selection as S,
        };
        if self.phase != Phase::Resolve
            || self.player.is_some()
            || self.retry.is_some()
            || !self.inspected_hand().is_empty()
        {
            return None;
        }
        let pending = self.pending?;
        let peek = match pending {
            Pending::Recon
            | Pending::Attract
            | Pending::Generator(_)
            | Pending::Item(S::Pokegear) => true,
            Pending::Item(S::Program(Stage::Look(card, ..)))
                if !matches!(card, Instruction::Flute | Instruction::Dusk) =>
            {
                true
            }
            Pending::Item(S::Program(Stage::Recover(..)))
            | Pending::Arena(arena::Decision::Prism(_) | arena::Decision::Garden)
            | Pending::Ability(
                Link::LastDitchCatch | Link::PsychicDrawTwo | Link::PsychicDrawThree,
                _,
            )
            | Pending::Follow(
                Follow::BoardFuel(..) | Follow::HandFuel(..) | Follow::Gather | Follow::SwitchIn(_),
            )
            | Pending::Ash(_)
            | Pending::Rod(_)
            | Pending::Magnet(_)
            | Pending::PumpStart(_) => false,
            _ if self.deck_choice() => false,
            _ => return self.sample_resolution(self.resolution_phase()?, &[], prior, rng),
        };
        let top = self.visible_top();
        if peek == top.is_empty() {
            return None;
        }
        let phase = if self.deck_choice() {
            Phase::Search
        } else {
            Phase::Main
        };
        self.sample_resolution(phase, &top, prior, rng)
    }

    // Removing the pending choice here changes neither the rival's unknown
    // hand slots nor the public evidence used to build the posterior.
    fn sample_resolution(
        &self,
        phase: Phase,
        top: &[Id],
        prior: Option<&HandPrior>,
        rng: &mut impl Rng,
    ) -> Option<Self> {
        let mut base = self.clone();
        base.phase = phase;
        base.pending = None;
        let mut world = match prior {
            Some(prior) => prior.sample(&base, rng)?,
            None => base.sample_world(rng)?,
        };
        if !top.is_empty() {
            condition_top(&mut world.seats[self.actor], top, rng)?;
        }
        world.phase = Phase::Resolve;
        world.pending = self.pending;
        Some(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_peeks_preserve_visible_slots_without_reusing_hidden_deals() {
        use items::{
            program::{Instruction, Stage},
            Selection as S,
        };
        let d = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let mut g = Game::new(super::super::tests::catalog(), [&d; 2], 87, 1024).unwrap();
        while g.turn() == 0 {
            let i = g
                .legal()
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(i).unwrap();
        }
        let a = g.actor;
        g.phase = Phase::Resolve;
        g.seats[a].face_up = 1;
        for pending in [
            Pending::Recon,
            Pending::Attract,
            Pending::Generator(2),
            Pending::Item(S::Pokegear),
            Pending::Item(S::Program(Stage::Look(Instruction::Bugs, 7, 2, 0))),
        ] {
            g.pending = Some(pending);
            let top = g.visible_top();
            let mut alt = g.clone();
            let own = &mut alt.seats[a];
            let end = own.deck.len() - top.len();
            own.deck[..end].reverse();
            std::mem::swap(&mut own.deck[0], &mut own.prizes[1]);
            let other = &mut alt.seats[1 - a];
            std::mem::swap(&mut other.hand[0], &mut other.deck[0]);
            other.prizes.reverse();
            assert_eq!(
                serde_json::to_vec(&g.observe()).unwrap(),
                serde_json::to_vec(&alt.observe()).unwrap()
            );
            let mut tails = std::collections::HashSet::new();
            for seed in 0..10 {
                let sample = |base: &Game<'_>| {
                    let world = base
                        .extended_resolution_world(&mut ChaCha8Rng::seed_from_u64(seed))
                        .unwrap();
                    assert_eq!(world.visible_top(), top);
                    assert_eq!(world.legal(), g.legal());
                    assert_eq!(world.inventory(), g.inventory());
                    assert_eq!(world.seats[a].prizes[0], g.seats[a].prizes[0]);
                    world.seats.map(|p| (p.hand, p.deck, p.prizes))
                };
                let actual = sample(&g);
                assert_eq!(actual, sample(&alt));
                tails.insert(actual[a].1.clone());
            }
            assert!(tails.len() > 1);
            let mut known = g.clone();
            let own = &mut known.seats[a];
            own.known_prizes = own.prizes.clone();
            own.known_prizes.sort_unstable();
            let world = known
                .extended_resolution_world(&mut ChaCha8Rng::seed_from_u64(0))
                .unwrap();
            let mut ids = world.seats[a].prizes.clone();
            ids.sort_unstable();
            assert_eq!(ids, known.remembered_prizes());
        }
        for pending in [
            Pending::Item(S::Program(Stage::Look(Instruction::Flute, 5, 1, 0))),
            Pending::Item(S::Program(Stage::Look(Instruction::Dusk, 7, 1, 0))),
            Pending::Item(S::Codebreaking { second: true }),
            Pending::Claim {
                remaining: 1,
                selected: 0,
            },
        ] {
            g.pending = Some(pending);
            assert!(g
                .extended_resolution_world(&mut ChaCha8Rng::seed_from_u64(42))
                .is_none());
        }
    }
    #[test]
    fn face_down_opening_is_not_a_planning_input() {
        let d: Deck = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let deal = Game::prepare(super::super::tests::catalog(), [&d; 2], 1024).unwrap();
        let g = (0..64)
            .find_map(|seed| {
                let mut g = deal(seed);
                g.step(0).unwrap();
                g.opening_world(&mut ChaCha8Rng::seed_from_u64(42))
                    .map(|_| g)
            })
            .unwrap();
        let mut alt = g.clone();
        let other = 1 - g.actor;
        alt.rng = ChaCha8Rng::seed_from_u64(981);
        alt.seats[other].hand.reverse();
        for p in &mut alt.seats {
            p.deck.reverse();
            std::mem::swap(&mut p.deck[0], &mut p.prizes[0]);
        }
        let sample = |g: &Game<'_>| {
            let w = g
                .opening_world(&mut ChaCha8Rng::seed_from_u64(123))
                .unwrap();
            assert_eq!(w.legal(), g.legal());
            assert_eq!(w.inventory(), g.inventory());
            (w.seats.map(|p| (p.hand, p.prizes, p.deck)), w.rng)
        };
        assert_eq!(sample(&g), sample(&alt));
    }

    #[test]
    fn resolution_respects_private_search_and_refuses_ordered_peeks() {
        let d: Deck = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let mut g = Game::new(super::super::tests::catalog(), [&d; 2], 45, 1024).unwrap();
        while g.turn() == 0 {
            let i = g
                .legal()
                .iter()
                .position(|x| matches!(x, Action::Ready))
                .unwrap_or(0);
            g.step(i).unwrap();
        }
        let mut rng = ChaCha8Rng::seed_from_u64(231);
        g.phase = Phase::Resolve;
        g.pending = Some(Pending::Item(items::Selection::CrispinHand));
        let sample = g.resolution_world(&mut rng).unwrap();
        assert_eq!(sample.inventory(), g.inventory());
        assert_eq!(sample.legal(), g.legal());
        let mut altered = g.clone();
        altered.seats[g.actor].deck.reverse();
        altered.seats[1 - g.actor].deck.reverse();
        altered.seats[1 - g.actor].hand.reverse();
        let second = altered
            .resolution_world(&mut ChaCha8Rng::seed_from_u64(231))
            .unwrap();
        assert_eq!(
            sample.seats.map(|p| (p.hand, p.deck, p.prizes)),
            second.seats.map(|p| (p.hand, p.deck, p.prizes))
        );
        for pending in [
            Pending::Recon,
            Pending::Attract,
            Pending::Item(items::Selection::Codebreaking { second: true }),
        ] {
            g.pending = Some(pending);
            assert!(g.resolution_world(&mut rng).is_none());
        }
    }
}
