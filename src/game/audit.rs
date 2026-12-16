//! Diagnostic checks for the match owner. Never hand this API or both lists
//! to a policy. Bots should use only their own Observation.
use super::*;

/// A checked deck's exact physical card IDs, for repeated audits against one catalog.
pub struct Inventory<'a> {
    catalog: &'a Catalog,
    ids: Vec<Id>,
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
