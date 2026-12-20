//! Searches and bounded inspections never expose the order of an unsearched deck.
use super::*;

impl Game<'_> {
    pub(super) fn find_options(
        &self,
        card: Instruction,
        left: usize,
        state: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        let a = self.actor;
        let p = &self.seats[a];
        let cards = &self.catalog.cards;
        let mut ids = p.deck.clone();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let c = &cards[id];
            let yes = match card {
                Gong => {
                    matches!(c.kind, Kind::Energy(Element::Fighting))
                        || c.basic() && c.stats().element == Element::Fighting
                }
                Arezu => {
                    matches!(&c.kind,Kind::Pokemon(s) if s.evolves_from.is_some() && !s.has_rule_box)
                }
                BallGuy => {
                    Trainer::FindItem.accepts(c)
                        && c.name.contains('球')
                        && p.hand
                            .iter()
                            .rev()
                            .take(3 - left)
                            .all(|&k| cards[k].name != c.name)
                }
                MegaSignal => is_mon(c) && c.stats().prizes == 3,
                Dawn => {
                    is_mon(c)
                        && match left {
                            3 => c.basic(),
                            2 => !c.basic() && !c.stats().stage2,
                            _ => c.stats().stage2,
                        }
                }
                Firebreather => matches!(c.kind, Kind::Energy(Element::Fire)),
                Canari => is_mon(c) && c.stats().element == Element::Lightning,
                Aarune => Trainer::FindSupporter.accepts(c) || matches!(c.kind, Kind::Stadium(_)),
                Skill => match left {
                    3 => is_mon(c),
                    2 => Trainer::FindSupporter.accepts(c),
                    _ => basic_energy(c),
                },
                Bell => Trainer::FindSupporter.accepts(c),
                Ethan => {
                    ally(c, "阿响的", "Ethan") || matches!(c.kind, Kind::Energy(Element::Fire))
                }
                Brock => c.basic() || left == 2 && is_mon(c),
                Drone | Cassiopeia | Blender => true,
                Tracker => Trainer::FindTools.accepts(c),
                Machine => {
                    Trainer::FindTools.accepts(c)
                        && (c.name.contains("招式学习器") || c.name.contains("Technical Machine"))
                }
                Student => is_mon(c) && !c.stats().has_rule_box,
                Hop => c.basic() && ally(c, "赫普的", "Hop"),
                Order => Trainer::FindItem.accepts(c),
                Proton => c.basic() && rocket(c),
                Love => {
                    is_mon(c)
                        && self.seats[1 - a]
                            .field
                            .iter()
                            .any(|u| cards[u.top()].name == c.name)
                }
                Aroma => is_mon(c) && !c.basic() && !c.stats().stage2,
                Receiver => {
                    Trainer::FindSupporter.accepts(c)
                        && (c.name.contains("火箭队") || c.name.contains("Team Rocket"))
                }
                Master | Emblem | Perrin => is_mon(c),
                Geeta | Coin | Janine | Misty => {
                    if basic_energy(c)
                        && (card != Misty || matches!(c.kind, Kind::Energy(Element::Water)))
                        && (card != Janine || matches!(c.kind, Kind::Energy(Element::Darkness)))
                    {
                        for j in 0..p.field.len() {
                            if match card {
                                Geeta | Misty => state == 0 || state == j + 1,
                                Janine => state & (1 << j) != 0,
                                _ => true,
                            } {
                                out.push(resolve(j, id))
                            }
                        }
                    }
                    false
                }
                Salvatore => {
                    if is_mon(c) && c.stats().power.is_none() {
                        for (j, u) in p.field.iter().enumerate() {
                            if c.stats().evolves_from.as_ref() == Some(&cards[u.top()].name) {
                                out.push(resolve(j, id))
                            }
                        }
                    }
                    false
                }
                Letter => basic_energy(c),
                Larry => {
                    if state == 1 {
                        is_mon(c)
                    } else {
                        c.basic()
                    }
                }
                RocketBall => rocket(c) && c.basic() == (state == 0),
                Clavell => c.basic() && c.stats().hp <= 120,
                Radar => is_mon(c) && c.stats().future,
                _ => unreachable!(),
            };
            if yes {
                out.push(resolve(0, id))
            }
        }
        !matches!((card, left), (Drone, _) | (Cassiopeia, 2) | (Blender, 5))
    }
    pub(super) fn resolve_find(
        &mut self,
        card: Instruction,
        left: usize,
        mut state: usize,
        choice: Option<(usize, usize)>,
    ) {
        let preserve = self.has_link(1 - self.actor, Link::PoisonSac);
        let p = &mut self.seats[self.actor];
        let mut more = matches!(card, Skill | Dawn);
        if let Some((slot, id)) = choice {
            p.deck.remove(p.deck.iter().position(|&i| i == id).unwrap());
            more = card != Brock || self.catalog.cards[id].basic();
            match card {
                Drone | Cassiopeia => p.hand.push(id),
                Blender => p.discard.push(id),
                Hop => p.field.push(Unit::new(id, self.turn)),
                Salvatore => {
                    let u = &mut p.field[slot];
                    u.stack.push(id);
                    u.entered = self.turn;
                    u.used = false;
                    u.status.on_evolution(preserve);
                }
                Geeta | Coin | Janine | Misty => {
                    p.field[slot].energy.push(id);
                    if matches!(card, Geeta | Misty) {
                        state = slot + 1
                    }
                    if card == Janine {
                        state &= !(1 << slot);
                        if slot == 0 {
                            p.field[0].status.apply(Condition::Poisoned)
                        }
                    }
                }
                _ => {
                    p.public_picks.push(id);
                    p.hand.push(id)
                }
            }
        }
        if more && left > 1 && !p.deck.is_empty() {
            return self.trainer_step(Stage::Find(card, left - 1, state));
        }
        p.deck.shuffle(&mut self.rng);
        if matches!(card, Order | Misty) {
            self.finish_turn()
        } else {
            self.trainer_done()
        }
    }
    pub(super) fn start_look(&mut self, card: Instruction) {
        let owner = if card == Flute {
            1 - self.actor
        } else {
            self.actor
        };
        let (n, left) = match card {
            Bill => (8, 8),
            Rika => (4, 2),
            Stick => (4, 4),
            Explorer => (6, 2),
            Great | Dusk | Grimsley => (7, 1),
            Hassel => (8, 3),
            Waitress => (6, 1),
            Bugs | Drayton => (7, 2),
            Flute => (5, self.capacity(owner) - self.seats[owner].field.len()),
            Reorder => (5, 5),
            Deduction => (3, 1),
            _ => unreachable!(),
        };
        self.trainer_step(Stage::Look(
            card,
            n.min(self.seats[owner].deck.len()),
            left,
            0,
        ))
    }
    pub(super) fn look_options(
        &self,
        card: Instruction,
        size: usize,
        left: usize,
        state: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        let p = &self.seats[if card == Flute {
            1 - self.actor
        } else {
            self.actor
        }];
        let cards = &self.catalog.cards;
        for i in 0..size {
            let c = &cards[p.deck[if card == Dusk {
                i
            } else {
                p.deck.len() - 1 - i
            }]];
            let yes = match card {
                Bill | Great | Dusk => is_mon(c),
                Grimsley => is_mon(c) && c.stats().element == Element::Darkness,
                Rika | Explorer | Reorder | Hassel | Deduction => true,
                Stick => Trainer::FindSupporter.accepts(c),
                Waitress => {
                    if basic_energy(c) {
                        out.extend((0..p.field.len()).map(|j| resolve(j, i)))
                    }
                    false
                }
                Bugs => qualifies(c, Element::Grass),
                Drayton => is_mon(c) && state != 1 || Trainer::FindTrainer.accepts(c) && state != 2,
                Flute => c.basic(),
                _ => unreachable!(),
            };
            if yes {
                out.push(resolve(0, i))
            }
        }
        !matches!(card, Rika | Explorer) && !(card == Hassel && left == 3)
    }
    pub(super) fn resolve_look(
        &mut self,
        card: Instruction,
        mut size: usize,
        left: usize,
        mut state: usize,
        choice: Option<(usize, usize)>,
    ) {
        let owner = if card == Flute {
            1 - self.actor
        } else {
            self.actor
        };
        let p = &mut self.seats[owner];
        if card == Deduction && choice.is_some() {
            return self.program_pick(Stage::Arrange(size, 0), choice);
        }
        if let Some((j, i)) = choice {
            let id = p.deck.remove(if card == Dusk {
                i
            } else {
                p.deck.len() - 1 - i
            });
            size -= 1;
            match card {
                Rika | Explorer | Hassel => p.hand.push(id),
                Reorder => p.discard.push(id),
                Waitress => p.field[j].energy.push(id),
                Flute | Grimsley => p.field.push(Unit::new(id, self.turn)),
                _ => {
                    if card == Drayton {
                        state = if is_mon(&self.catalog.cards[id]) {
                            1
                        } else {
                            2
                        }
                    }
                    p.hand.push(id);
                    p.public_picks.push(id)
                }
            }
            if size > 0 && left > 1 {
                return self.trainer_step(Stage::Look(card, size, left - 1, state));
            }
        }
        match card {
            Reorder => {
                if size > 0 {
                    return self.trainer_step(Stage::Arrange(size, 0));
                }
            }
            Rika | Deduction | Grimsley => {
                let mut bottom = p.deck.split_off(p.deck.len() - size);
                bottom.shuffle(&mut self.rng);
                p.deck.splice(..0, bottom);
            }
            Explorer => p.discard.extend(p.deck.drain(p.deck.len() - size..).rev()),
            _ => p.deck.shuffle(&mut self.rng),
        }
        self.trainer_done()
    }
}
