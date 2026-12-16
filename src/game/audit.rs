//! Diagnostic checks for the match owner. Never hand this API or both lists
//! to a policy. Bots should use only their own Observation.
use super::*;

/// A checked deck's exact physical card IDs, for repeated audits against one catalog.
pub struct Inventory<'a> {
    catalog: &'a Catalog,
    ids: Vec<Id>,
}

/// Captured before the stack is discarded or returned to the hand.
#[derive(Clone)]
pub(super) struct Exit {
    origin: Option<u8>,
    slot: usize,
    card: Id,
    damage: u16,
}

impl Exit {
    pub(super) fn new(unit: &Unit, slot: usize) -> Self {
        Self {
            origin: unit.audit_origin,
            slot,
            card: unit.top(),
            damage: unit.damage,
        }
    }
}

/// Visible changes to the field during a single step.
#[derive(Default)]
pub(crate) struct FieldChanges {
    /// Original slot, surviving slot, net increase in damage.
    pub damage: Vec<(usize, usize, u16)>,
    /// Original slot and top card (or last visible for new entrants), damage added.
    pub knockouts: Vec<(usize, Id, u16)>,
}

impl Catalog {
    pub fn inventory(&self, deck: &Deck) -> Result<Inventory<'_>, String> {
        let mut ids = self.expand(deck)?;
        ids.sort_unstable();
        Ok(Inventory { catalog: self, ids })
    }
}

pub(super) fn flip_coin(rng: &mut ChaCha8Rng, coins: &mut Coins, inverse: bool) -> bool {
    // Keep the lab's original random stream, including the confusion check,
    // which samples the failure event rather than the success event.
    let heads = (rng.gen::<bool>() ^ inverse) && !coins.forced;
    coins.events.push(heads);
    heads
}

