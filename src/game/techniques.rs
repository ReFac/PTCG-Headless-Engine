//! Composable attack effects with explicit choice ownership. Private card
//! information is made available only after an attack has been committed.
use super::*;
pub mod commands;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Target {
    One,
    Bench,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Technique {
    Execute(commands::Command),
    Switched(u16),
    Wounded(u16),
    Inspect(u16),
    Bait(usize),
    RecoverAndStay(u16),
    Vulnerable(u16),
    Cooldown,
    Pivot(bool),
    ForceSwitch,
    Pull(u16),
    Drain,
    RandomLoss,
    ChosenLoss,
    PoisonPivot,
    Trap(Condition),
    Freeze(bool),
    Hesitate,
    Bypass,
    Deflect,
    BasicWall,
    Grow,
    Fetch(Trainer, usize),
    Salvage(Trainer, usize, bool),
    Mill(bool, usize),
    Return(usize),
    DrainEnergy(usize),
    Disable,
    SelfStatus(Condition),
    DualStatus(Condition, Condition),
    Charge(usize),
    ChargeActive(Option<Element>, usize),
    ShuffleDraw(usize),
    BothDraw(usize),
    DrawTo(usize),
    Spread(usize),
    CoinEnergy(usize),
    Recover(Target, u16),
    HealAll(u16),
    Rest(u16),
    Cure(u16),
    Weaken(u16),
    FriendlySplash(u16),
    FriendlyArc(u16),
    Reflect(u16),
}
use Technique::*;

impl Game<'_> {
    pub(super) fn friendly_damage(&mut self, a: usize, i: usize, n: u16) {
        // The Tera bench rule applies even to the owner's attacks. Defenses
        // referring specifically to an opponent's attacks do not.
        if i == 0
            || !self.catalog.cards[self.seats[a].field[i].top()]
                .stats()
                .tera
        {
            let mut d = n.saturating_sub(self.link_penalty(a));
            if self.link(a, i) == Some(Link::RockArmor) && !self.seats[a].field[i].energy.is_empty()
            {
                d = d.saturating_sub(30);
            }
            let d = self
                .damage_rule(a, i)
                .resolve(d, false, &mut self.rng, &mut self.coins);
            self.seats[a].field[i].damage += d;
            self.seats[a].field[i].record_hit(d, self.turn);
        }
    }
    fn recover(&mut self, a: usize, i: usize, n: u16) {
        if self.can_heal(a, i) {
            let u = &mut self.seats[a].field[i];
            u.heal(n, self.turn);
        }
    }
    pub(super) fn technique(&mut self, t: Technique, damage: u16, index: usize, copy: bool) {
        let a = self.actor;
        let b = 1 - a;
        let turn = self.turn;
        let blocked = self.protected(b, 0) || self.seats[b].field[0].status.shield_until >= turn;
        let cards = &self.catalog.cards;
        match t {
            Execute(c) => self.start_command(c, index, copy),
            Wounded(_) | Switched(_) | Bypass | Return(_) => {} // applied in damage calculation
            Cooldown => {
                let own = &cards[self.seats[a].field[0].top()].stats().attacks;
                let id = if copy {
                    let name = &cards[self.source_for(true)].stats().attacks[index].name;
                    own.iter().position(|m| &m.name == name)
                } else {
                    Some(index)
                };
                if let Some(i) = id {
                    self.seats[a].field[0].status.cooldown = Some((i, turn + 2));
                }
            }
            SelfStatus(c) => self.seats[a].field[0].status.apply(c),
            DualStatus(c, d) if !blocked => {
                let s = &mut self.seats[b].field[0].status;
                s.apply(c);
                s.apply(d);
            }
            Trap(c) if !blocked => {
                let s = &mut self.seats[b].field[0].status;
                s.apply(c);
                s.no_retreat_until = turn + 1;
            }
            Weaken(n) if !blocked => self.seats[b].field[0].status.weakened = Some((n, turn + 1)),
            Freeze(basic)
                if !blocked && (!basic || cards[self.seats[b].field[0].top()].basic()) =>
            {
                self.seats[b].field[0].status.no_attack_until = turn + 1
            }
            Hesitate if !blocked => self.seats[b].field[0].status.hesitate_until = turn + 1,
            Deflect if flip_coin(&mut self.rng, &mut self.coins, false) => {
                self.seats[a].field[0].status.damage_shield_until = turn + 1
            }
            BasicWall => self.seats[a].field[0].status.wall_until = turn + 1,
            Reflect(n) => self.seats[a].field[0].status.counter_stance = Some((n, turn + 1)),
            Vulnerable(n) if !blocked => {
                self.seats[b].field[0].status.vulnerable = Some((n, turn + 2))
            }
            RecoverAndStay(n) => {
                self.recover(a, 0, n);
                let s = &mut self.seats[a].field[0].status;
                s.no_retreat_until = s.no_retreat_until.max(turn + 2);
            }
            Drain => self.recover(a, 0, damage),
            Rest(n) => {
                self.seats[a].field[0].status.apply(Condition::Asleep);
                self.recover(a, 0, n);
            }
            Cure(n) => {
                let s = &mut self.seats[a].field[0].status;
                s.burned = false;
                s.poisoned = false;
                s.special = None;
                self.recover(a, 0, n);
            }
            HealAll(n) => {
                for i in 0..self.seats[a].field.len() {
                    self.recover(a, i, n)
                }
            }
            BothDraw(n) => {
                for p in &mut self.seats {
                    p.draw(n)
                }
            }
            ShuffleDraw(n) => {
                let p = &mut self.seats[a];
                p.deck.append(&mut p.hand);
                p.deck.shuffle(&mut self.rng);
                p.draw(n);
            }
            DrawTo(n) => {
                let p = &mut self.seats[a];
                p.draw(n.saturating_sub(p.hand.len()));
            }
            Mill(own, n) => self.mill_top(if own { a } else { b }, n),
            RandomLoss if !self.seats[b].hand.is_empty() => {
                let p = &mut self.seats[b];
                let i = self.rng.gen_range(0..p.hand.len());
                p.discard.push(p.hand.remove(i));
            }
            ChosenLoss if !self.seats[b].hand.is_empty() => {
                self.actor = b;
                self.defer(Pending::Process(t));
            }
            FriendlySplash(n) => {
                for i in 1..self.seats[a].field.len() {
                    self.friendly_damage(a, i, n)
                }
            }
            PoisonPivot | Pivot(_) | FriendlyArc(_) => {
                if t == PoisonPivot && !blocked {
                    let s = &mut self.seats[b].field[0].status;
                    s.apply(Condition::Poisoned);
                    s.apply(Condition::Confused);
                }
                if self.seats[a].field.len() > 1 {
                    self.defer(Pending::Process(t))
                }
            }
            ForceSwitch if !blocked && self.seats[b].field.len() > 1 => {
                self.actor = b;
                self.defer(Pending::Process(t));
            }
            Pull(_) if self.seats[b].field.len() > 1 => self.defer(Pending::Process(t)),
            CoinEnergy(n) if !blocked => {
                let heads = (0..n)
                    .filter(|_| flip_coin(&mut self.rng, &mut self.coins, false))
                    .count();
                if heads > 0 && !self.seats[b].field[0].energy.is_empty() {
                    self.defer(Pending::Process(DrainEnergy(heads)));
                }
            }
            DrainEnergy(_) | Disable if !blocked => self.defer(Pending::Process(t)),
            Fetch(filter, n) if !self.seats[a].deck.is_empty() => {
                self.attack_search = true;
                self.search_for(filter, n)
            }
            Grow | Charge(_) | ChargeActive(..) if !self.seats[a].deck.is_empty() => {
                self.defer(Pending::Process(t))
            }
            Inspect(_) | Bait(_) | Spread(_) | Recover(..) | Salvage(..) => {
                self.defer(Pending::Process(t))
            }
            _ => {}
        }
        self.cleanse();
    }

