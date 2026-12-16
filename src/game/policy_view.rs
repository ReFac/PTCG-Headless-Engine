//! Keep the visible table and its physical copies intact. A built-in policy
//! should see the same decision as the headless engine for a given rules deck.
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
        // Rules catalogs are already folded. In particular, do not clone
        // the game on the hot path used by batch play.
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

    fn rules_id(&self, id: Id) -> Id {
        self.catalog.printing(id).map_or(id, |p| p.rules_index)
    }

    // Generate legal actions using exactly the same code and ordering as the
    // rules catalog. Only the regular redacted observation goes to the bot.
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
                &mut seat.drawn,
                &mut seat.played,
                &mut seat.public_picks,
                &mut seat.judge_reveal,
                &mut seat.revealed_returns,
            ] {
                zone.iter_mut().for_each(fold);
            }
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
                // Full trainer searches are shown via visible_top, other deck
                // searches use searchable. Both remove copies in deck order.
                let matches = |id| {
                    actions.iter().position(|a| {
                        *a == Action::Resolve {
                            slot: *slot,
                            index: id,
                        }
                    })
                };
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
