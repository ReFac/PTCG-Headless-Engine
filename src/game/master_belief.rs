//! Open-list inference for search. All soft evidence comes from public choices.
//! A missed opportunity is suggestive, never a rule excluding a card.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default)]
pub(super) struct LastPlay {
    turn: u32,
    draws: u32,
    hand: usize,
    prizes: usize,
    bench_open: bool,
    attachment_open: bool,
    supporter_open: bool,
    can_evolve: bool,
}

/// Per printing, from the perspective of the acting seat.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HandEstimate {
    pub card: usize,
    /// Guaranteed lower bound from public reveals.
    pub confirmed: usize,
    /// Estimated probability of holding at least one copy.
    pub probability: f32,
    /// Estimated total copies, including confirmed copies.
    pub expected: f32,
}

impl Game<'_> {
    /// Registered cards in seat order, for open-list bots only. The registration
    /// comes from ordered deck IDs before any deal, shuffle or in-game search.
    pub(crate) fn public_decklists(&self) -> [&[usize]; 2] {
        self.decklists.each_ref().map(Vec::as_slice)
    }

    /// Capture the last voluntary decision before an attack or pass. In
    /// particular, cards drawn or taken as prizes afterwards were not playable.
    pub(super) fn remember_last_play(&mut self, action: &Action) {
        if self.phase != Phase::Main
            || !matches!(
                action,
                Action::Attack { .. }
                    | Action::Copy { .. }
                    | Action::End
                    | Action::Borrow { .. }
                    | Action::Machine
            )
        {
            return;
        }
        let a = self.actor;
        let p = &self.seats[a];
        self.seats[a].last_play = LastPlay {
            turn: self.turn,
            draws: p.draw_count,
            hand: p.hand.len(),
            prizes: p.prizes.len(),
            bench_open: p.field.len() < self.capacity(a),
            attachment_open: !self.attached
                && p.field
                    .iter()
                    .any(|u| u.status.no_attach_until != self.turn),
            // First-turn exceptions are optional and too weak as evidence.
            supporter_open: self.turn > 1 && !self.supported && p.locks.supporter != self.turn,
            can_evolve: self.turn > 2 && p.locks.evolve != self.turn,
        };
    }

    /// Unknown and freshly acquired opponent hand slots. A public hand
    /// reset removes all evidence from passing with unused opportunities.
    pub(crate) fn retention_slots(&self) -> Option<(usize, usize)> {
        let p = &self.seats[1 - self.actor];
        let last = p.last_play;
        let slots = p.hand.len() - p.known_hand.len();
        if slots == 0 || last.turn == 0 || self.turn.saturating_sub(last.turn) > 1 {
            return None;
        }
        // Draw counts detect even same-size shuffle-and-redraws. Count prizes
        // separately so a simultaneous discard can't mask a new card.
        let fresh = (p.draw_count.saturating_sub(last.draws) as usize)
            .saturating_add(last.prizes.saturating_sub(p.prizes.len()))
            .max(p.hand.len().saturating_sub(last.hand));
        if fresh >= slots {
            return None;
        }
        Some((slots, fresh))
    }

    pub(crate) fn retention_weight(&self, id: Id) -> f32 {
        let p = &self.seats[1 - self.actor];
        p.last_play.retention(&self.catalog.cards, &p.field, id)
    }

    /// Privileged teacher label. Used only by offline training and scoring,
    /// never by the feature extractor, search, or the rollout policies.
    pub(crate) fn hand_label(&self) -> &[Id] {
        &self.seats[1 - self.actor].hand
    }

    pub(crate) fn revealed_hand(&self) -> &[Id] {
        &self.seats[1 - self.actor].known_hand
    }

    /// Learnable sampling hook. The callback operates on a newly sampled
    /// world. It may reassign unknown slots but not change confirmed ones.
    pub(crate) fn sample_hand_with<R: Rng>(
        &self,
        rng: &mut R,
        sample: impl FnOnce(&mut Vec<Id>, &mut Vec<Id>, &mut R) -> Option<()>,
    ) -> Option<Self> {
        let mut world = self.sample_world(rng)?;
        let p = &mut world.seats[1 - self.actor];
        let mut pool = std::mem::take(&mut p.deck);
        for &id in &p.known_hand {
            let index = p.hand.iter().position(|&x| x == id)?;
            p.hand.swap_remove(index);
        }
        pool.append(&mut p.hand);
        p.hand.extend_from_slice(&p.known_hand);
        for (i, &id) in p.prizes.iter().enumerate() {
            if p.face_up & (1 << i) == 0 {
                pool.push(id);
            }
        }

        sample(&mut pool, &mut p.hand, rng)?;
        p.hand.shuffle(rng);
        for (i, id) in p.prizes.iter_mut().enumerate() {
            if p.face_up & (1 << i) == 0 {
                *id = pool.pop()?;
            }
        }
        p.deck = pool;
        Some(world)
    }

    /// Like sample_world, only for open lists. Reweight the *synthetic* enemy
    /// zones by public plays. A fresh or fully replaced hand uses the uniform
    /// prior. All real hidden identities have already been removed by sample_world.
    pub fn sample_inferred(&self, rng: &mut impl Rng) -> Option<Self> {
        let Some((slots, fresh)) = self.retention_slots() else {
            return self.sample_world(rng);
        };
        self.sample_hand_with(rng, |pool, hand, rng| {
            // Sequential weighted draws without replacement. Weights are
            // heuristic retention odds, applied to physical copies, not names.
            let mut weights = [0.0; 60];
            let mut total = 0.0;
            for (weight, &id) in weights.iter_mut().zip(pool.iter()) {
                *weight = self.retention_weight(id);
                total += *weight;
            }
            for _ in fresh..slots {
                let mut target = rng.gen::<f32>() * total;
                let index = weights[..pool.len()]
                    .iter()
                    .position(|&weight| {
                        target -= weight;
                        target <= 0.0
                    })
                    .unwrap_or(pool.len() - 1);
                total -= weights[index];
                hand.push(pool.swap_remove(index));
                weights[index] = weights[pool.len()];
            }
            pool.shuffle(rng);
            for _ in 0..fresh {
                hand.push(pool.pop()?);
            }
            Some(())
        })
    }

    /// Monte Carlo estimates by registration ID for open-list diagnostics.
    /// Use an independent RNG so reporting never changes gameplay or search.
    pub fn estimate_hand(&self, rng: &mut impl Rng, samples: usize) -> Option<Vec<HandEstimate>> {
        if samples == 0 {
            return None;
        }
        let other = 1 - self.actor;
        let mut counts = BTreeMap::new();
        for &id in self.public_decklists()[other] {
            counts.insert(id, (0usize, 0usize, 0usize, 0usize));
        }
        for id in &self.seats[other].known_hand {
            counts.get_mut(id)?.0 += 1;
        }
        for sample in 1..=samples {
            let world = self.sample_inferred(rng)?;
            for id in &world.seats[other].hand {
                let (_, hits, copies, seen) = counts.get_mut(id)?;
                *copies += 1;
                if *seen != sample {
                    *hits += 1;
                    *seen = sample;
                }
            }
        }
        Some(
            counts
                .into_iter()
                .map(|(card, (confirmed, hits, copies, _))| HandEstimate {
                    card,
                    confirmed,
                    probability: hits as f32 / samples as f32,
                    expected: copies as f32 / samples as f32,
                })
                .collect(),
        )
    }
}

