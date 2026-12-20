//! Sampling for bot matches where both original decklists are public.
use super::*;

// Lower bounds on what the other seat knows. An ID is recorded only when
// revealed, never inferred by comparing a concealed hand before and after.
pub(super) struct HandStep {
    held: usize,
    draws: u32,
    shown: usize,
    discard: usize,
    deck: usize,
    reveal_only: bool,
    trainer: Option<Id>,
}

// Remove one physical copy. Printed variants and repeated IDs are distinct.
fn subtract(pool: &mut Vec<Id>, id: Id) -> Option<()> {
    let index = pool.iter().position(|&x| x == id)?;
    pool.swap_remove(index);
    Some(())
}

impl Seat {
    // Called only for prizes taken by this seat or exchanged face up.
    pub(super) fn revise_prize(&mut self, id: Id, replacement: Option<Id>) {
        if let Ok(index) = self.known_prizes.binary_search(&id) {
            if let Some(new) = replacement {
                self.known_prizes[index] = new;
                self.known_prizes.sort_unstable();
            } else {
                self.known_prizes.remove(index);
            }
        } else {
            self.known_prizes.clear();
        }
    }

    fn forget_one(&mut self, id: Id) {
        if let Some(i) = self.known_hand.iter().position(|&x| x == id) {
            self.known_hand.swap_remove(i);
        }
    }

    fn update_known(&mut self, before: HandStep) {
        let revealed = self.public_picks.len() - before.shown;
        if !self.known_hand.is_empty() {
            // Count draws without using any of their identities. A shuffle
            // and redraw can leave the hand at exactly its previous size.
            let drawn = (self.draw_count - before.draws) as usize;
            let gains = if before.reveal_only { 0 } else { revealed };
            let lost = (before.held + drawn + gains).saturating_sub(self.hand.len());
            if lost != 0 {
                if self.deck.len() + drawn <= before.deck
                    && self.discard.len() == before.discard + lost
                {
                    for i in before.discard..self.discard.len() {
                        self.forget_one(self.discard[i]);
                    }
                } else {
                    // Includes concealed payments, shuffles and mixed moves
                    // where a discard cannot be attributed to this hand.
                    self.known_hand.clear();
                }
            } else if let Some(id) = before.trainer {
                // A public play can coincide with another source of cards.
                self.forget_one(id);
            }
        }
        for &id in &self.public_picks[before.shown..] {
            // A reveal for damage calculation is not a new copy.
            if !before.reveal_only || !self.known_hand.contains(&id) {
                self.known_hand.push(id)
            }
        }
        if self.known_hand.len() > self.hand.len() {
            self.known_hand.clear();
        }
    }
}

impl Game<'_> {
    pub(super) fn watch_hands(&mut self, action: &Action) -> [HandStep; 2] {
        use Action::*;
        self.remember_prizes();
        let a = self.actor;
        if self.phase == Phase::Resolve {
            let shown = self.inspected_hand();
            if !shown.is_empty() {
                self.seats[1 - a].known_hand = shown;
            }
        }
        let mut before = self.seats.each_ref().map(|p| HandStep {
            held: p.hand.len(),
            draws: p.draw_count,
            shown: p.public_picks.len(),
            discard: p.discard.len(),
            deck: p.deck.len(),
            reveal_only: matches!(self.pending, Some(Pending::Calculate(_))),
            trainer: None,
        });
        if self.turn == 0 || self.seats[a].known_hand.is_empty() {
            return before;
        }
        if let Power { slot, .. } = *action {
            if self.link(a, slot) == Some(Link::SwapTop) {
                // Swapping a hidden card with the deck changes no zone size.
                self.seats[a].known_hand.clear();
            }
        }
        // Only face-up declarations. Never read a private payment index.
        let p = &mut self.seats[a];
        let mut play = |i: usize| {
            p.forget_one(p.hand[i]);
            before[a].held -= 1;
        };
        match *action {
            Place { hand }
            | Equip { hand, .. }
            | Attach { hand, .. }
            | Evolve { hand, .. }
            | Stadium { hand } => play(hand),
            PairStadium { left, right } => {
                play(left);
                play(right);
            }
            Play { hand, .. } | Ultra { hand, .. } => before[a].trainer = Some(p.hand[hand]),
            _ => {}
        }
        before
    }
    pub(super) fn update_hands(&mut self, before: [HandStep; 2]) {
        for (seat, mark) in self.seats.iter_mut().zip(before) {
            seat.update_known(mark);
        }
        self.remember_prizes();
    }
}

