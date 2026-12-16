//! Start one checkup, finish all effects, then check knockouts once.
//! A status check is indivisible. Each card's separate trigger can be ordered.
use super::*;
use CheckEffect::*;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckEffect {
    Conditions,
    Frost {
        source: usize,
        slot: usize,
        targets: [u16; 2],
    },
    SandStream {
        target: usize,
        slots: u16,
    },
    ForestMiasma {
        target: usize,
    },
    Blessing {
        target: usize,
        slot: usize,
    },
}

struct Checkup {
    poison: u16,
    burn: u16,
    double_sleep: bool,
    heal_on_sleep: bool,
}

impl Game<'_> {
    fn conditions(&mut self) {
        let current = self.current();
        let checkup: [Checkup; 2] = std::array::from_fn(|a| {
            let our = self.link(a, 0);
            let foe = self.link(1 - a, 0);
            Checkup {
                poison: 50 * u16::from(foe == Some(Link::ToxicSubjugation)),
                burn: 30 * self.link_count(1 - a, Link::MagmaSurge) as u16,
                double_sleep: our == Some(Link::DoubleSleep),
                heal_on_sleep: our == Some(Link::RollOver) && self.can_heal(a, 0),
            }
        });
        self.coins.forced = false;
        let jungle = [0, 1].map(|a| self.venue_for(a) == Some(Stadium::Jungle));

        // Simultaneous checks use one RNG stream in turn-relative order.
        // Swapping numeric seats must not transfer one player's flips to the other.
        for i in [current, 1 - current] {
            let u = &mut self.seats[i].field[0];
            let more_poison =
                jungle[i] && self.catalog.cards[u.top()].stats().element != Element::Darkness;
            let s = &mut u.status;
            if s.poisoned {
                u.damage += checkup[i].poison + s.poison_extra + if more_poison { 30 } else { 10 }
            }
        }
        for i in [current, 1 - current] {
            let u = &mut self.seats[i].field[0];
            let s = &mut u.status;
            if s.burned {
                u.damage += 20 + checkup[i].burn;
                s.burned = !flip_coin(&mut self.rng, &mut self.coins, false)
            }
        }
        for i in [current, 1 - current] {
            let u = &mut self.seats[i].field[0];
            let s = &mut u.status;
            if s.special == Some(Condition::Asleep) {
                let mut sleep = *s;
                sleep.deep_sleep |= checkup[i].double_sleep;
                if sleep.wakes(&mut self.rng, &mut self.coins) {
                    s.special = None
                } else if checkup[i].heal_on_sleep {
                    u.heal(u16::MAX, self.turn)
                }
            }
        }
        let s = &mut self.seats[current].field[0].status;
        if s.special == Some(Condition::Paralyzed) {
            s.special = None;
        }
    }
    // Restrict targets for the mainland rule, where each owner orders effects
    // on their own Pokémon. With no restriction a source resolves for both seats.
    fn checkup_queue(&self, only: Option<usize>) -> Vec<CheckEffect> {
        let mut tasks = vec![];
        let mut own = [0u16; 2];
        let mut enemy = [0u16; 2];
        let mut sources = vec![];
        let mut healing = vec![];
        let mut status = false;
        for a in 0..2 {
            let applies = only.is_none_or(|seat| seat == a);
            let s = &self.seats[a].field[0].status;
            status |= applies
                && (s.poisoned
                    || s.burned
                    || s.special == Some(Condition::Asleep)
                    || (s.special == Some(Condition::Paralyzed) && a == self.current()));
            for slot in 0..self.seats[a].field.len() {
                match self.power(a, slot) {
                    Some(Power::Frost) => sources.push((a, slot)),
                    Some(_) if applies => {
                        own[a] |= 1 << slot;
                        if self.ability_counter_target(a, slot) {
                            enemy[a] |= 1 << slot;
                        }
                    }
                    _ => {}
                }
                if applies && self.link(a, slot) == Some(Link::Blessing) {
                    healing.push(Blessing { target: a, slot });
                }
            }
        }
        for (source, slot) in sources {
            let targets = [0, 1].map(|a| if a == source { own[a] } else { enemy[a] });
            if targets != [0, 0] {
                tasks.push(Frost {
                    source,
                    slot,
                    targets,
                });
            }
        }
        for target in 0..2 {
            if only.is_some_and(|seat| seat != target) {
                continue;
            }
            match self.link(1 - target, 0) {
                Some(Link::SandStream) => {
                    let mut slots = 0;
                    for (i, u) in self.seats[target].field.iter().enumerate() {
                        if self.ability_counter_target(target, i)
                            && self.catalog.cards[u.top()].field_basic()
                        {
                            slots |= 1 << i;
                        }
                    }
                    if slots != 0 {
                        tasks.push(SandStream { target, slots });
                    }
                }
                Some(Link::ForestMiasma) if self.ability_target(target, 0) => {
                    tasks.push(ForestMiasma { target })
                }
                _ => {}
            }
        }
        if status {
            tasks.push(Conditions);
        }
        tasks.extend(healing);
        tasks
    }

    fn check_effect(&mut self, e: CheckEffect) {
        match e {
            Conditions => self.conditions(),
            SandStream { target, slots } => {
                for (i, u) in self.seats[target].field.iter_mut().enumerate() {
                    if slots & (1 << i) != 0 {
                        u.damage += 20;
                    }
                }
            }
            Frost { targets, .. } => {
                for (p, mask) in self.seats.iter_mut().zip(targets) {
                    for (i, u) in p.field.iter_mut().enumerate() {
                        if mask & (1 << i) != 0 {
                            u.damage += 10;
                        }
                    }
                }
            }
            ForestMiasma { target } => self.seats[target].field[0].damage += 10,
            Blessing { target, .. } => self.heal_team(target, 20),
        }
    }

    // In a mainland duel, each side orders effects on its own Pokémon.
    // Commit both orders before changing any counters, and execute the shared
    // status check once so the two players never roll different status coins.
    fn order_own_checkup(&mut self, a: usize) {
        let effects = self.checkup_queue(Some(a));
        let p = self.player.as_mut().unwrap();
        if effects.len() > 1 {
            p.effects = effects;
            self.actor = a;
            return self.defer(Pending::CheckOrder);
        }
        p.orders[a] = effects;
        self.complete_own_checkup(a);
    }

    fn complete_own_checkup(&mut self, a: usize) {
        let first = self.current();
        if a == first {
            return self.order_own_checkup(1 - first);
        }
        let mut orders = std::mem::take(&mut self.player.as_mut().unwrap().orders);
        let mut status = false;
        for seat in [first, 1 - first] {
            let order = &mut orders[seat];
            let before = order
                .iter()
                .position(|e| *e == Conditions)
                .unwrap_or(order.len());
            for effect in order.drain(..before) {
                self.check_effect(effect);
            }
            status |= !order.is_empty();
        }
        if status {
            self.conditions();
        }
        for seat in [first, 1 - first] {
            for effect in orders[seat].iter().skip(1) {
                self.check_effect(*effect);
            }
        }
        self.finish_checkup();
    }

    pub(super) fn start_checkup(&mut self) {
        if self
            .player
            .as_ref()
            .is_some_and(|p| p.both && !p.international)
        {
            return self.order_own_checkup(self.current());
        }
        let chooser = self
            .player
            .as_ref()
            .filter(|p| p.both || !p.international || p.seat != self.current());
        let only = chooser.filter(|p| !p.international).map(|p| p.seat);
        let effects = self.checkup_queue(only);
        let interactive = chooser.map(|p| if p.both { 1 - self.current() } else { p.seat });
        if let Some(seat) = only {
            let other = self.checkup_queue(Some(1 - seat));
            for effect in other {
                match effect {
                    // Finish the bot's healing after the shared status check.
                    Blessing { .. } => self.player.as_mut().unwrap().after_check.push(effect),
                    Conditions if effects.contains(&Conditions) => {}
                    _ => self.check_effect(effect),
                }
            }
        }
        if let Some(seat) = interactive {
            if effects.len() > 1 {
                self.actor = seat;
                self.player.as_mut().unwrap().effects = effects;
                return self.defer(Pending::CheckOrder);
            }
        }
        for e in effects {
            self.check_effect(e);
        }
        self.finish_checkup();
    }

    pub(super) fn check_effects(&self) -> Vec<CheckEffect> {
        if self.pending == Some(Pending::CheckOrder) {
            self.player.as_ref().unwrap().effects.clone()
        } else {
            Vec::new()
        }
    }
    pub(super) fn choose_check_effect(&mut self, index: usize) {
        let player = self.player.as_mut().unwrap();
        let effect = player.effects.remove(index);
        if player.both && !player.international {
            let a = self.actor;
            player.orders[a].push(effect);
            if player.effects.len() > 1 {
                return self.defer(Pending::CheckOrder);
            }
            player.orders[a].append(&mut player.effects);
            return self.complete_own_checkup(a);
        }
        self.check_effect(effect);
        if self.player.as_ref().unwrap().effects.len() > 1 {
            return self.defer(Pending::CheckOrder);
        }
        if let Some(last) = self.player.as_mut().unwrap().effects.pop() {
            self.check_effect(last);
        }
        self.finish_checkup();
    }
    fn finish_checkup(&mut self) {
        if let Some(player) = self.player.as_mut() {
            for e in std::mem::take(&mut player.after_check) {
                self.check_effect(e);
            }
        }
        self.actor = self.current();
        self.resolve_knockouts();
        self.advance();
    }
}