impl LastPlay {
    fn retention(self, cards: &[Card], field: &[Unit], id: Id) -> f32 {
        match &cards[id].kind {
            Kind::Energy(_) if self.attachment_open => 0.18,
            Kind::Special(_) if self.attachment_open => 0.55,
            Kind::Trainer(t) if t.supporter() && self.supporter_open => 0.45,
            Kind::Pokemon(s) if s.printed_basic && self.bench_open => 0.6,
            Kind::Pokemon(s) if s.evolves_from.is_some() => {
                // A newly benched pre-evolution points to a possible held
                // follow-up. Passing on an older eligible one suggests absence.
                let mut held = 1.0;
                for unit in field {
                    if s.evolves_from.as_ref() == Some(&cards[unit.top()].name) {
                        if self.can_evolve
                            && unit.entered < self.turn
                            && unit.status.no_evolve_until != self.turn
                        {
                            return 0.55;
                        }
                        held = 1.6;
                    }
                }
                held
            }
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opening() -> Game<'static> {
        let fire = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let water = serde_json::from_str(include_str!("../../decks/en-water.json")).unwrap();
        let mut game =
            Game::new(super::super::tests::catalog(), [&fire, &water], 39, 1024).unwrap();
        while game.turn == 0 {
            let actions = game.legal();
            let i = actions
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            game.apply(actions[i].clone());
        }
        game
    }

    #[test]
    fn public_history_only_and_preserves_pins_and_inventory() {
        let mut g = opening();
        let a = g.actor;
        g.apply(Action::End);
        let p = &mut g.seats[a];
        let pinned = p.hand[0];
        p.known_hand = vec![pinned];
        p.face_up = 2;
        let mut alt = g.clone();
        let q = &mut alt.seats[a];
        q.deck.reverse();
        std::mem::swap(&mut q.hand[1], &mut q.deck[0]);
        std::mem::swap(&mut q.prizes[0], &mut q.deck[1]);
        q.drawn = q.hand.clone();
        alt.rng = ChaCha8Rng::seed_from_u64(5555);
        let mut rng = ChaCha8Rng::seed_from_u64(66);
        let mut rng_alt = rng.clone();
        for _ in 0..32 {
            let w = g.sample_inferred(&mut rng).unwrap();
            let v = alt.sample_inferred(&mut rng_alt).unwrap();
            let x = &w.seats[a];
            let y = &v.seats[a];
            assert_eq!(x.hand, y.hand);
            assert_eq!(x.deck, y.deck);
            assert_eq!(x.prizes, y.prizes);
            assert_eq!(x.prizes[1], g.seats[a].prizes[1]);
            assert!(x.hand.contains(&pinned));
            assert_eq!(w.inventory(), g.inventory());
        }
        let estimates = g.estimate_hand(&mut rng, 128).unwrap();
        let shown = estimates.iter().find(|e| e.card == pinned).unwrap();
        assert_eq!(shown.confirmed, 1);
        assert_eq!(shown.probability, 1.0);
        assert!(shown.expected >= 1.0);
        assert_eq!(
            estimates.iter().map(|e| e.expected).sum::<f32>(),
            g.seats[a].hand.len() as f32
        );
    }

    #[test]
    fn learned_sampling_keeps_visible_cards_and_cannot_see_real_hidden_faces() {
        use crate::neural::hand::HandNet;
        let net = HandNet::uniform_for_test("en");
        net.validate().unwrap();
        let mut g = opening();
        let rival = g.actor;
        g.apply(Action::End);
        let pinned = g.seats[rival].hand[0];
        g.seats[rival].known_hand = vec![pinned];
        g.seats[rival].face_up = 1;
        let mut alternate = g.clone();
        let other = &mut alternate.seats[rival];
        std::mem::swap(&mut other.hand[1], &mut other.deck[0]);
        std::mem::swap(&mut other.prizes[2], &mut other.deck[1]);
        other.deck.reverse();
        other.drawn = other.hand.clone();
        let mut rng = ChaCha8Rng::seed_from_u64(34);
        let mut second = rng.clone();
        let estimates = net.estimate_hand(&g).unwrap();
        let held = estimates.iter().find(|e| e.card == pinned).unwrap();
        assert_eq!(held.confirmed, 1);
        assert_eq!(held.probability, 1.);
        assert_eq!(net.estimate_hand(&alternate).unwrap(), estimates);
        assert!(
            (estimates.iter().map(|x| x.expected).sum::<f32>() - g.seats[rival].hand.len() as f32)
                .abs()
                < 1e-5
        );
        let prior = net.prepare(&g);
        for _ in 0..32 {
            let world = prior.sample(&g, &mut rng).unwrap();
            let alt = net.sample(&alternate, &mut second).unwrap();
            let p = &world.seats[rival];
            let q = &alt.seats[rival];
            assert_eq!(p.hand, q.hand);
            assert_eq!(p.prizes, q.prizes);
            assert_eq!(p.deck, q.deck);
            assert!(p.hand.contains(&pinned));
            assert_eq!(p.prizes[0], g.seats[rival].prizes[0]);
            assert_eq!(g.inventory(), world.inventory());
            assert_eq!(g.legal(), world.legal());
        }
        // Reset all playable evidence. Use the exact uniform sample and
        // random stream afterwards, not a stale learned distribution.
        g.seats[rival].draw_count += g.seats[rival].hand.len() as u32;
        let prior = g.sample_world(&mut rng.clone()).unwrap();
        let learned = net.sample(&g, &mut rng).unwrap();
        assert_eq!(prior.seats[rival].hand, learned.seats[rival].hand);
        let estimates = net.estimate_hand(&g).unwrap();
        assert!(
            (estimates.iter().map(|x| x.expected).sum::<f32>() - g.seats[rival].hand.len() as f32)
                .abs()
                < 1e-5
        );
    }

    #[test]
    fn skipped_attachment_is_evidence_until_hand_replacement() {
        let mut g = opening();
        let a = g.actor;
        g.apply(Action::End);
        assert!(g.seats[a].last_play.attachment_open);
        assert!(!g.seats[a].last_play.supporter_open);
        let expected_energy = |g: &Game<'_>| {
            g.estimate_hand(&mut ChaCha8Rng::seed_from_u64(91), 512)
                .unwrap()
                .iter()
                .filter(|e| matches!(g.catalog.cards[e.card].kind, Kind::Energy(_)))
                .map(|e| e.expected)
                .sum::<f32>()
        };
        let skipped = expected_energy(&g);
        g.seats[a].last_play.attachment_open = false;
        assert!(skipped < 0.7 * expected_energy(&g));
        g.seats[a].last_play.attachment_open = true;
        g.seats[a].draw_count += g.seats[a].hand.len() as u32;
        let mut rng = ChaCha8Rng::seed_from_u64(400);
        let prior = g.sample_world(&mut rng.clone()).unwrap();
        let inferred = g.sample_inferred(&mut rng).unwrap();
        assert_eq!(prior.seats[a].hand, inferred.seats[a].hand);
        assert_eq!(prior.seats[a].deck, inferred.seats[a].deck);
    }