    pub(super) fn opposing_payments(&self, n: usize) -> Vec<Vec<usize>> {
        let u = &self.seats[1 - self.actor].field[0];
        let cards = &self.catalog.cards;
        let stage = self.holder(1 - self.actor, u);
        let total = special::total_units(cards, &u.energy, stage);
        if total == 0 {
            return vec![];
        }
        special::payments(cards, &u.energy, n.min(total), stage)
    }

    pub(super) fn technique_choices(&self, t: Technique) -> Vec<Action> {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        match t {
            Execute(c) => return self.command_choices(c),
            Inspect(_) => add(0, 0),
            Bait(_) => {
                // Card IDs rather than hand offsets keep the hand order private.
                if q.field.len() < self.capacity(1 - a) {
                    let ids: std::collections::BTreeSet<_> = q
                        .hand
                        .iter()
                        .copied()
                        .filter(|&id| cards[id].basic())
                        .collect();
                    for id in ids {
                        add(0, id)
                    }
                }
            }
            Pivot(_) | PoisonPivot | ForceSwitch | FriendlyArc(_) => {
                for i in 1..p.field.len() {
                    add(i, 0)
                }
            }
            ChosenLoss => {
                for (i, &id) in p.hand.iter().enumerate() {
                    if !p.hand[..i].contains(&id) {
                        add(0, i)
                    }
                }
            }
            Recover(target, _) => {
                for (i, u) in p.field.iter().enumerate() {
                    if (target == Target::One || i > 0) && u.damage > 0 && self.can_heal(a, i) {
                        add(i, 0)
                    }
                }
            }
            Spread(_) | Pull(_) => {
                for (i, u) in q.field.iter().enumerate() {
                    if (i != 0 || matches!(t, Spread(_)))
                        && !self.counter_protected(1 - a, i)
                        && u.status.shield_until < self.turn
                    {
                        add(i, 0)
                    }
                }
            }
            Disable => {
                for i in 0..cards[q.field[0].top()].stats().attacks.len() {
                    add(0, i)
                }
            }
            DrainEnergy(n) => {
                for i in 0..self.opposing_payments(n).len() {
                    add(0, i)
                }
            }
            Grow | Charge(_) | ChargeActive(..) => {
                let ids: std::collections::BTreeSet<_> = p.deck.iter().copied().collect();
                for id in ids {
                    match &cards[id].kind {
                        Kind::Energy(e) if matches!(t,ChargeActive(filter,_) if filter.is_none_or(|v|v==*e)) => {
                            add(0, id)
                        }
                        Kind::Energy(_) if matches!(t, Charge(_)) => {
                            for i in 0..p.field.len() {
                                add(i, id)
                            }
                        }
                        Kind::Pokemon(s)
                            if t == Grow
                                && self.can_enter_normally(&cards[id])
                                && s.evolves_from.as_ref()
                                    == Some(&cards[p.field[0].top()].name) =>
                        {
                            add(0, id)
                        }
                        _ => {}
                    }
                }
            }
            Salvage(f, _, _) => {
                if self.recovery_locked(a) {
                    return vec![Action::Skip];
                }
                for (i, &id) in p.discard.iter().enumerate() {
                    if !p.discard[..i].contains(&id)
                        && f.accepts(&cards[id])
                        && !matches!(cards[id].kind, Kind::Stadium(Stadium::Neutral))
                    {
                        add(0, i)
                    }
                }
            }
            _ => unreachable!("immediate effects do not require decisions"),
        }
        if out.is_empty()
            || matches!(
                t,
                Pivot(true) | Grow | Charge(_) | ChargeActive(..) | Salvage(_, _, true) | Bait(_)
            )
        {
            out.push(Action::Skip)
        }
        out
    }

