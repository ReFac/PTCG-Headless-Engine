//! Trainer choices that depend on the current board. Resolving a Trainer may
//! change the player making choices, but never changes whose turn it is.
use super::*;

pub(super) fn is_tome(card: &Card) -> bool {
    matches!(
        card.kind,
        Kind::Trainer(Trainer::Extra(Item::Program(Tome)))
    )
}

impl Seat {
    // Both copies leave the hand even if a turn restriction cancels the Item.
    pub(in crate::game) fn play_second_tome(&mut self, cards: &[Card], success: bool) {
        let index = self
            .hand
            .iter()
            .position(|&id| is_tome(&cards[id]))
            .expect("playing Transformation Tome requires two copies");
        let id = self.hand.remove(index);
        if success {
            self.played.push(id);
        }
        self.discard.push(id);
    }
}

impl Game<'_> {
    pub(super) fn n_team(&self, a: usize) -> bool {
        [
            ("N的达摩狒狒", "N's Darmanitan"),
            ("N的索罗亚克ex", "N's Zoroark ex"),
            ("N的双倍多多冰", "N's Vanilluxe"),
            ("N的齿轮怪", "N's Klinklang"),
            ("N的莱希拉姆", "N's Reshiram"),
            ("N的捷克罗姆", "N's Zekrom"),
        ]
        .iter()
        .all(|&(zh, en)| self.named(a, zh, en))
    }

    pub(super) fn can_repel(&self, b: usize, slot: usize) -> bool {
        !self.trainer_protected(b, 0, false) && !self.trainer_protected(b, slot, false)
    }

    pub(super) fn grisham_target(&self, b: usize, j: usize) -> bool {
        self.seats[b].field[j].damage != 0
            && self.can_heal(b, j)
            && (b == self.current() || !self.trainer_protected(b, j, true))
    }

    pub(super) fn bell_target(&self, b: usize) -> bool {
        let u = &self.seats[b].field[0];
        let card = &self.catalog.cards[u.top()];
        card.relic().is_none()
            && !self.of_type(b, 0, Element::Darkness)
            && u.status.special != Some(Condition::Confused)
            && (b == self.current() || !self.trainer_protected(b, 0, false))
            && !matches!(
                self.link(b, 0),
                Some(Link::PurifyingSalt | Link::NoConfusion)
            )
            && !(self.venue_for(b) == Some(Stadium::Festival) && !u.energy.is_empty())
            && self.matching_energy(b, 0, Element::Water, Special::Bubbly) == 0
            && !(self.has_tool(b, 0, Tool::Ancient) && card.stats().ancient)
            && !u
                .energy
                .iter()
                .any(|&id| matches!(self.catalog.cards[id].kind, Kind::Special(Special::Therapy)))
    }

    pub(super) fn expanded_options(
        &self,
        card: Instruction,
        state: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        match card {
            Surge => {
                out.push(resolve(0, 0));
                return true;
            }
            Repel => {
                out.extend(
                    (1..p.field.len())
                        .filter(|&j| self.can_repel(a, j))
                        .map(|j| resolve(j, 0)),
                );
            }
            Az | Zinnia if state == 0 => {
                out.extend((1..p.field.len()).map(|j| resolve(j, 0)));
            }
            Zinnia => {
                let dst = self.holder(a, &p.field[0]);
                for (i, id) in unique(&p.field[state].energy) {
                    if dst.allows(&cards[id]) {
                        out.push(resolve(state, i));
                    }
                }
            }
            Acerola => out.extend((0..p.field.len()).map(|j| resolve(j, 0))),
            Timepiece => {
                for (j, u) in p.field.iter().enumerate() {
                    if self.of_type(a, j, Element::Psychic) {
                        out.extend((1..u.stack.len()).map(|count| resolve(j, count)));
                    }
                }
            }
            Wally | Jacinthe | RiceBall | Jumbo => {
                for (j, u) in p.field.iter().enumerate() {
                    if u.damage > 0
                        && self.can_heal(a, j)
                        && match card {
                            Wally => cards[u.top()].stats().prizes == 3,
                            Jacinthe => self.of_type(a, j, Element::Psychic),
                            Jumbo => j == 0 && self.power_units(a, j, None) >= 3,
                            RiceBall => j == 0,
                            _ => unreachable!(),
                        }
                    {
                        out.push(resolve(j, 0))
                    }
                }
            }
            Galette => {
                let u = &p.field[0];
                let conditions = [
                    u.status.poisoned,
                    u.status.burned,
                    u.status.special.is_some(),
                ];
                for (i, yes) in conditions.into_iter().enumerate() {
                    if yes {
                        out.push(resolve(0, i + 1))
                    }
                }
                if !conditions.contains(&true) && u.damage > 0 && self.can_heal(a, 0) {
                    out.push(resolve(0, 0))
                }
            }
            Blowtorch | RustGrunt => {
                for (j, u) in q.field.iter().enumerate() {
                    if self.trainer_protected(1 - a, j, card.is_supporter()) {
                        continue;
                    }
                    for (i, id) in unique(&u.energy) {
                        if card == RustGrunt || matches!(cards[id].kind, Kind::Special(_)) {
                            out.push(resolve(j, i))
                        }
                    }
                    // Tools follow Energy indices. The slot after the last
                    // opposing Pokémon denotes the Stadium, regardless of owner.
                    if card == Blowtorch {
                        out.extend(
                            u.tools()
                                .enumerate()
                                .map(|(i, _)| resolve(j, u.energy.len() + i)),
                        );
                    }
                }
                if card == Blowtorch && self.stadium.is_some() {
                    out.push(resolve(q.field.len(), 0))
                }
            }
            _ => unreachable!(),
        }
        false
    }

    pub(super) fn expanded_field(&mut self, card: Instruction, state: usize, j: usize, i: usize) {
        let a = self.actor;
        let turn = self.turn;
        let cards = &self.catalog.cards;
        match card {
            Acerola => self.seats[a].field[j].acerola_until = turn + 1,
            Repel => self.seats[a].switch(j),
            Az | Zinnia if state == 0 => {
                self.seats[a].switch(j);
                if card == Zinnia {
                    return self.trainer_step(Stage::Field(card, j, 0));
                }
                if ex(&cards[self.seats[a].field[j].top()]) && self.can_heal(a, j) {
                    self.seats[a].field[j].heal(80, turn)
                }
            }
            Zinnia => {
                let field = &mut self.seats[a].field;
                let id = field[j].energy.remove(i);
                field[0].energy.push(id);
            }
            Timepiece => {
                let preserve = self.has_link(1 - a, Link::PoisonSac);
                let p = &mut self.seats[a];
                let u = &mut p.field[j];
                p.hand.extend(u.stack.drain(u.stack.len() - i..).rev());
                u.status.on_evolution(preserve);
                u.entered = turn;
                u.used = false;
            }
            Blowtorch | RustGrunt => {
                let q = &mut self.seats[1 - a];
                if j == q.field.len() {
                    self.remove_stadium()
                } else {
                    let u = &mut q.field[j];
                    let id = if i < u.energy.len() {
                        u.energy.remove(i)
                    } else {
                        u.remove_tool(i - u.energy.len())
                    };
                    q.discard.push(id)
                }
            }
            Galette => {
                let heal = self.can_heal(a, 0);
                let u = &mut self.seats[a].field[0];
                if heal {
                    u.heal(20, turn)
                }
                let s = &mut u.status;
                match i {
                    1 => {
                        s.poisoned = false;
                        s.poison_extra = 0;
                    }
                    2 => s.burned = false,
                    3 => {
                        s.special = None;
                        s.deep_sleep = false;
                        s.confusion_extra = 0;
                    }
                    _ => {}
                }
            }
            Wally | Jacinthe | RiceBall | Jumbo => {
                let return_energy = card == Wally && !self.return_locked(a);
                let p = &mut self.seats[a];
                let u = &mut p.field[j];
                let amount = match card {
                    Wally => {
                        if return_energy {
                            p.hand.append(&mut u.energy);
                        }
                        u.damage
                    }
                    Jacinthe => 150,
                    Jumbo => 80,
                    // The played copy has already entered the discard pile.
                    RiceBall => {
                        30 * p
                            .discard
                            .iter()
                            .filter(|&&id| cards[id].name == "Tasty Rice Ball")
                            .count() as u16
                    }
                    _ => unreachable!(),
                };
                u.heal(amount, turn)
            }
            _ => unreachable!(),
        }
        self.trainer_done()
    }
}