impl Game<'_> {
    pub fn audit_coins(&self) -> &[bool] {
        &self.coins
    }
    /// Actual cards drawn, including mulligans, and own knocked-out units.
    pub fn audit_counts(&self) -> [(u32, u32); 2] {
        self.seats
            .each_ref()
            .map(|s| (s.draw_count, s.knockout_count))
    }
    /// Opt-in local audit. Carry the original position with the stack, even
    /// through switches, simultaneous removals and identical physical copies.
    /// New entrants have no previous slot. Clear all tags before returning.
    pub(crate) fn audit_field(
        &mut self,
        step: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<[FieldChanges; 2], String> {
        let mut before = [[(0, 0, false); u16::BITS as usize]; 2];
        for (seat, old) in before.iter_mut().enumerate() {
            self.seats[seat].audit_knockouts = Some(Vec::new());
            for (slot, entry) in old
                .iter_mut()
                .enumerate()
                .take(self.seats[seat].field.len())
            {
                let unit = &self.seats[seat].field[slot];
                let lethal = unit.damage > 0 && unit.damage >= self.hp(seat, slot);
                *entry = (unit.top(), unit.damage, lethal);
                self.seats[seat].field[slot].audit_origin = Some(slot as u8);
            }
        }
        let result = step(self);
        let mut changes: [FieldChanges; 2] = Default::default();
        for (seat, (old, change)) in before.iter().zip(&mut changes).enumerate() {
            for now in 0..self.seats[seat].field.len() {
                let unit = &mut self.seats[seat].field[now];
                if let Some(origin) = unit.audit_origin.take() {
                    let slot = usize::from(origin);
                    let added = unit.damage.saturating_sub(old[slot].1);
                    // Pending self-KOs can mark the stack with a sentinel
                    // while its owner finishes making attachment choices.
                    if added > 0 && unit.damage < self.hp(seat, now) {
                        change.damage.push((slot, now, added));
                    }
                }
            }
            for exit in self.seats[seat].audit_knockouts.take().unwrap_or_default() {
                let (slot, card, damage, lethal) = if let Some(origin) = exit.origin {
                    let slot = usize::from(origin);
                    let (card, damage, lethal) = old[slot];
                    (slot, card, damage, lethal)
                } else {
                    (exit.slot, exit.card, 0, false)
                };
                // Self-knockout powers use a marker instead of real counters.
                let added = if lethal || matches!(exit.damage, 999 | u16::MAX) {
                    0
                } else {
                    exit.damage.saturating_sub(damage)
                };
                change.knockouts.push((slot, card, added));
            }
            change.knockouts.sort_by_key(|entry| entry.0);
        }
        result.map(|_| changes)
    }

    /// One-off audit. For repeated checks, prepare each deck with [`Catalog::inventory`].
    pub fn audit(&self, decks: [&Deck; 2]) -> Result<(), String> {
        self.audit_inventory([
            &self.catalog.inventory(decks[0])?,
            &self.catalog.inventory(decks[1])?,
        ])
    }

    pub(super) fn inventory(&self) -> [Vec<Id>; 2] {
        std::array::from_fn(|i| {
            let p = &self.seats[i];
            let mut ids = Vec::with_capacity(60);
            for zone in [&p.deck, &p.hand, &p.prizes, &p.discard] {
                ids.extend_from_slice(zone);
            }
            ids.extend(p.tyme);
            ids.extend(self.unclaimed_prizes(i));
            for u in &p.field {
                ids.extend_from_slice(&u.stack);
                ids.extend_from_slice(&u.energy);
                ids.extend(u.tools());
            }
            if let Some((owner, id)) = self.stadium {
                if owner == i {
                    ids.push(id);
                    ids.extend(self.stadium_partner);
                }
            }
            ids.sort_unstable();
            ids
        })
    }

    /// Check every zone and legal state against the original physical decks.
    pub fn audit_inventory(&self, decks: [&Inventory<'_>; 2]) -> Result<(), String> {
        if decks.iter().any(|d| !std::ptr::eq(d.catalog, self.catalog)) {
            return Err("audit deck belongs to a different catalog".into());
        }
        let cards = &self.catalog.cards;
        if self.actor > 1 || (self.phase == Phase::Finished) != self.outcome.is_some() {
            return Err("invalid actor or terminal state".into());
        }
        if self.outcome.is_none()
            && ((self.phase == Phase::Resolve) != self.pending.is_some()
                || (self.phase == Phase::Search) != self.search.is_some())
        {
            return Err("decision phase disagrees with pending effects".into());
        }
        if let Some((owner, id)) = self.stadium {
            if owner > 1 || !matches!(cards.get(id).map(|c| &c.kind), Some(Kind::Stadium(_))) {
                return Err("invalid shared field card".into());
            }
            match self.stadium_partner {
                None if cards[id].stadium_half.is_none() => {}
                Some(other) if cards.get(other).is_some_and(|c| cards[id].pairs_with(c)) => {}
                _ => return Err("invalid Legendary Stadium pair".into()),
            }
        } else if self.stadium_partner.is_some() {
            return Err("unpaired Stadium half".into());
        }
        for (i, physical) in self.inventory().into_iter().enumerate() {
            let p = &self.seats[i];
            if p.prizes.len() > 6
                || (self.turn > 0
                    && self.outcome.is_none()
                    && p.field.is_empty()
                    && !matches!(
                        self.pending,
                        Some(Pending::Claim { .. } | Pending::Ability(Link::LuckyPrize, _))
                    ))
            {
                return Err(format!("seat {i}: invalid field or prizes"));
            }
            for u in &p.field {
                if u.stack.is_empty()
                    || u.stack.iter().any(|&id| {
                        !cards.get(id).is_some_and(|c| {
                            matches!(c.kind, Kind::Pokemon(_)) || c.relic().is_some()
                        })
                    })
                    || u.energy.iter().any(|&id| {
                        !matches!(
                            cards.get(id).map(|c| &c.kind),
                            Some(Kind::Energy(_) | Kind::Special(_))
                        )
                    })
                    || u.tools()
                        .any(|id| !matches!(cards.get(id).map(|c| &c.kind), Some(Kind::Tool(_))))
                {
                    return Err(format!("seat {i}: invalid attachment or evolution stack"));
                }
            }
            if physical != decks[i].ids {
                return Err(format!(
                    "seat {i}: physical card inventory changed on step {}",
                    self.steps
                ));
            }
        }
        if self.outcome.is_none() && self.legal().is_empty() {
            return Err("no choice in nonterminal state".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{en, fixture, id};

    #[test]
    fn pending_self_knockout_waits_for_resolution() {
        let mut game = fixture();
        let pending = game
            .audit_field(|g| {
                g.seats[0].field[0].damage = u16::MAX;
                Ok(())
            })
            .unwrap();
        assert!(pending[0].damage.is_empty() && pending[0].knockouts.is_empty());
        let resolved = game
            .audit_field(|g| {
                g.settle_main();
                Ok(())
            })
            .unwrap();
        assert_eq!(resolved[0].knockouts, [(0, id("sv5-44"), 0)]);
    }

    #[test]
    fn new_entrant_and_devolved_stack_use_the_correct_public_card() {
        let mut game = fixture();
        let original = game.seats[0].field[0].top();
        game.seats[0].field[0].stack.insert(0, id("sv9-30"));
        game.seats[0].field[0].damage = 40;
        let changes = game
            .audit_field(|g| {
                let p = &mut g.seats[0];
                p.field[0].stack.pop();
                p.field[0].damage = 240;
                p.field.push(en("sv5-44"));
                p.field[1].damage = 130;
                g.settle_main();
                Ok(())
            })
            .unwrap();
        assert!(changes[0].damage.is_empty());
        assert_eq!(
            changes[0].knockouts,
            [(0, original, 200), (1, id("sv5-44"), 130)]
        );
        assert_eq!(game.audit_counts()[0].1, 2);
    }

    #[test]
    fn audit_clears_on_rejection_and_filters_direct_self_knockout_markers() {
        let mut game = fixture();
        assert!(game.audit_field(|g| g.step(usize::MAX)).is_err());
        assert!(game.seats.iter().all(
            |p| p.audit_knockouts.is_none() && p.field.iter().all(|u| u.audit_origin.is_none())
        ));
        let changes = game
            .audit_field(|g| {
                g.seats[0].field[0].damage = 999;
                g.settle_main();
                Ok(())
            })
            .unwrap();
        assert_eq!(changes[0].knockouts, [(0, id("sv5-44"), 0)]);
    }

    #[test]
    fn simultaneous_knockouts_and_switches_keep_the_old_slots() {
        let mut game = fixture();
        for p in &mut game.seats {
            p.field = vec![en("sv5-44"), en("sv5-44"), en("sv5-44")];
            p.field[0].damage = 30;
        }
        let changes = game
            .audit_field(|g| {
                g.seats[0].switch(2);
                g.seats[0].field[0].damage = 110;
                g.seats[0].field[2].damage += 10;
                g.seats[1].field[0].damage = 110;
                g.seats[1].field[1].damage = 20;
                g.seats[1].field[2].damage = 110;
                g.settle_main();
                Ok(())
            })
            .unwrap();
        let card = id("sv5-44");
        assert_eq!(changes[0].damage, [(0, 1, 10)]);
        assert_eq!(changes[0].knockouts, [(2, card, 110)]);
        assert_eq!(changes[1].knockouts, [(0, card, 80), (2, card, 110)]);
        assert_eq!(changes[1].damage, [(1, 0, 20)]);
        assert_eq!(game.audit_counts().map(|c| c.1), [1, 2]);
        assert!(game.seats.iter().all(
            |p| p.audit_knockouts.is_none() && p.field.iter().all(|u| u.audit_origin.is_none())
        ));
    }
}