    pub(super) fn resolve_technique(&mut self, t: Technique, choice: Option<(usize, usize)>) {
        let a = self.actor;
        if let Execute(c) = t {
            return self.finish_command(c, choice);
        }
        let preserve = self.has_link(1 - a, Link::PoisonSac);
        if let Some((slot, index)) = choice {
            let p = &mut self.seats[a];
            match t {
                Inspect(_) => {}
                Bait(remaining) => {
                    let q = &mut self.seats[1 - a];
                    let i = q.hand.iter().position(|&id| id == index).unwrap();
                    let id = q.hand.remove(i);
                    // Placed by the opponent's attack. This is not a play
                    // from the owner's hand during the owner's turn.
                    q.field.push(Unit::new(id, self.turn));
                    if remaining > 1 && self.seats[1 - a].field.len() < self.capacity(1 - a) {
                        self.cleanse();
                        return self.defer(Pending::Process(Bait(remaining - 1)));
                    }
                }
                Pivot(_) | PoisonPivot | ForceSwitch => self.post_switch = Some((a, slot)),
                ChosenLoss => p.discard.push(p.hand.remove(index)),
                FriendlyArc(n) => self.friendly_damage(a, slot, n),
                Recover(_, n) => self.recover(a, slot, n),
                Pull(n) => {
                    self.seats[1 - a].switch(slot);
                    self.cleanse();
                    if n > 0 {
                        self.defer(Pending::Snipe(n));
                        return self.resolve_choice(Some((0, 0)));
                    }
                }
                Spread(n) => {
                    self.seats[1 - a].field[slot].damage += 10;
                    if n > 1 {
                        return self.defer(Pending::Process(Spread(n - 1)));
                    }
                }
                Disable => {
                    self.seats[1 - a].field[0].status.disabled = Some((index, self.turn + 1))
                }
                DrainEnergy(n) => {
                    let payments = self.opposing_payments(n);
                    self.seats[1 - a].discard_energy(0, &payments[index]);
                }
                Grow | Charge(_) | ChargeActive(..) => {
                    let i = p.deck.iter().position(|&x| x == index).unwrap();
                    let id = p.deck.remove(i);
                    let u = &mut p.field[slot];
                    if let ChargeActive(filter, n) = t {
                        u.energy.push(id);
                        if n > 1 && !p.deck.is_empty() {
                            return self.defer(Pending::Process(ChargeActive(filter, n - 1)));
                        }
                    } else if let Charge(n) = t {
                        u.energy.push(id);
                        if n > 1 && !p.deck.is_empty() {
                            return self.defer(Pending::Process(Charge(n - 1)));
                        }
                    } else {
                        u.stack.push(id);
                        u.entered = self.turn;
                        u.status.on_evolution(preserve);
                        u.used = false;
                    }
                }
                Salvage(filter, n, optional) => {
                    let id = p.discard.remove(index);
                    p.public_picks.push(id);
                    p.hand.push(id);
                    if n > 1 {
                        return self.defer(Pending::Process(Salvage(filter, n - 1, optional)));
                    }
                }
                _ => unreachable!("unexpected decision for immediate effect"),
            }
        }
        if matches!(t, Grow | Charge(_) | ChargeActive(..)) {
            self.seats[a].deck.shuffle(&mut self.rng)
        }
        self.actor = self.current();
        self.cleanse();
        self.finish_turn();
    }
}