    #[test]
    fn duplicate_public_picks_remain_certain_after_a_pass() {
        let mut g = opening();
        let a = g.actor;
        let energy = *g.seats[a]
            .deck
            .iter()
            .find(|&&id| matches!(g.catalog.cards[id].kind, Kind::Energy(_)))
            .unwrap();
        g.search_for(Trainer::EnergySearch, 2);
        for _ in 0..2 {
            g.apply(Action::Pick { card: energy });
        }
        g.apply(Action::End);
        let mut rng = ChaCha8Rng::seed_from_u64(144);
        let stats = g.estimate_hand(&mut rng, 64).unwrap();
        let pinned = stats.iter().find(|e| e.card == energy).unwrap();
        assert_eq!(pinned.confirmed, 2);
        assert_eq!(pinned.probability, 1.0);
        assert!(pinned.expected >= 2.0);
        assert!(g.estimate_hand(&mut rng, 0).is_none());
    }

    #[test]
    fn evolution_signal_depends_on_public_timing_and_locks() {
        let cards = &super::super::tests::catalog().cards;
        let (id, base) = cards
            .iter()
            .enumerate()
            .find_map(|(id, card)| {
                let Kind::Pokemon(stats) = &card.kind else {
                    return None;
                };
                let name = stats.evolves_from.as_ref()?;
                let base = cards.iter().position(|c| c.basic() && &c.name == name)?;
                Some((id, base))
            })
            .unwrap();
        let play = LastPlay {
            turn: 3,
            can_evolve: true,
            ..LastPlay::default()
        };
        let mut field = [Unit::new(base, 3)];
        assert!(play.retention(cards, &field, id) > 1.0);
        field[0].entered = 1;
        assert!(play.retention(cards, &field, id) < 1.0);
        field[0].status.no_evolve_until = 3;
        assert!(play.retention(cards, &field, id) >= 1.0);
    }
}
