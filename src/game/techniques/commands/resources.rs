use super::*;
use std::collections::BTreeSet;

impl Game<'_> {
    pub(super) fn resource_start(&mut self, cmd: Command) {
        use Destination::*;
        use Filter::*;
        use Source::{Deck, Discard};
        let a = self.current();
        let b = 1 - a;
        let plan = match cmd {
            FirstCall => Take(Deck, Basic, Bench, 3, true),
            FirstGrow => {
                self.technique(Grow, 0, 0, false);
                return;
            }
            TakeByBench => Take(Deck, Any, Secret, self.seats[a].field.len() - 1, true),
            TakeByPrizes => Take(
                Discard,
                Printed(Element::Lightning),
                Field,
                6 - self.seats[b].prizes.len(),
                true,
            ),
            SalvageRoll => Take(Discard, Any, Hand, self.heads(3), true),
            RechargeRoll => Take(
                Discard,
                Printed(Element::Lightning),
                Rear,
                self.heads(3),
                true,
            ),
            ChainCharge => Take(
                Deck,
                Printed(Element::Lightning),
                Active,
                self.chain_heads(),
                true,
            ),
            WaterCharge if self.heads(1) > 0 => {
                Take(Deck, Printed(Element::Water), Active, 2, true)
            }
            GrassCall => Take(Deck, OfType(Element::Grass), Bench, self.heads(2), true),
            Gamble(loss) => {
                if self.heads(1) > 0 {
                    Take(Deck, Any, Secret, 1, true)
                } else if loss {
                    PayHand(0)
                } else {
                    return;
                }
            }
            OpponentMove if self.heads(1) > 0 => Pay(true, Energy, 1, Follow::Move, false),
            FlipDiscard if self.heads(1) == 0 => {
                Pay(false, Energy, usize::MAX, Follow::Discard, false)
            }
            DiscardChain(back) => Pay(
                true,
                Energy,
                self.chain_heads(),
                if back {
                    Follow::Shuffle
                } else {
                    Follow::Discard
                },
                false,
            ),
            TailsLoss => Pay(false, Energy, 3 - self.heads(3), Follow::Discard, false),
            LoseSpecial => {
                for i in 0..self.seats[b].field.len() {
                    if !self.stopped(b, i) {
                        let q = &mut self.seats[b];
                        q.field[i].energy.retain(|&id| {
                            if matches!(self.catalog.cards[id].kind, Kind::Special(_)) {
                                q.discard.push(id);
                                false
                            } else {
                                true
                            }
                        });
                    }
                }
                return;
            }
            DamageParalyze if self.heads(1) > 0 => {
                if !self.stopped(b, 0) {
                    self.seats[b].field[0].status.apply(Condition::Paralyzed);
                }
                Pay(true, Energy, 1, Follow::Discard, false)
            }
            Pay(..) | Take(..) | HandFuel(_) => cmd,
            _ => return,
        };
        match plan {
            Take(_, _, _, 0, _) | Pay(_, _, 0, _, _) => {}
            Pay(true, ..) if self.stopped(b, 0) => {}
            Pay(true, _, _, Follow::Back, _) if self.return_locked(b) => {}
            Take(src @ (Discard | Source::EnemyDiscard), f, to, n, true)
                if !self.international_rules() =>
            {
                self.choose_command(FirstDiscardPick(src, f, to, n))
            }
            _ => self.choose_command(plan),
        }
    }
    pub(in crate::game) fn supply_pool(&self, source: Source) -> &[Id] {
        let a = self.current();
        let p = &self.seats[a];
        match source {
            Source::Deck => &p.deck,
            Source::Top(n) => &p.deck[p.deck.len().saturating_sub(n)..],
            Source::Discard => &p.discard,
            Source::Hand => &p.hand,
            Source::EnemyDiscard => &self.seats[1 - a].discard,
        }
    }
    pub(in crate::game) fn command_payments(
        &self,
        enemy: bool,
        filter: Filter,
        n: usize,
    ) -> Vec<Vec<usize>> {
        let owner = self.current() ^ usize::from(enemy);
        let u = &self.seats[owner].field[0];
        let holder = self.holder(owner, u);
        let cards = &self.catalog.cards;
        let options: Vec<_> = u
            .energy
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                let ok = match filter {
                    Filter::Typed(ty) => {
                        special::typed_card_units(cards, &u.energy, id, holder, ty) > 0
                    }
                    _ => filter.accepts(&cards[id]),
                };
                ok.then_some((i, id))
            })
            .collect();
        if options.is_empty() {
            return vec![];
        }
        let pool: Vec<_> = options.iter().map(|p| p.1).collect();
        let available = special::total_units(cards, &pool, holder);
        special::payments(cards, &pool, n.min(available), holder)
            .into_iter()
            .map(|payment| payment.into_iter().map(|i| options[i].0).collect())
            .collect()
    }
    pub(super) fn resource_choices(
        &self,
        cmd: Command,
        add: &mut impl FnMut(usize, usize),
    ) -> bool {
        use Destination::*;
        let a = self.current();
        let cards = &self.catalog.cards;
        match cmd {
            Take(src, f, to, _, optional) => {
                if src == Source::Discard && to == Hand && self.recovery_locked(a) {
                    return false;
                }
                let owner = if src == Source::EnemyDiscard {
                    1 - a
                } else {
                    a
                };
                let p = &self.seats[owner];
                for id in self
                    .supply_pool(src)
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                {
                    let card = &cards[id];
                    if !f.accepts(card) {
                        continue;
                    }
                    match to {
                        Hand | Secret | Deck | HandPivot => {
                            add(0, id);
                            continue;
                        }
                        Bench | CallAndMove => {
                            if p.field.len() < self.capacity(owner) && self.can_enter_normally(card)
                            {
                                add(0, id)
                            }
                            continue;
                        }
                        _ => {}
                    }
                    for (i, u) in p.field.iter().enumerate() {
                        let mon = &cards[u.top()];
                        let ok = match to {
                            Active | HealActive | PoisonSelf => i == 0,
                            Rear | OneRear | HealRear => i > 0,
                            Field | One => true,
                            Future => mon.stats().future,
                            Lightning => self.of_type(owner, i, Element::Lightning),
                            GrassRear => i > 0 && self.of_type(owner, i, Element::Grass),
                            Tera => mon.stats().tera,
                            Dragon => mon.stats().element == Element::Dragon,
                            Fixed(slot) => i == slot,
                            OneBasic => mon.basic(),
                            Different(mask) => i > 0 && mask & (1 << i) == 0,
                            Houndour(mask) => {
                                i > 0
                                    && mask & (1 << i) == 0
                                    && matches!(mon.name.as_str(), "戴鲁比" | "Houndour")
                            }
                            Evolve(mask) | EvolveBench(mask) | EvolveDark(mask) => {
                                mask & (1 << i) == 0
                                    && (!matches!(to, EvolveBench(_)) || i > 0)
                                    && (!matches!(to, EvolveDark(_))
                                        || mon.stats().element == Element::Darkness)
                                    && card.stats().evolves_from.as_ref() == Some(&mon.name)
                            }
                            _ => unreachable!(),
                        };
                        if ok
                            && self.holder(owner, u).allows(card)
                            && self.can_enter_normally(card)
                            && !(src == Source::EnemyDiscard && self.stopped(owner, i))
                            && !(src == Source::Hand
                                && (u.status.no_attach_until == self.turn
                                    || p.locks.venue_special == self.turn
                                        && matches!(card.kind, Kind::Special(_))))
                        {
                            add(i, id)
                        }
                    }
                }
                // The deck and discard exceptions to "up to" require at
                // least one card for an unrestricted search. A typed search
                // in a private deck can still fail even if a match exists.
                optional && !(f == Filter::Any && matches!(src, Source::Deck | Source::Discard))
            }
            Pay(enemy, f, n, follow, optional) => {
                let owner = a ^ usize::from(enemy);
                let p = &self.seats[owner];
                for (index, indices) in self.command_payments(enemy, f, n).iter().enumerate() {
                    if follow == Follow::Paralyze && optional {
                        let u = &p.field[0];
                        let supply: usize = indices
                            .iter()
                            .map(|&i| special::units(cards, u.energy[i], self.holder(owner, u)))
                            .sum();
                        if supply < n {
                            continue;
                        }
                    }
                    if matches!(follow, Follow::Move | Follow::MoveOne | Follow::MoveTo(_)) {
                        for (slot, u) in p.field.iter().enumerate().skip(1) {
                            if matches!(follow,Follow::MoveTo(x) if x!=slot)
                                || (enemy && self.stopped(owner, slot))
                            {
                                continue;
                            }
                            if indices.iter().all(|&j| {
                                self.holder(owner, u).allows(&cards[p.field[0].energy[j]])
                            }) {
                                add(slot, index)
                            }
                        }
                    } else {
                        add(0, index)
                    }
                }
                optional
            }
            HandFuel(_) => {
                for (i, &id) in self.seats[a].hand.iter().enumerate() {
                    if Filter::Energy.accepts(&cards[id]) {
                        add(0, i)
                    }
                }
                true
            }
            _ => unreachable!(),
        }
    }
    pub(super) fn resource_finish(&mut self, cmd: Command, choice: Option<(usize, usize)>) {
        use Destination::*;
        let a = self.current();
        let b = 1 - a;
        let cards = &self.catalog.cards;
        match cmd {
            Take(src, mut f, mut to, n, optional) => {
                let owner = if src == Source::EnemyDiscard { b } else { a };
                if let Some((slot, id)) = choice {
                    if src == Source::Hand {
                        let i = self.seats[owner]
                            .hand
                            .iter()
                            .position(|&x| x == id)
                            .unwrap();
                        self.attach_from_hand(i, slot);
                        if to == HealRear {
                            self.recover(owner, slot, u16::MAX)
                        }
                        if to == HealActive {
                            self.recover(owner, slot, 60)
                        }
                        self.cleanse();
                        if n > 1 {
                            self.choose_command(Take(src, f, to, n - 1, optional))
                        } else if let Some(Pending::PsychicEnergy(n)) = self.pending {
                            self.pending = Some(Pending::Process(Execute(PsychicAttachment(n))))
                        }
                        return;
                    }
                    let preserve_poison = self.has_link(1 - owner, Link::PoisonSac);
                    let p = &mut self.seats[owner];
                    let pool = match src {
                        Source::Deck | Source::Top(_) => &mut p.deck,
                        Source::Hand => &mut p.hand,
                        Source::Discard | Source::EnemyDiscard => &mut p.discard,
                    };
                    pool.remove(pool.iter().rposition(|&x| x == id).unwrap());
                    match to {
                        Secret | HandPivot => p.hand.push(id),
                        Hand => {
                            p.public_picks.push(id);
                            p.hand.push(id)
                        }
                        Deck => {
                            p.revealed_returns.push(id);
                            p.deck.push(id)
                        }
                        Bench | CallAndMove => {
                            p.field.push(Unit::new(id, self.turn));
                            if to == CallAndMove {
                                let i = p.field.len() - 1;
                                p.deck.shuffle(&mut self.rng);
                                return self.choose_command(Pay(
                                    false,
                                    Filter::Energy,
                                    1,
                                    Follow::MoveTo(i),
                                    false,
                                ));
                            }
                        }
                        Evolve(mask) | EvolveBench(mask) | EvolveDark(mask) => {
                            let u = &mut p.field[slot];
                            u.stack.push(id);
                            u.entered = self.turn;
                            u.status.on_evolution(preserve_poison);
                            u.used = false;
                            let mask = mask | (1 << slot);
                            to = match to {
                                EvolveBench(_) => EvolveBench(mask),
                                EvolveDark(_) => EvolveDark(mask),
                                _ => Evolve(mask),
                            };
                        }
                        _ => {
                            let u = &mut p.field[slot];
                            u.energy.push(id);
                            match to {
                                One | OneRear | OneBasic => to = Fixed(slot),
                                Different(mask) => to = Different(mask | (1 << slot)),
                                Houndour(mask) => to = Houndour(mask | (1 << slot)),

                                PoisonSelf => u.status.apply(Condition::Poisoned),
                                _ => {}
                            }
                        }
                    }
                    self.cleanse();
                    if n > 1 {
                        if f == Filter::Any && matches!(src, Source::Deck | Source::Discard) {
                            f = Filter::Additional;
                        }
                        if let Filter::Paired(g, l) = f {
                            f = if cards[id].energy() == Element::Grass {
                                Filter::Paired(g - 1, l)
                            } else {
                                Filter::Paired(g, l - 1)
                            };
                        }
                        if let Filter::Distinct(mask) = f {
                            f = Filter::Distinct(mask | (1 << cards[id].energy() as u16))
                        }
                        let next = match src {
                            Source::Top(left) => Source::Top(left - 1),
                            _ => src,
                        };
                        return self.choose_command(Take(next, f, to, n - 1, optional));
                    }
                }
                if matches!(src, Source::Top(_) | Source::Deck) || to == Deck {
                    self.seats[owner].deck.shuffle(&mut self.rng)
                }
                if to == HandPivot {
                    self.technique(Pivot(true), 0, 0, false)
                }
            }
            Pay(enemy, f, n, follow, optional) => {
                let owner = a ^ usize::from(enemy);
                if let Some((slot, index)) = choice {
                    let indices = self.command_payments(enemy, f, n).swap_remove(index);
                    let fire = !enemy && self.of_type(a, 0, Element::Fire);
                    let p = &mut self.seats[owner];
                    for i in indices.into_iter().rev() {
                        match follow {
                            Follow::Move | Follow::MoveTo(_) | Follow::MoveOne => {
                                let id = p.field[0].energy.remove(i);
                                p.field[slot].energy.push(id)
                            }
                            Follow::Back => p.hand.push(p.field[0].energy.remove(i)),
                            Follow::Shuffle => p.deck.push(p.field[0].energy.remove(i)),
                            _ if enemy => p.discard.push(p.field[0].energy.remove(i)),
                            _ => p.pay_attack_energy(cards, 0, i, fire),
                        }
                    }
                    if follow == Follow::Shuffle {
                        p.deck.shuffle(&mut self.rng)
                    }
                    if follow == Follow::Move
                        && n == 1
                        && !enemy
                        && !optional
                        && f == Filter::Any
                        && !p.field[0].energy.is_empty()
                    {
                        return self.choose_command(cmd);
                    }
                } else if optional {
                    return;
                }
                match follow {
                    Follow::Aim(d, k) => {
                        self.choose_command(Strike(Area::Any, Hit::Damage(d), k, 0))
                    }
                    Follow::Arc(d) => {
                        self.choose_command(Strike(Area::Bench, Hit::Damage(d), 1, 0))
                    }
                    Follow::ArcEx => {
                        self.choose_command(Strike(Area::BenchEx, Hit::Damage(210), 1, 0))
                    }
                    Follow::Reduce => {
                        let s = &mut self.seats[a].field[0].status;
                        s.reduce_until = self.turn + 1;
                        s.reduction = 100;
                    }
                    Follow::Freeze => self.technique(Freeze(false), 0, 0, false),
                    Follow::Pivot => self.technique(Pivot(false), 0, 0, false),
                    Follow::Heal => self.technique(Recover(Target::Bench, u16::MAX), 0, 0, false),
                    Follow::ShuffleFoe if !self.stopped(b, 0) => {
                        self.seats[b].field[0].status.exit = Some(Exit::Deck)
                    }
                    Follow::Prize => self.attack_prizes(1, false),
                    Follow::Lock => self.seats[b].item_lock = self.turn + 1,
                    Follow::Paralyze if !self.stopped(b, 0) => {
                        self.seats[b].field[0].status.apply(Condition::Paralyzed)
                    }
                    Follow::Doom if !self.stopped(b, 0) => {
                        self.seats[b].field[0].status.delayed = Some((u16::MAX, self.turn + 1))
                    }
                    _ => {}
                }
            }
            HandFuel(mut n) => {
                if let Some((_, i)) = choice {
                    let p = &mut self.seats[a];
                    p.discard.push(p.hand.remove(i));
                    n += 1;
                    if n < 3 {
                        return self.choose_command(HandFuel(n));
                    }
                }
                if n > 0 {
                    self.defer(Pending::Snipe(60 * n as u16))
                }
            }
            _ => unreachable!(),
        }
    }
}
