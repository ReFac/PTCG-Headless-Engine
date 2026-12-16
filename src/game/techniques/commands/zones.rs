//! Stack moves do not count as knockouts. Resolve on-hit reactions on the
//! original combatants, then move or discard the whole stack and its attachments.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Exit {
    Hand,
    Deck,
    Discard,
    Pokemon,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    RemoveBench(usize, u16),
    KeepThree(u16),
    CoinBench,
    BothShuffle,
    OwnExit(Exit, bool),
    ParalysisExit,
    EnemyReturn,
    AllyReturn,
    AllyShuffle,
    DelayDiscard,
    PayRocket,
    Gift,
    EvolveSwitch,
    ChargeSwitch,
    SwitchBoth,
    SwitchEnemy,
    PullStun,
    DevolveOne,
    DevolveActive,
    DevolveAll(bool),
    Disguise,
    DropBooster,
    Thirty,
    Symbol,
    PeekPrize,
    SeenPrize(usize),
}
use Zone::*;
impl Game<'_> {
    fn zone_choice(&mut self, z: Zone) {
        self.choose_command(Exchange(z))
    }
    fn exit_unit(&mut self, owner: usize, i: usize, to: Exit) {
        if to == Exit::Deck {
            return self.shuffle_unit(owner, i);
        }
        let p = &mut self.seats[owner];
        let mut u = p.field.remove(i);
        if to == Exit::Discard {
            p.discard.append(&mut u.stack)
        } else {
            p.hand.append(&mut u.stack)
        }
        let dest = if to == Exit::Hand {
            &mut p.hand
        } else {
            &mut p.discard
        };
        dest.append(&mut u.energy);
        dest.extend(u.take_tools());
        if i == 0 {
            p.promote = true
        }
    }
    pub(in crate::game) fn pending_exits(&mut self) {
        for owner in 0..2 {
            let p = &self.seats[owner];
            if p.promote || p.field.is_empty() {
                continue;
            }
            if let Some(to) = p.field[0].status.exit {
                self.exit_unit(owner, 0, to)
            }
        }
    }
    pub(in crate::game) fn delayed_exit(&mut self, owner: usize) {
        if self.seats[owner].field[0].status.discard_turn == self.turn {
            self.exit_unit(owner, 0, Exit::Discard)
        }
    }
    fn devolve(&mut self, b: usize, i: usize, deck: bool) {
        let preserve = self.has_link(1 - b, Link::PoisonSac);
        let p = &mut self.seats[b];
        let u = &mut p.field[i];
        if u.stack.len() <= 1 {
            return;
        }
        let id = u.stack.pop().unwrap();
        if deck {
            p.deck.push(id)
        } else {
            p.hand.push(id)
        }
        u.entered = self.turn;
        u.status.on_evolution(preserve);
        u.used = false;
    }
    pub(super) fn zone_start(&mut self, z: Zone) {
        let a = self.current();
        let b = 1 - a;
        let blocked = self.stopped(b, 0);
        match z {
            CoinBench => {
                if self.heads(1) == 1 {
                    self.zone_choice(RemoveBench(1, 0))
                }
            }
            KeepThree(_) if self.seats[b].field.len() <= 4 => {}
            BothShuffle => {
                self.seats[a].locks.promote_first = self.turn;
                self.seats[a].field[0].status.exit = Some(Exit::Deck);
                if !blocked {
                    self.seats[b].field[0].status.exit = Some(Exit::Deck)
                }
            }
            OwnExit(to, optional) => {
                if matches!(to, Exit::Hand | Exit::Pokemon) && self.return_locked(a) {
                    return;
                }
                if optional {
                    self.zone_choice(z)
                } else {
                    self.seats[a].field[0].status.exit = Some(to)
                }
            }
            ParalysisExit => {
                if !blocked {
                    self.seats[b].field[0].status.apply(Condition::Paralyzed)
                }
                self.seats[a].field[0].status.exit = Some(Exit::Deck)
            }
            EnemyReturn => {
                if self.heads(1) == 1 && !blocked && !self.return_locked(b) {
                    self.seats[b].field[0].status.exit = Some(Exit::Hand)
                }
            }
            AllyReturn if self.return_locked(a) => {}
            DelayDiscard => {
                if !blocked {
                    self.seats[b].field[0].status.discard_turn = self.turn + 1
                }
            }
            PayRocket => {
                let p = &mut self.seats[a];
                if let Some(i) = p.field[0].energy.iter().position(|&id| {
                    matches!(self.catalog.cards[id].kind, Kind::Special(Special::Rocket))
                }) {
                    p.discard.push(p.field[0].energy.remove(i));
                    if !blocked {
                        self.seats[b].field[0].status.exit = Some(Exit::Discard)
                    }
                }
            }
            Gift => {
                self.shuffle_unit(a, 0);
                self.choose_command(Take(
                    Source::Deck,
                    Filter::Any,
                    Destination::Secret,
                    3,
                    true,
                ))
            }
            PullStun if blocked => {}
            DevolveActive => {
                if !blocked && !self.return_locked(b) {
                    self.devolve(b, 0, false)
                }
            }
            DevolveOne if self.return_locked(b) => {}
            DevolveAll(deck) => {
                if !deck && self.return_locked(b) {
                    return;
                }
                let targets: Vec<_> = (0..self.seats[b].field.len())
                    .filter(|&i| !self.stopped(b, i))
                    .collect();
                for i in targets {
                    self.devolve(b, i, deck)
                }
                if deck {
                    self.seats[b].deck.shuffle(&mut self.rng)
                }
            }
            Disguise => {
                if self.heads(1) > 0 {
                    self.zone_choice(z)
                }
            }
            Thirty => {
                if self.seats[a].hand.len() == 30 {
                    self.attack_prizes(2, true)
                }
            }
            Symbol => {
                if self.seats[a].prizes.len() == 1 {
                    self.finish(Some(a), Reason::VictorySymbol)
                }
            }
            _ => self.zone_choice(z),
        }
    }
    pub(super) fn zone_choices(&self, z: Zone, add: &mut impl FnMut(usize, usize)) -> bool {
        let a = self.current();
        let b = 1 - a;
        let p = &self.seats[a];
        let q = &self.seats[b];
        let cards = &self.catalog.cards;
        match z {
            RemoveBench(_, mask) | KeepThree(mask) => {
                for i in 1..q.field.len() {
                    if mask & (1 << i) == 0 {
                        add(i, 0)
                    }
                }
            }
            AllyReturn | AllyShuffle | EvolveSwitch | ChargeSwitch | SwitchBoth => {
                for i in 1..p.field.len() {
                    add(i, 0)
                }
            }
            SwitchEnemy | PullStun => {
                for i in 1..q.field.len() {
                    add(i, 0)
                }
            }
            DevolveOne => {
                for (i, u) in q.field.iter().enumerate() {
                    if u.stack.len() > 1 {
                        add(i, 0)
                    }
                }
            }
            OwnExit(..) => {
                add(0, 0);
                return true;
            }
            DropBooster => {
                for (i, id) in p.field[0].tools().enumerate() {
                    if matches!(cards[id].kind, Kind::Tool(Tool::Future)) {
                        add(0, i)
                    }
                }
                return true;
            }
            Disguise => {
                for id in p
                    .deck
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    if Filter::Pokemon.accepts(&cards[id]) && self.can_enter_normally(&cards[id]) {
                        add(0, id)
                    }
                }
                return true;
            }
            PeekPrize => {
                for i in 0..q.prizes.len() {
                    if q.face_up & (1 << i) == 0 {
                        add(0, i)
                    }
                }
            }
            SeenPrize(_) => add(0, 0),
            _ => unreachable!(),
        }
        false
    }
    pub(super) fn zone_finish(&mut self, z: Zone, choice: Option<(usize, usize)>) {
        let a = self.current();
        let b = 1 - a;
        match z {
            RemoveBench(_, mut mask) | KeepThree(mut mask) => {
                if let Some((slot, _)) = choice {
                    mask |= 1 << slot;
                    match z {
                        RemoveBench(n, _) if n > 1 => {
                            return self.zone_choice(RemoveBench(n - 1, mask))
                        }
                        KeepThree(..) if mask.count_ones() < 3 => {
                            return self.zone_choice(KeepThree(mask))
                        }
                        _ => {}
                    }
                }
                let targets: Vec<_> = (1..self.seats[b].field.len())
                    .rev()
                    .filter(|&i| {
                        let marked = mask & (1 << i) != 0;
                        marked == matches!(z, RemoveBench(..)) && !self.stopped(b, i)
                    })
                    .collect();
                if !targets.is_empty() {
                    let q = &mut self.seats[b];
                    for i in targets {
                        let mut u = q.field.remove(i);
                        q.deck.append(&mut u.stack);
                        q.deck.append(&mut u.energy);
                        q.deck.extend(u.take_tools());
                    }
                    q.deck.shuffle(&mut self.rng);
                }
            }
            SwitchBoth => {
                self.seats[a].field[0].status.switch_to = choice.map(|(i, _)| i);
                if choice.is_some() && !self.stopped(b, 0) && self.seats[b].field.len() > 1 {
                    self.actor = b;
                    self.zone_choice(SwitchEnemy)
                }
            }
            EvolveSwitch | ChargeSwitch => {
                let Some((slot, _)) = choice else { return };
                self.seats[a].switch(slot);
                self.cleanse();
                if z == EvolveSwitch {
                    let mask = !(1 << slot);
                    self.choose_command(Take(
                        Source::Deck,
                        Filter::Pokemon,
                        Destination::Evolve(mask),
                        1,
                        true,
                    ))
                } else {
                    self.choose_command(Take(
                        Source::Hand,
                        Filter::Printed(Element::Lightning),
                        Destination::Fixed(slot),
                        2,
                        true,
                    ))
                }
            }
            Disguise => {
                let p = &mut self.seats[a];
                if let Some((_, id)) = choice {
                    let i = p.deck.iter().position(|&x| x == id).unwrap();
                    std::mem::swap(p.field[0].stack.last_mut().unwrap(), &mut p.deck[i])
                }
                p.deck.shuffle(&mut self.rng)
            }
            _ => {
                if let Some((slot, index)) = choice {
                    match z {
                        OwnExit(to, _) => self.seats[a].field[0].status.exit = Some(to),
                        AllyReturn => self.exit_unit(a, slot, Exit::Hand),
                        AllyShuffle => self.exit_unit(a, slot, Exit::Deck),
                        SwitchEnemy => self.post_switch = Some((b, slot)),
                        PullStun => {
                            self.seats[b].switch(slot);
                            self.cleanse();
                            self.strike_damage(0, 60, false);
                            if self.heads(1) > 0 && !self.stopped(b, 0) {
                                self.seats[b].field[0].status.apply(Condition::Paralyzed)
                            }
                        }
                        DevolveOne => {
                            if !self.stopped(b, slot) {
                                self.devolve(b, slot, false)
                            }
                        }
                        DropBooster => {
                            let p = &mut self.seats[a];
                            p.discard.push(p.field[0].remove_tool(index));
                            p.field[0].status.reduction = 150;
                            p.field[0].status.reduce_until = self.turn + 1;
                        }
                        PeekPrize => self.zone_choice(SeenPrize(index)),
                        SeenPrize(_) => {}
                        _ => unreachable!(),
                    }
                }
            }
        }
    }
}
