//! Keep the visible table and its physical copies intact. A built-in policy
//! should see the same decision as the training engine for a given rules deck.
use super::*;
use crate::policy::{Policy, Watchdog};

impl Game<'_> {
    pub(crate) fn bot_choice(
        &self,
        watchdog: &mut Watchdog,
        policy: Policy,
        physical: &Observation<'_>,
        rng: &mut ChaCha8Rng,
    ) -> Option<usize> {
        // Training catalogs are already folded. In particular, do not clone
        // the game on the hot path used by batch, learn and search.
        if self.catalog.printing(0).is_none() {
            return watchdog.choose(policy, physical, rng);
        }

        let logical = self.rules_copy();
        let view = logical.observe();
        let initial_rng = rng.clone();
        let i = watchdog.choose(policy, &view, rng)?;
        if let Some(index) = self.physical_action(&view.actions[i], &physical.actions) {
            return Some(index);
        }
        // A grouped effect can offer “take two” on a rules deck while a
        // printed deck must take the two versions in separate decisions.
        // Ask the policy about the actual legal options in that case. Use
        // only the remaining budget and never report a mapping as a timeout.
        *rng = initial_rng;
        watchdog.choose(policy, physical, rng)
    }

    pub(crate) fn search_choice(
        &self,
        model: &crate::neural::Master,
        physical: &Observation<'_>,
        rng: &mut ChaCha8Rng,
    ) -> usize {
        if self.catalog.printing(0).is_none() {
            return model.choose(self, rng, 32);
        }
        let logical = self.rules_copy();
        let initial_rng = rng.clone();
        let i = model.choose(&logical, rng, 32);
        if let Some(index) = self.physical_action(&logical.observe().actions[i], &physical.actions)
        {
            return index;
        }
        *rng = initial_rng;
        model.choose(self, rng, 32)
    }

    pub(crate) fn frontier_choice(
        &self,
        network: &crate::neural::Frontier,
        rng: &mut ChaCha8Rng,
        budget: usize,
        left: std::time::Duration,
        limit: std::time::Duration,
    ) -> usize {
        // Search worlds must never inherit the interactive player's timers
        // or prize selection UI. The live game keeps every physical printing.
        let mut logical = self.rules_copy();
        logical.player = None;
        for list in Arc::make_mut(&mut logical.decklists) {
            for id in list.iter_mut() {
                *id = self.rules_id(*id);
            }
            list.sort_unstable();
        }
        let actions = self.legal();
        let initial = rng.clone();
        let i = network.choose_paced(&logical, rng, budget, left, limit);
        if let Some(index) = self.physical_action(&logical.legal()[i], &actions) {
            return index;
        }
        // A grouped choice may be unavailable on split printings.
        let mut physical = self.clone();
        physical.player = None;
        *rng = initial;
        network.choose_paced(&physical, rng, budget, left, limit)
    }

    fn rules_id(&self, id: Id) -> Id {
        self.catalog.printing(id).map_or(id, |p| p.rules_index)
    }

    // Generate legal actions using exactly the same code and ordering as the
    // training catalog. Only the regular redacted observation goes to the bot.
    fn rules_copy(&self) -> Self {
        let rule = |id| self.rules_id(id);
        let fold = |i: &mut Id| *i = rule(*i);
        let mut logical = self.clone();
        for seat in &mut logical.seats {
            for zone in [
                &mut seat.deck,
                &mut seat.hand,
                &mut seat.discard,
                &mut seat.prizes,
                &mut seat.known_prizes,
                &mut seat.drawn,
                &mut seat.played,
                &mut seat.public_picks,
                &mut seat.judge_reveal,
                &mut seat.revealed_returns,
            ] {
                zone.iter_mut().for_each(fold);
            }
            seat.known_prizes.sort_unstable();
            seat.tyme = seat.tyme.map(rule);
            seat.reveals.iter_mut().flatten().for_each(fold);
            for unit in &mut seat.field {
                unit.stack.iter_mut().for_each(fold);
                unit.energy.iter_mut().for_each(fold);
                unit.extra_tools.iter_mut().for_each(fold);
                unit.tool = unit.tool.map(rule);
                unit.lethal_hit = unit.lethal_hit.map(rule);
                if let Some((_, _, ref mut id)) = unit.previous_move {
                    fold(id);
                }
            }
        }
        if let Some((_, ref mut id)) = logical.stadium {
            fold(id);
        }
        logical.stadium_partner = logical.stadium_partner.map(rule);
        logical.copied_source = logical.copied_source.map(rule);
        if let Some(Pending::Borrow(borrow::Selection::Payment(ref mut id, _))) = logical.pending {
            fold(id);
        }

        logical
    }

    fn physical_action(&self, wanted: &Action, actions: &[Action]) -> Option<usize> {
        let deck = &self.seats[self.actor].deck;
        match wanted {
            Action::Pick { card } => {
                // The engine removes the first matching copy after a search.
                // Choose its printing only after inference has committed.
                let id = deck.iter().find(|&&id| self.rules_id(id) == *card)?;
                actions
                    .iter()
                    .position(|a| *a == Action::Pick { card: *id })
            }
            Action::Resolve { slot, index } => {
                use techniques::commands::{Command, Source};
                let matches = |id| {
                    actions.iter().position(|a| {
                        *a == Action::Resolve {
                            slot: *slot,
                            index: id,
                        }
                    })
                };
                // Take removes the last copy in the selected zone, except
                // for hand attachments. Match that exact position so mixing
                // printings cannot change the next shuffle or draw.
                if let Some(Pending::Process(Technique::Execute(
                    Command::Take(src, ..) | Command::FirstDiscardPick(src, ..),
                ))) = self.pending
                {
                    let mut pool = self.supply_pool(src).iter().copied();
                    let same = |&id: &Id| self.rules_id(id) == *index;
                    let id = if src == Source::Hand {
                        pool.find(same)
                    } else {
                        pool.rfind(same)
                    }?;
                    return matches(id);
                }
                if self.deck_choice()
                    || matches!(self.pending, Some(Pending::Item(s)) if s.full_search())
                {
                    for &id in deck {
                        if self.rules_id(id) == *index {
                            if let Some(j) = matches(id) {
                                return Some(j);
                            }
                        }
                    }
                }
                // Resolve indices can also be positions or public choices.
                matches(*index).or_else(|| {
                    actions.iter().position(|a| match a {
                        Action::Resolve { slot: s, index: id } => {
                            s == slot && self.rules_id(*id) == *index
                        }
                        _ => false,
                    })
                })
            }
            Action::Borrow {
                slot,
                source,
                attack,
                discard,
            } => actions.iter().position(|a| match a {
                Action::Borrow {
                    slot: s,
                    source: id,
                    attack: k,
                    discard: d,
                } => s == slot && self.rules_id(*id) == *source && k == attack && d == discard,
                _ => false,
            }),
            _ => actions.iter().position(|a| a == wanted),
        }
    }
}

#[test]
fn attack_search_takes_the_same_copy_from_a_mixed_deck() {
    use techniques::commands::{Command, Destination, Filter, Source};
    let c = Catalog::standard("en", Default::default())
        .unwrap()
        .with_printings()
        .unwrap();
    let deck = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
    let id = |s| c.deck_index(s).unwrap();
    let mut game = tests::active_game(&c, &deck, 77, [id("sv5-44"), id("sv9-30")]);
    let first = id("SVE-2");
    let last = id("SVE-10");
    assert_ne!(first, last);
    assert_eq!(game.rules_id(first), game.rules_id(last));
    game.seats[0].deck = vec![first, id("SVE-3"), last];
    game.phase = Phase::Resolve;
    game.pending = Some(Pending::Process(Technique::Execute(Command::Take(
        Source::Deck,
        Filter::Any,
        Destination::Secret,
        1,
        true,
    ))));
    let wanted = Action::Resolve {
        slot: 0,
        index: game.rules_id(first),
    };
    let options = game.legal();
    let chosen = game.physical_action(&wanted, &options).unwrap();
    assert_eq!(
        options[chosen],
        Action::Resolve {
            slot: 0,
            index: last
        }
    );
}
