//! Recovery never assumes the first card in a public discard pile is optimal.
use super::*;

impl Instruction {
    pub(super) fn recover_count(self) -> usize {
        match self {
            Headset | Pad | Retrieval | Nemona | Rosa | Philippe => 2,
            Tulip | Tarragon => 4,
            Haul => 6,
            MaxRod | Miriam | Recycler => 5,
            Lana => 3,
            Reboot => usize::BITS as usize,
            _ => 1,
        }
    }
}
impl Game<'_> {
    pub(super) fn recovery_options(
        &self,
        card: Instruction,
        left: usize,
        mask: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        if card == Pad && self.recycle_locked(self.actor)
            || matches!(
                card,
                Headset | Tulip | MaxRod | Retrieval | Nemona | Lana | Roark | Tarragon
            ) && self.recovery_locked(self.actor)
        {
            return false;
        }
        let p = &self.seats[self.actor];
        let cards = &self.catalog.cards;
        for (i, id) in unique(&p.discard) {
            let c = &cards[id];
            let yes = match card {
                Headset | Pad => Trainer::FindSupporter.accepts(c),
                Tulip => qualifies(c, Element::Psychic),
                Tarragon => qualifies(c, Element::Fighting),
                // The remaining total and count of selected Pokémon determine
                // both independent limits, in either selection order.
                Haul => {
                    qualifies(c, Element::Water)
                        && if is_mon(c) {
                            mask < 3
                        } else {
                            card.recover_count() - left - mask < 3
                        }
                }
                Tome => {
                    if c.basic() {
                        for (slot, u) in p.field.iter().enumerate() {
                            if cards[u.top()].basic() && u.stack.len() == 1 {
                                out.push(resolve(slot, i));
                            }
                        }
                    }
                    false
                }
                Miriam => is_mon(c),
                MaxRod => is_mon(c) || basic_energy(c),
                Retrieval | Recycler | Roark => basic_energy(c),
                Nemona => matches!(c.name.as_str(), "妮莫" | "Nemona"),
                Lana => is_mon(c) && !c.stats().has_rule_box || basic_energy(c),
                Mela | NBoost | Reboot | Sticker | Patch | Rosa | Philippe => {
                    if basic_energy(c) {
                        for (j, u) in p.field.iter().enumerate() {
                            let target = &cards[u.top()];
                            if match card {
                                Patch => {
                                    j > 0
                                        && matches!(c.kind, Kind::Energy(Element::Psychic))
                                        && self.of_type(self.actor, j, Element::Psychic)
                                }
                                Rosa => (mask == 0 || mask == 1 << j) && target.stats().stage2,
                                Philippe => {
                                    (mask == 0 || mask == 1 << j)
                                        && matches!(c.kind, Kind::Energy(Element::Metal))
                                        && self.of_type(self.actor, j, Element::Metal)
                                }
                                Mela => matches!(c.kind, Kind::Energy(Element::Fire)),
                                NBoost => j > 0 && ally(target, "N的", "N"),
                                Reboot => target.stats().future && mask & (1 << j) == 0,
                                Sticker => j > 0,
                                _ => unreachable!(),
                            } {
                                out.push(resolve(j, i))
                            }
                        }
                    }
                    false
                }
                _ => unreachable!(),
            };
            if yes {
                out.push(resolve(0, i))
            }
        }
        card != Reboot && left < card.recover_count()
    }
    pub(super) fn resolve_recovery(
        &mut self,
        card: Instruction,
        left: usize,
        mask: usize,
        choice: Option<(usize, usize)>,
    ) {
        let p = &mut self.seats[self.actor];
        if let Some((slot, i)) = choice {
            let id = p.discard.remove(i);
            match card {
                Tome => {
                    // Keep the Unit itself, including damage, status, previous
                    // attacks, attachments and time in play. Swap only cards.
                    let old = std::mem::replace(&mut p.field[slot].stack[0], id);
                    p.discard.push(old);
                }
                Pad | Miriam | Recycler | Haul => {
                    p.deck.push(id);
                    p.revealed_returns.push(id)
                }
                Reboot | NBoost | Sticker | Mela | Patch | Rosa | Philippe => {
                    p.field[slot].energy.push(id)
                }
                _ => {
                    p.public_picks.push(id);
                    p.hand.push(id)
                }
            }
            if left > 1 {
                let next = if card == Haul {
                    mask + usize::from(is_mon(&self.catalog.cards[id]))
                } else {
                    mask | 1 << slot
                };
                return self.trainer_step(Stage::Recover(card, left - 1, next));
            }
        }
        if matches!(card, Pad | Miriam | Recycler | Haul) {
            p.deck.shuffle(&mut self.rng);
            if card == Miriam {
                p.draw(3)
            }
        }
        if card == Mela {
            draw_to(p, 6)
        }
        self.trainer_done()
    }
}
