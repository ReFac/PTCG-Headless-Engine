//! Hidden hands are revealed only to the player paying for an inspection.
//! The active resolver can change mid-turn, for example when both must discard.
use super::*;

impl Game<'_> {
    pub(super) fn hand_options(
        &self,
        card: Instruction,
        step: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        let p = &self.seats[self.actor];
        if card == Ortega {
            out.push(resolve(0, 0));
            return true;
        }
        for (i, id) in unique(&p.hand) {
            let c = &self.catalog.cards[id];
            if match card {
                Perrin | Tyme => is_mon(c),
                Gwynn => is_mon(c) && !c.stats().has_rule_box,
                Boss => {
                    p.field[0].status.no_attach_until != self.turn
                        && !(p.locks.venue_special == self.turn
                            && matches!(c.kind, Kind::Special(_)))
                        && Trainer::FindEnergy.accepts(c)
                        && self.holder(self.actor, &p.field[0]).allows(c)
                }
                _ => true,
            } {
                out.push(resolve(0, i))
            }
        }
        matches!(card, Perrin | Gwynn) && step == 1 || card == Naveen && p.hand.len() < 5
    }
    pub(super) fn resolve_hand(
        &mut self,
        card: Instruction,
        step: usize,
        choice: Option<(usize, usize)>,
    ) {
        let a = self.actor;
        let n = self.seats[1 - a].field.len() - 1;
        let p = &mut self.seats[a];
        if matches!(card, Gwynn | Naveen) {
            let mut count = step;
            if let Some((_, i)) = choice {
                p.discard.push(p.hand.remove(i));
                count += 1;
                if !p.hand.is_empty() && (card == Naveen || count < 2) {
                    return self.trainer_step(Stage::Hand(card, count));
                }
            }
            if card == Naveen {
                draw_to(p, 5)
            } else {
                p.draw(3 * count)
            }
            return self.trainer_done();
        }
        if card == Perrin {
            let mut count = step;
            if let Some((_, i)) = choice {
                let id = p.hand.remove(i);
                p.deck.push(id);
                p.revealed_returns.push(id);
                count += 1;
                if count == 1 {
                    return self.trainer_step(Stage::Hand(card, count));
                }
            }
            return self.trainer_step(Stage::Find(card, count, 0));
        }
        if let Some((_, i)) = choice {
            match card {
                Tyme => {
                    let id = p.hand.remove(i);
                    let name = &self.catalog.cards[id].name;
                    let name_key = self
                        .catalog
                        .cards
                        .iter()
                        .position(|c| is_mon(c) && &c.name == name)
                        .unwrap();
                    p.tyme = Some(id);
                    self.actor = 1 - a;
                    return self.trainer_step(Stage::GuessHp { name_key });
                }
                Morty | Iris | Radar | Canari => {
                    p.discard.push(p.hand.remove(i));
                    match card {
                        Morty => p.draw(n),
                        Canari => return self.trainer_step(Stage::Find(card, 4, 0)),
                        Iris => draw_to(p, 6),
                        Radar => return self.trainer_step(Stage::Find(Radar, 2, 0)),
                        _ => unreachable!(),
                    }
                }
                Kofu | Dendra => {
                    p.deck.insert(0, p.hand.remove(i));
                    if card == Dendra {
                        draw_to(p, 5)
                    } else if step == 0 {
                        return self.trainer_step(Stage::Hand(card, 1));
                    } else {
                        p.draw(4)
                    }
                }
                Xerosic | Trimmer => {
                    p.discard.push(p.hand.remove(i));
                    if p.hand.len() > if card == Trimmer { 5 } else { 3 } {
                        return self.trainer_step(Stage::Hand(card, 0));
                    }
                    if card == Trimmer && a != self.current() && self.seats[1 - a].hand.len() > 5 {
                        self.actor = 1 - a;
                        return self.trainer_step(Stage::Hand(card, 0));
                    }
                }
                Ortega => p.draw(1),
                Boss => {
                    p.played.push(p.hand[i]);
                    self.attach_from_hand(i, 0);
                    if self.pending.is_some() {
                        return;
                    }
                }
                _ => unreachable!(),
            }
        }
        self.trainer_done()
    }
    pub(super) fn inspect_options(
        &self,
        card: Instruction,
        left: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        let mut ids = self.seats[1 - self.actor].hand.clone();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let c = &self.catalog.cards[id];
            if match card {
                Arm => is_mon(c),
                Erika => c.basic(),
                Ortega => true,
                Eri => Trainer::FindItem.accepts(c),
                GiacomoDraw | Emma => false,
                Swatter => Trainer::FindEnergy.accepts(c),
                _ => unreachable!(),
            } {
                out.push(resolve(0, id))
            }
        }
        card == Eri && left == 1
    }
    pub(super) fn resolve_inspect(
        &mut self,
        card: Instruction,
        left: usize,
        choice: Option<(usize, usize)>,
    ) {
        let a = self.actor;
        let can_switch = card != Erika || !self.trainer_protected(1 - a, 0, true);
        let q = &mut self.seats[1 - a];
        if let Some((_, id)) = choice {
            q.hand.remove(q.hand.iter().position(|&i| i == id).unwrap());
            match card {
                Arm | Swatter => q.deck.insert(0, id),
                Erika => {
                    q.field.push(Unit::new(id, self.turn));
                    if can_switch {
                        q.switch(q.field.len() - 1)
                    }
                }
                Ortega => {
                    q.deck.insert(0, id);
                    self.actor = 1 - a;
                    return self.trainer_step(Stage::Hand(Ortega, 0));
                }
                Eri => {
                    q.discard.push(id);
                    if left > 1 {
                        return self.trainer_step(Stage::Inspect(card, left - 1));
                    }
                }
                _ => unreachable!(),
            }
        }
        if card == Emma {
            let n = q
                .hand
                .iter()
                .filter(|&&i| is_mon(&self.catalog.cards[i]))
                .count();
            self.seats[a].draw(n)
        } else if card == GiacomoDraw {
            let n = q
                .hand
                .iter()
                .filter(|&&i| Trainer::FindSupporter.accepts(&self.catalog.cards[i]))
                .count();
            self.seats[a].draw(2 * n)
        }
        self.trainer_done()
    }
}