impl Game<'_> {
    /// Cards not accounted for by public zones, public reveals and the
    /// acting seat's own hand. Never subtract another seat's private memory.
    pub(crate) fn unknown_pool(&self, i: usize) -> Option<Vec<Id>> {
        let seat = &self.seats[i];
        if seat.tyme.is_some() || self.unclaimed_prizes(i).next().is_some() {
            return None;
        }
        // Start with the registered multiset, never with the live order
        // of cards in any hidden zone, even before shuffling.
        let mut pool = self.decklists[i].clone();
        let mut known = |id: Id| subtract(&mut pool, id);
        for &id in &seat.discard {
            known(id)?;
        }
        for u in &seat.field {
            for id in u.stack.iter().chain(&u.energy).copied().chain(u.tools()) {
                known(id)?;
            }
        }
        if let Some((owner, id)) = self.stadium {
            if owner == i {
                known(id)?;
                if let Some(right) = self.stadium_partner {
                    known(right)?;
                }
            }
        }
        for (j, id) in seat.prizes.iter().enumerate() {
            if seat.face_up & (1 << j) != 0 {
                known(*id)?;
            }
        }
        let held = if i == self.actor {
            &seat.hand
        } else {
            &seat.known_hand
        };
        for &id in held {
            known(id)?;
        }
        Some(pool)
    }

    /// Unordered identities of the actor's remaining prizes, including
    /// face-up ones. Empty if the complete multiset is still unknown.
    pub fn remembered_prizes(&self) -> &[Id] {
        &self.seats[self.actor].known_prizes
    }

    fn remember_prizes(&mut self) {
        let a = self.actor;
        let seat = &self.seats[a];
        if self.turn == 0 || !seat.known_prizes.is_empty() || seat.prizes.is_empty() {
            return;
        }
        let mut ids = if self.pending
            == Some(Pending::Item(items::Selection::Program(
                items::program::Stage::AcknowledgePrizes,
            ))) {
            // Daisy explicitly shows all prizes. Do not retain positions.
            self.visible_top()
        } else if self.phase == Phase::Search
            || self.deck_choice()
            || matches!(self.pending, Some(Pending::Item(s)) if s.full_search()
                && s != (items::Selection::Codebreaking { second: true }))
        {
            // The actor sees the complete deck at this choice. Infer prizes
            // from its complement; do not inspect a single concealed slot.
            let Some(mut known) = self.unknown_pool(a) else {
                return;
            };
            for &id in &seat.deck {
                if subtract(&mut known, id).is_none() {
                    return;
                }
            }
            for (j, &id) in seat.prizes.iter().enumerate() {
                if seat.face_up & (1 << j) != 0 {
                    known.push(id);
                }
            }
            known
        } else {
            return;
        };
        if ids.len() == seat.prizes.len() {
            ids.sort_unstable();
            self.seats[a].known_prizes = ids;
        }
    }

    /// A possible world for the current actor, using only public decklists,
    /// the current view and remembered hands and prizes. Deck order isn't tracked.
    /// Never use this for closed lists. During setup, scripted continuations
    /// and player games, use the observation policy without a rollout.
    /// Seed the search RNG independently of the deal.
    pub fn sample_world(&self, rng: &mut impl Rng) -> Option<Self> {
        // Pending effects can pin known top cards, inspect hands/prizes or
        // retain positional references into the hidden zones. Retry also
        // requires reproducing a prefix of the real coin stream.
        if self.player.is_some()
            || self.turn == 0
            || !matches!(self.phase, Phase::Main | Phase::Promote | Phase::Search)
            || self.pending.is_some()
            || self.retry.is_some()
        {
            return None;
        }
        let mut world = self.clone();
        world.rng = ChaCha8Rng::seed_from_u64(rng.gen());
        for (i, seat) in world.seats.iter_mut().enumerate() {
            let mut pool = self.unknown_pool(i)?;
            // During an ordinary search the actor knows the deck multiset,
            // hence also which cards are prized, but neither zone's order.
            let searching = i == self.actor && self.phase == Phase::Search;
            if searching {
                seat.deck.sort_unstable();
                for &id in &seat.deck {
                    subtract(&mut pool, id)?;
                }
                seat.deck.shuffle(rng);
            }
            if i == self.actor && !searching && !seat.known_prizes.is_empty() {
                // Shuffle only inside each zone. Reconstruct the draw pile
                // without reading the true order or current hidden identities.
                let mut hidden = seat.known_prizes.clone();
                for (j, &id) in seat.prizes.iter().enumerate() {
                    if seat.face_up & (1 << j) != 0 {
                        subtract(&mut hidden, id)?;
                    }
                }
                for &id in &hidden {
                    subtract(&mut pool, id)?;
                }
                if pool.len() != seat.deck.len() {
                    return None;
                }
                pool.shuffle(rng);
                seat.deck = pool;
                pool = hidden;
            }
            pool.shuffle(rng);
            if i != self.actor {
                seat.known_prizes.clear();
                seat.drawn.clear();
                seat.played.clear();
                let (pinned, unknown) = seat.hand.split_at_mut_checked(seat.known_hand.len())?;
                pinned.copy_from_slice(&seat.known_hand);
                for id in unknown {
                    *id = pool.pop()?;
                }
                if !seat.known_hand.is_empty() {
                    seat.hand.shuffle(rng);
                }
            }
            for (j, id) in seat.prizes.iter_mut().enumerate() {
                if seat.face_up & (1 << j) == 0 {
                    *id = pool.pop()?;
                }
            }
            if searching || !seat.known_prizes.is_empty() {
                if !pool.is_empty() {
                    return None;
                }
            } else if pool.len() == seat.deck.len() {
                seat.deck = pool;
            } else {
                return None;
            }
        }
        Some(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game<'static> {
        let fire = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let water = serde_json::from_str(include_str!("../../decks/en-water.json")).unwrap();
        Game::new(super::super::tests::catalog(), [&fire, &water], 39, 1024).unwrap()
    }

    fn start(g: &mut Game<'_>) {
        while g.turn == 0 {
            let actions = g.legal();
            let i = actions
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.apply(actions[i].clone());
        }
        assert_eq!(g.phase, Phase::Main);
    }

    fn view(g: &Game<'_>) -> serde_json::Value {
        serde_json::to_value(g.observe()).unwrap()
    }

    #[test]
    fn samples_ignore_true_hands_prizes_deck_order_and_game_rng() {
        let mut g = game();
        start(&mut g);
        for p in &mut g.seats {
            p.face_up = 0b10;
        }
        let inventory = g.inventory();
        let observed = view(&g);
        let mut other = g.clone();
        other.rng = ChaCha8Rng::seed_from_u64(0x4567);
        for (i, p) in other.seats.iter_mut().enumerate() {
            p.deck.reverse();
            std::mem::swap(&mut p.deck[0], &mut p.prizes[0]);
            if i != g.actor {
                std::mem::swap(&mut p.deck[1], &mut p.hand[0]);
                p.drawn = p.hand.clone();
            }
        }
        assert_eq!(observed, view(&other));
        for seed in 0..8 {
            let a = g
                .sample_world(&mut ChaCha8Rng::seed_from_u64(seed))
                .unwrap();
            let b = other
                .sample_world(&mut ChaCha8Rng::seed_from_u64(seed))
                .unwrap();
            assert_eq!(inventory, a.inventory());
            assert_eq!(observed, view(&a));
            assert_eq!(a.rng, b.rng);
            assert_ne!(a.rng, g.rng);
            for (x, y) in a.seats.iter().zip(&b.seats) {
                assert_eq!(x.deck, y.deck);
                assert_eq!(x.prizes, y.prizes);
                assert_eq!(x.hand, y.hand);
                assert_eq!(x.drawn, y.drawn);
            }
        }
    }

    #[test]
    fn committed_search_preserves_candidates_not_order() {
        let mut g = game();
        start(&mut g);
        g.search_for(Trainer::FindAny, 1);
        let actor = g.actor;
        g.seats[actor].face_up = 0b01;
        let mut other = g.clone();
        other.seats[actor].deck.reverse();
        other.seats[actor].prizes[1..].reverse();
        let a = g.sample_world(&mut ChaCha8Rng::seed_from_u64(43)).unwrap();
        let b = other
            .sample_world(&mut ChaCha8Rng::seed_from_u64(43))
            .unwrap();
        assert_eq!(a.seats[actor].deck, b.seats[actor].deck);
        assert_eq!(a.seats[actor].prizes, b.seats[actor].prizes);
        assert_ne!(a.seats[actor].deck, g.seats[actor].deck);
        assert_eq!(view(&g), view(&a));
        assert_eq!(g.inventory(), a.inventory());
    }

    #[test]
    fn full_search_remembers_prizes_across_turns_but_not_their_order() {
        let catalog = super::super::tests::catalog();
        let mut list: Deck =
            serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        *list.get_mut("me3-71").unwrap() -= 1;
        *list.get_mut("sve-2").unwrap() += 1;
        let key = catalog.cards.iter().position(|x| x.id == "me3-71").unwrap();
        let deal = Game::prepare(catalog, [&list; 2], 1024).unwrap();
        let mut g = (0..128)
            .find_map(|seed| {
                let mut g = deal(seed);
                start(&mut g);
                g.seats[g.actor].prizes.contains(&key).then_some(g)
            })
            .unwrap();
        let a = g.actor;
        let prizes = &g.seats[a].prizes;
        let pos = prizes.iter().position(|&x| x == key).unwrap();
        let mut expected = prizes.clone();
        expected.sort_unstable();
        g.seats[a].face_up = 1 << ((pos + 1) % 6);
        let mut rng = ChaCha8Rng::seed_from_u64(0x8167);
        assert!(g.remembered_prizes().is_empty());
        assert!((0..24).any(|_| g.sample_world(&mut rng).unwrap().seats[a]
            .deck
            .contains(&key)));

        // The same information is available after looking and taking nothing.
        g.search_for(Trainer::EnergySearch, 1);
        g.apply(Action::StopSearch);
        assert_eq!(g.remembered_prizes(), expected);
        g.apply(Action::End);
        assert!(g.remembered_prizes().is_empty());
        assert!((0..24).any(|_| {
            let world = g.sample_inferred(&mut rng).unwrap();
            assert!(world.seats[a].known_prizes.is_empty());
            world.seats[a].deck.contains(&key)
        }));
        g.apply(Action::End);
        assert_eq!(g.remembered_prizes(), expected);
        let mut alternate = g.clone();
        let p = &mut alternate.seats[a];
        // Deliberately corrupt hidden assignments while preserving the
        // remembered multiset. The sampler must not consult the live zones.
        std::mem::swap(&mut p.deck[0], &mut p.prizes[pos]);
        let mut positions = std::collections::BTreeSet::new();
        for seed in 0..32 {
            let sample = |game: &Game<'static>| {
                game.sample_inferred(&mut ChaCha8Rng::seed_from_u64(seed))
                    .unwrap()
            };
            let w = sample(&g);
            let other = sample(&alternate);
            assert_eq!(w.inventory(), g.inventory());
            assert_eq!(view(&g), view(&w));
            assert_eq!(w.seats[a].deck, other.seats[a].deck);
            assert_eq!(w.seats[a].prizes, other.seats[a].prizes);
            assert!(!w.seats[a].deck.contains(&key));
            positions.insert(w.seats[a].prizes.iter().position(|&x| x == key).unwrap());
        }
        assert!(positions.len() > 1);
        let mut taken = [0; 2];
        taken[a] = 2;
        g.offer_lucky(taken);
        let mut left = g.seats[a].prizes.clone();
        left.sort_unstable();
        assert_eq!(left.len(), 4);
        assert_eq!(g.remembered_prizes(), left);
        assert_eq!(
            g.sample_inferred(&mut rng).unwrap().inventory(),
            g.inventory()
        );
    }

    #[test]
    fn partial_deck_peek_does_not_infer_prizes_but_item_search_does() {
        let mut g = game();
        start(&mut g);
        g.defer(Pending::Item(items::Selection::Pokegear));
        g.apply(Action::Skip);
        assert!(g.remembered_prizes().is_empty());
        let mut daisy = g.clone();
        daisy.defer(Pending::Item(items::Selection::Program(
            items::program::Stage::AcknowledgePrizes,
        )));
        let shown = daisy.observe().visible_top;
        daisy.apply(Action::Skip);
        assert!(!shown.is_empty());
        assert_eq!(daisy.remembered_prizes(), shown);
        assert!(daisy.observe().visible_top.is_empty());

        g.defer(Pending::Item(items::Selection::Orb));
        g.apply(Action::Skip);
        let mut prizes = g.seats[g.actor].prizes.clone();
        prizes.sort_unstable();
        assert_eq!(g.remembered_prizes(), prizes);
    }

    #[test]
    fn public_search_pins_duplicates_and_attachment_consumes_one() {
        let mut g = game();
        start(&mut g);
        let a = g.actor;
        let energy = *g.seats[a]
            .deck
            .iter()
            .find(|&&id| matches!(g.catalog.cards[id].kind, Kind::Energy(_)))
            .unwrap();
        g.search_for(Trainer::EnergySearch, 2);
        for _ in 0..2 {
            let pick = Action::Pick { card: energy };
            assert!(g.legal().contains(&pick));
            g.apply(pick);
        }
        assert_eq!(g.seats[a].known_hand, [energy, energy]);
        let hand = g.seats[a].hand.iter().position(|&id| id == energy).unwrap();
        g.apply(Action::Attach { hand, slot: 0 });
        assert_eq!(g.seats[a].known_hand, [energy]);
        g.apply(Action::End);
        assert_ne!(g.actor, a);
        for seed in 0..12 {
            let world = g
                .sample_world(&mut ChaCha8Rng::seed_from_u64(seed))
                .unwrap();
            assert!(world.seats[a].hand.contains(&energy));
            assert_eq!(world.inventory(), g.inventory());
        }
    }

    #[test]
    fn private_search_reveals_nothing_but_permitted_inspection_does() {
        let mut g = game();
        start(&mut g);
        let a = g.actor;
        g.search_for(Trainer::FindAny, 1);
        g.apply(Action::Pick {
            card: g.seats[a].deck[0],
        });
        assert!(g.seats[a].known_hand.is_empty());
        g.defer(Pending::Process(Technique::Inspect(0)));
        let shown = g.observe().inspected_hand;
        assert!(!shown.is_empty());
        g.apply(Action::Resolve { slot: 0, index: 0 });
        assert_eq!(g.seats[1 - a].known_hand, shown);
    }

    #[test]
    fn visible_discards_reduce_memory_and_same_size_redraw_clears_it() {
        let mut g = game();
        start(&mut g);
        let b = 1 - g.actor;
        g.seats[b].known_hand = g.seats[b].hand.clone();
        let before = g.watch_hands(&Action::End);
        let p = &mut g.seats[b];
        p.discard.push(p.hand.remove(0));
        g.update_hands(before);
        let p = &mut g.seats[b];
        let mut actual = p.hand.clone();
        actual.sort_unstable();
        p.known_hand.sort_unstable();
        assert_eq!(p.known_hand, actual);
        let before = g.watch_hands(&Action::End);
        let p = &mut g.seats[b];
        p.deck.append(&mut p.hand);
        p.draw(actual.len());
        g.update_hands(before);
        assert_eq!(g.seats[b].hand.len(), actual.len());
        assert!(g.seats[b].known_hand.is_empty());
    }

    #[test]
    fn sampled_fuzhou_games_keep_legal_indices_and_physical_cards() {
        let c = super::super::tests::zh_catalog();
        let decks: Vec<Deck> = (1..=32)
            .map(|i| {
                let bytes = std::fs::read(format!("decks/fuzhou/{i:02}.json")).unwrap();
                serde_json::from_slice(&bytes).unwrap()
            })
            .collect();
        let mut rng = ChaCha8Rng::seed_from_u64(675);
        for i in 0..256 {
            let mut g = Game::new(
                c,
                [&decks[i % 32], &decks[(i * 23 + i / 32 + 5) % 32]],
                i as u64,
                1024,
            )
            .unwrap();
            let inventory = g.inventory();
            while g.outcome.is_none() {
                for seat in &g.seats {
                    if !seat.known_prizes.is_empty() {
                        let mut expected = seat.prizes.clone();
                        expected.sort_unstable();
                        assert_eq!(expected, seat.known_prizes);
                    }
                    let mut hand = seat.hand.clone();
                    for id in &seat.known_hand {
                        let i = hand
                            .iter()
                            .position(|card| card == id)
                            .expect("remembered card not in hand");
                        hand.swap_remove(i);
                    }
                }
                let actions = g.legal();
                let action = if i / 32 % 2 == 0 {
                    actions.choose(&mut rng).unwrap().clone()
                } else {
                    let j = crate::policy::Policy::Greedy.choose(c, &g.observe(), &mut rng);
                    actions[j].clone()
                };
                if matches!(g.phase, Phase::Main | Phase::Search | Phase::Promote) {
                    let mut sample = g.sample_world(&mut rng).unwrap();
                    assert_eq!(actions, sample.legal());
                    sample.apply(action.clone());
                    assert_eq!(inventory, sample.inventory());
                }
                g.apply(action);
            }
        }
    }

    #[test]
    fn abstains_on_setup_player_and_pending_effects() {
        let mut g = game();
        let mut rng = ChaCha8Rng::seed_from_u64(0);
        assert!(g.sample_world(&mut rng).is_none());
        g.enable_player(0, None).unwrap();
        start(&mut g);
        assert!(g.sample_world(&mut rng).is_none());
        g.player = None;
        g.defer(Pending::Generator(1));
        assert!(g.sample_world(&mut rng).is_none());
    }
}
