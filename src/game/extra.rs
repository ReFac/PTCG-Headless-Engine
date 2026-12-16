//! Multi-step resources, replacement and switch triggers in the lab.
//! Discarding one card per decision avoids enumerating every subset of a hand.
use super::*;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Follow {
    HandFuel(u16, u16),
    BoardFuel(u16, u16),
    Refill(usize),
    HandCharge,
    FireRecycle(Option<usize>),
    Wave,
    Diverse(usize, u16),
    Replace,
    SwitchIn(usize),
    Gather,
}

impl Game<'_> {
    fn wave_payments(&self) -> Vec<Vec<usize>> {
        let holder = &self.seats[self.actor].field[0];
        let cards = &self.catalog.cards;
        special::payments(cards, &holder.energy, 3, self.holder(self.actor, holder))
    }

    pub(super) fn follow_actions(&self, effect: Follow) -> Vec<Action> {
        use Follow::*;
        let a = self.actor;
        let p = &self.seats[a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        match effect {
            HandFuel(..) | HandCharge => {
                for (i, &id) in p.hand.iter().enumerate() {
                    if matches!(cards[id].kind, Kind::Energy(_)) && !p.hand[..i].contains(&id) {
                        if effect == HandCharge {
                            for (j, unit) in p.field.iter().enumerate() {
                                if unit.status.no_attach_until != self.turn {
                                    add(j, i)
                                }
                            }
                        } else {
                            add(0, i)
                        }
                    }
                }
            }
            BoardFuel(..) | Gather => {
                for (j, u) in p.field.iter().enumerate() {
                    if effect == Gather && j == 0 {
                        continue;
                    }
                    for (i, &id) in u.energy.iter().enumerate() {
                        if !u.energy[..i].contains(&id)
                            && (effect == Gather || matches!(cards[id].kind, Kind::Energy(_)))
                        {
                            add(j, i)
                        }
                    }
                }
            }
            FireRecycle(target) => {
                if let Some(i) = p
                    .discard
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Fire)))
                {
                    for j in 0..p.field.len() {
                        if target.is_none_or(|prev| prev == j) {
                            add(j, i)
                        }
                    }
                }
            }
            Refill(_) | SwitchIn(_) => add(0, 0),
            Wave => {
                let n = self.seats[1 - a].field.len();
                for i in 0..self.wave_payments().len() {
                    for j in 1..n {
                        add(j, i)
                    }
                    if n == 1 {
                        add(0, i)
                    }
                }
            }
            Replace | Diverse(..) => {
                let mut ids = p.deck.clone();
                ids.sort_unstable();
                ids.dedup();
                for id in ids {
                    let c = &cards[id];
                    let Kind::Pokemon(s) = &c.kind else { continue };
                    match effect {
                        Replace if c.basic() && c.name != cards[p.field[0].top()].name => {
                            add(0, id)
                        }
                        Diverse(_, mask) if mask & (1 << s.element as u8) == 0 => add(0, id),
                        _ => {}
                    }
                }
            }
        }
        if out.is_empty() || !matches!(effect, HandCharge | FireRecycle(None)) {
            out.push(Action::Skip)
        }
        out
    }

    pub(super) fn follow(&mut self, effect: Follow, choice: Option<(usize, usize)>) {
        use Follow::*;
        let a = self.actor;
        let cards = &self.catalog.cards;
        let triggers = if let (HandCharge, Some((slot, _))) = (effect, choice) {
            self.hand_attachment_effects(a, slot)
        } else {
            Default::default()
        };
        let p = &mut self.seats[a];
        if let Some((slot, index)) = choice {
            let next = match effect {
                HandFuel(n, d) => {
                    p.discard.push(p.hand.remove(index));
                    Some(HandFuel(n, d + n))
                }
                BoardFuel(n, d) => {
                    p.discard_energy(slot, &[index]);
                    Some(BoardFuel(n, d + n))
                }
                HandCharge => {
                    p.field[slot].energy.push(p.hand.remove(index));
                    p.field[slot].hand_attached(triggers, self.turn);
                    None
                }
                FireRecycle(target) => {
                    p.field[slot].energy.push(p.discard.remove(index));
                    target.is_none().then_some(FireRecycle(Some(slot)))
                }
                Refill(n) => {
                    p.draw(n.saturating_sub(p.hand.len()));
                    None
                }
                Wave => {
                    let pay = self.wave_payments().swap_remove(index);
                    let p = &mut self.seats[a];
                    for i in pay.into_iter().rev() {
                        p.deck.push(p.field[0].energy.remove(i))
                    }
                    p.deck.shuffle(&mut self.rng);
                    if slot > 0 {
                        self.hit_bench(1 - a, slot, 120);
                    }
                    None
                }
                Replace | Diverse(..) => {
                    let pos = p.deck.iter().position(|&id| id == index).unwrap();
                    let id = p.deck.remove(pos);
                    if let Diverse(left, mask) = effect {
                        p.hand.push(id);
                        p.public_picks.push(id);
                        let mask = mask | (1 << cards[id].stats().element as u8);
                        (left > 1 && !p.deck.is_empty()).then_some(Diverse(left - 1, mask))
                    } else {
                        self.discard_unit(a, 0);
                        self.seats[a].field.insert(0, Unit::new(id, self.turn));
                        None
                    }
                }
                SwitchIn(j) => {
                    p.switch(j);
                    Some(Gather)
                }
                Gather => {
                    let id = p.field[slot].energy.remove(index);
                    p.field[0].energy.push(id);
                    Some(Gather)
                }
            };
            if let Some(f) = next {
                self.defer(Pending::Follow(f));
                return;
            }
        }
        if matches!(effect, Diverse(..) | Replace) {
            self.seats[a].deck.shuffle(&mut self.rng);
        }
        match effect {
            HandFuel(_, damage) | BoardFuel(_, damage) => {
                self.defer(Pending::Snipe(damage));
                self.resolve_choice(Some((0, 0)));
            }
            Replace | SwitchIn(_) | Gather => self.settle_main(),
            _ => self.finish_turn(),
        }
    }
}
