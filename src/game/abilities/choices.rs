//! Trigger and search decisions. An optional hand/deck inspection has an
//! initial accept/decline stage. The actor only sees that zone after accepting.
use crate::game::*;
use Link::*;

fn supporter(c: &Card) -> bool {
    matches!(c.kind,Kind::Trainer(t) if t.supporter())
}

fn is_exact_search(link: Link) -> bool {
    matches!(
        link,
        Electrogenesis
            | RisingSun
            | JourneyBond
            | RocketCall
            | ShiveryChill
            | ExplosiveEnergy
            | Flock
            | CarryIn
    )
}

// Low bits keep the original source slot or acceptance stage. Subsequent
// choices can take a different printing without resetting the search limit.
const SEARCH_STEP: usize = 16;

fn remaining_picks(link: Link, n: usize) -> usize {
    match link {
        Flock => 3 - n / SEARCH_STEP,
        RisingSun | ShiveryChill => 2 - n / SEARCH_STEP,
        _ => 1,
    }
}

fn multi_pick_target(link: Link, c: &Card) -> bool {
    match link {
        RisingSun => matches!(c.kind, Kind::Energy(Element::Metal)),
        ShiveryChill => matches!(c.kind, Kind::Energy(Element::Water)),
        Flock => matches!(c.name.as_str(), "缠红鹤" | "Flamigo"),
        _ => false,
    }
}

impl Game<'_> {
    pub(in crate::game) fn extra_trigger(
        &mut self,
        link: Link,
        slot: usize,
        evolved: bool,
    ) -> bool {
        let a = self.actor;
        if evolved && link == Tantrum {
            self.mill_top(a, 5);
            return false;
        }
        if !matches!(
            (evolved, link),
            (
                false,
                SnowBurial | SuddenShearing | ExpertHealing | MoonLore | Flock | CarryIn
            ) | (
                true,
                SuctionDraw
                    | Bite
                    | BitingSpree
                    | Glitter
                    | ReturnSupporter
                    | Pillage
                    | Spiky
                    | InvitingWink
                    | GreedyOrder
                    | EntryChoice
                    | TimeToChow
                    | WaftingHeal
                    | Messenger
                    | Stance
                    | AlloyBuild
            )
        ) {
            return false;
        }
        let n = if matches!(link, Spiky | MoonLore | Stance) {
            slot
        } else {
            0
        };
        if self
            .extra_link_choices(link, n)
            .iter()
            .any(|c| matches!(c, Action::Resolve { .. }))
        {
            self.defer(Pending::Ability(link, n));
            true
        } else {
            false
        }
    }

    // n carries either stage, source slot or remaining number of attachments,
    // depending on the corresponding Link. A committed search uses card IDs
    // and copy counts only, never physical deck offsets.
    pub(in crate::game) fn extra_link_choices(&self, link: Link, n: usize) -> Vec<Action> {
        let a = self.actor;
        let cards = &self.catalog.cards;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let mut out = Vec::new();
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        let mut optional = true;
        let status = p.field[0].status;
        match link {
            SnowBurial if self.stadium.is_some() => add(0, 0),
            SuctionDraw | EntryChoice if !p.deck.is_empty() => add(0, 0),
            SuddenShearing if !q.deck.is_empty() => add(0, 0),
            Stance => add(n, 0),
            TemptingLure | Glitter => {
                optional = link == Glitter;
                for (i, u) in q.field.iter().enumerate().skip(1) {
                    if self.ability_switch(1 - a, i)
                        && (link != Glitter || self.hp(1 - a, i).saturating_sub(u.damage) <= 90)
                    {
                        add(i, 0)
                    }
                }
            }
            Slime => {
                optional = false;
                for i in 0..3 {
                    add(0, i)
                }
            }
            Bite => {
                for i in 0..q.field.len() {
                    if self.ability_counter_target(1 - a, i) {
                        add(i, 0)
                    }
                }
            }
            BitingSpree => {
                for x in 0..q.field.len() {
                    for y in x + 1..q.field.len() {
                        if self.ability_counter_target(1 - a, x)
                            && self.ability_counter_target(1 - a, y)
                        {
                            add(x, y)
                        }
                    }
                }
            }
            ReturnSupporter => {
                for (i, &id) in q.discard.iter().enumerate() {
                    if supporter(&cards[id]) && !q.discard[..i].contains(&id) {
                        add(0, i)
                    }
                }
            }
            Messenger => {
                if !p.deck.is_empty() {
                    add(0, 0)
                }
                for (i, &id) in p.discard.iter().enumerate() {
                    if !self.recovery_locked(a)
                        && supporter(&cards[id])
                        && !p.discard[..i].contains(&id)
                    {
                        add(1, i)
                    }
                }
            }
            ExpertHealing => {
                if status.special.is_some() {
                    add(0, 0)
                }
                if status.poisoned {
                    add(0, 1)
                }
                if status.burned {
                    add(0, 2)
                }
                if status.special.is_none()
                    && !status.burned
                    && !status.poisoned
                    && p.field[0].damage > 0
                    && self.can_heal(a, 0)
                {
                    add(0, 3)
                }
            }
            Spiky | MoonLore | GreedyOrder => {
                let zone = if link == MoonLore {
                    &p.hand
                } else {
                    &p.discard
                };
                let copies = zone
                    .iter()
                    .filter(|_| link != GreedyOrder || !self.recovery_locked(a))
                    .filter(|&&id| self.trigger_card(link, id))
                    .count()
                    .min(2);
                if link != MoonLore || p.field[n].status.no_attach_until != self.turn {
                    for count in 1..=copies {
                        add(n, count)
                    }
                }
            }
            TimeToChow | WaftingHeal => {
                if (0..p.field.len()).any(|i| self.chow_target(link, a, i)) {
                    add(0, 0)
                }
            }
            Flock | CarryIn if n == 0 => {
                if !p.deck.is_empty() {
                    add(0, 0)
                }
            }
            Electrogenesis | RisingSun | JourneyBond | RocketCall | ShiveryChill
            | ExplosiveEnergy | Flock | CarryIn => {
                let mut ids = std::collections::BTreeMap::<Id, usize>::new();
                for &id in &p.deck {
                    let c = &cards[id];
                    let valid = match link {
                        Electrogenesis => matches!(c.kind, Kind::Energy(Element::Lightning)),
                        RisingSun | ShiveryChill | Flock => multi_pick_target(link, c),
                        ExplosiveEnergy => matches!(c.kind, Kind::Energy(Element::Grass)),
                        JourneyBond => matches!(
                            c.name.as_str(),
                            "阿响的冒险" | "Ethan's Adventure" | "Ethan’s Adventure"
                        ),
                        RocketCall => matches!(
                            c.name.as_str(),
                            "坂木的领导力" | "Giovanni's Leadership" | "Giovanni’s Leadership"
                        ),
                        CarryIn => matches!(c.kind, Kind::Tool(_)),
                        _ => unreachable!(),
                    };
                    if valid {
                        *ids.entry(id).or_default() += 1
                    }
                }
                for (id, count) in ids {
                    if link == ExplosiveEnergy {
                        for (i, u) in p.field.iter().enumerate() {
                            if u.damage != u16::MAX {
                                add(i, id)
                            }
                        }
                    } else {
                        let limit = remaining_picks(link, n);
                        for copies in 1..=limit.min(count) {
                            add(copies, id)
                        }
                    }
                }
            }
            BugTurbo => {
                let count = n % 5;
                let i = n / 5;
                optional = count != 0;
                let zone = if count == 0 {
                    &p.field[i].energy
                } else {
                    &p.discard
                };
                for (j, &id) in zone.iter().enumerate() {
                    if !zone[..j].contains(&id)
                        && (count == 0 || matches!(cards[id].kind, Kind::Energy(_)))
                    {
                        add(i, j)
                    }
                }
            }
            EmergencyEvolution => {
                for id in p
                    .deck
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    if matches!(
                        cards[id].name.as_str(),
                        "高傲雉鸡" | "高傲雉鸡ex" | "Unfezant" | "Unfezant ex"
                    ) {
                        add(n, id)
                    }
                }
            }
            EchoingVision | PsychicVision => {}
            StarGazing => {
                optional = false;
                for i in 0..q.deck.len().min(2) {
                    add(0, i)
                }
            }
            Snack => add(0, 0),
            InvitingWink | Pillage if n == 0 => {
                if !q.hand.is_empty() && (link == Pillage || q.field.len() < self.capacity(1 - a)) {
                    add(0, 0)
                }
            }
            Hunt | InvitingWink | Pillage => {
                optional = link == InvitingWink;
                let mut ids = q.hand.clone();
                ids.sort_unstable();
                ids.dedup();
                for id in ids {
                    let c = &cards[id];
                    if link == Pillage {
                        if matches!(c.kind, Kind::Energy(_) | Kind::Special(_)) {
                            add(0, id)
                        }
                    } else if c.basic()
                        && (link != Hunt || c.stats().hp <= 70)
                        && q.field.len() < self.capacity(1 - a)
                    {
                        add(0, id)
                    }
                }
            }
            FieryFighting | DinoCry | AlloyBuild => {
                optional = n > 0 || link == AlloyBuild;
                let zone = if link == FieryFighting {
                    &p.hand
                } else {
                    &p.discard
                };
                for (i, &id) in zone.iter().enumerate() {
                    if zone[..i].contains(&id) {
                        continue;
                    }
                    let Kind::Energy(e) = cards[id].kind else {
                        continue;
                    };
                    for (j, u) in p.field.iter().enumerate() {
                        let c = &cards[u.top()];
                        if match link {
                            FieryFighting => {
                                u.status.no_attach_until != self.turn
                                    && matches!(e, Element::Fire | Element::Fighting)
                                    && n != 1 + e as usize
                            }
                            DinoCry => {
                                e == Element::Fighting && c.basic() && c.stats().element == e
                            }
                            _ => e == Element::Metal && c.stats().element == e,
                        } {
                            add(j, i)
                        }
                    }
                }
            }
            _ => {}
        }
        if optional || out.is_empty() {
            out.push(Action::Skip)
        }
        out
    }
    fn trigger_card(&self, link: Link, id: Id) -> bool {
        let c = &self.catalog.cards[id];
        match link {
            Spiky => matches!(c.kind, Kind::Special(Special::Spiky)),
            MoonLore => matches!(c.kind, Kind::Energy(Element::Fighting)),
            GreedyOrder => matches!(
                c.name.as_str(),
                "派帕的三明治" | "Arven's Sandwich" | "Arven’s Sandwich"
            ),
            _ => false,
        }
    }
    fn chow_target(&self, link: Link, a: usize, i: usize) -> bool {
        let u = &self.seats[a].field[i];
        let c = &self.catalog.cards[u.top()];
        u.damage > 0
            && self.can_heal(a, i)
            && match link {
                TimeToChow => !c.basic(),
                _ => i == 0 && c.stats().element == Element::Grass,
            }
    }
    pub(in crate::game) fn resolve_extra_link(
        &mut self,
        link: Link,
        n: usize,
        choice: Option<(usize, usize)>,
    ) {
        let a = self.actor;
        let triggers =
            if let Some((slot, _)) = choice.filter(|_| matches!(link, MoonLore | FieryFighting)) {
                self.hand_attachment_effects(a, slot)
            } else {
                Default::default()
            };
        if let Some((slot, index)) = choice {
            match link {
                SnowBurial => self.remove_stadium(),
                SuctionDraw => self.seats[a].draw(3),
                SuddenShearing => self.mill_top(1 - a, 1),
                Stance => self.seats[a].field[slot].status.shield_until = self.turn + 1,
                TemptingLure | Glitter => {
                    let q = &mut self.seats[1 - a];
                    q.switch(slot);
                    if link == TemptingLure {
                        q.field[0].status.apply(Condition::Confused)
                    }
                }
                Slime => self.seats[1 - a].field[0]
                    .status
                    .apply([Condition::Poisoned, Condition::Burned, Condition::Confused][index]),
                Bite | BitingSpree => {
                    self.seats[1 - a].field[slot].damage += 20;
                    if link == BitingSpree {
                        self.seats[1 - a].field[index].damage += 20
                    }
                }
                EntryChoice => return self.search_for(Trainer::FindTools, 3),
                Messenger if slot == 0 => return self.search_for(Trainer::FindSupporter, 1),
                Messenger | ReturnSupporter => {
                    let p = &mut self.seats[if link == Messenger { a } else { 1 - a }];
                    let id = p.discard.remove(index);
                    p.public_picks.push(id);
                    p.hand.push(id);
                }
                ExpertHealing => {
                    let heal = self.can_heal(a, 0);
                    let u = &mut self.seats[a].field[0];
                    if heal {
                        u.heal(30, self.turn)
                    }
                    match index {
                        0 => u.status.special = None,
                        1 => u.status.poisoned = false,
                        2 => u.status.burned = false,
                        _ => {}
                    }
                }
                TimeToChow | WaftingHeal => {
                    for i in 0..self.seats[a].field.len() {
                        if self.chow_target(link, a, i) {
                            let p = &mut self.seats[a];
                            p.field[i].heal(u16::MAX, self.turn);
                            p.discard.append(&mut p.field[i].energy);
                        }
                    }
                }
                Spiky | MoonLore | GreedyOrder => {
                    for _ in 0..index {
                        let p = &self.seats[a];
                        let zone = if link == MoonLore {
                            &p.hand
                        } else {
                            &p.discard
                        };
                        let i = zone
                            .iter()
                            .position(|&id| self.trigger_card(link, id))
                            .unwrap();
                        let p = &mut self.seats[a];
                        let id = if link == MoonLore {
                            p.hand.remove(i)
                        } else {
                            p.discard.remove(i)
                        };
                        if link == GreedyOrder {
                            p.public_picks.push(id);
                            p.hand.push(id);
                        } else {
                            p.field[slot].energy.push(id);
                            if link == MoonLore {
                                p.field[slot].hand_attached(triggers, self.turn)
                            }
                        }
                    }
                }
                Flock | CarryIn | Pillage | InvitingWink if n == 0 => {
                    return self.defer(Pending::Ability(link, 1))
                }
                Electrogenesis | RisingSun | JourneyBond | RocketCall | ShiveryChill | Flock
                | CarryIn | ExplosiveEnergy => {
                    let p = &mut self.seats[a];
                    for _ in 0..if link == ExplosiveEnergy { 1 } else { slot } {
                        let i = p.deck.iter().position(|&id| id == index).unwrap();
                        let id = p.deck.remove(i);
                        match link {
                            Electrogenesis | RisingSun => p.field[n % SEARCH_STEP].energy.push(id),
                            ExplosiveEnergy => p.field[slot].energy.push(id),
                            CarryIn => p.field.last_mut().unwrap().tool = Some(id),
                            _ => {
                                p.public_picks.push(id);
                                p.hand.push(id)
                            }
                        }
                    }
                    if link == ExplosiveEnergy && n > 1 && !p.deck.is_empty() {
                        return self.defer(Pending::Ability(link, n - 1));
                    }
                    // Identical copies can already be taken in one action.
                    // Defer the shuffle only when a different choice remains.
                    if slot > 0
                        && slot < remaining_picks(link, n)
                        && p.deck.iter().any(|&id| {
                            id != index && multi_pick_target(link, &self.catalog.cards[id])
                        })
                    {
                        return self.defer(Pending::Ability(link, n + slot * SEARCH_STEP));
                    }
                }
                StarGazing => {
                    let q = &mut self.seats[1 - a];
                    if q.deck.len() >= 2 {
                        let other = q.deck.remove(q.deck.len() - 2 + index);
                        q.deck.insert(0, other)
                    }
                }
                Snack => self.mill_top(a, 1),
                Hunt | InvitingWink | Pillage => {
                    let q = &mut self.seats[1 - a];
                    let pos = q.hand.iter().position(|&id| id == index).unwrap();
                    let id = q.hand.remove(pos);
                    if link == Pillage {
                        q.revealed_returns.push(id);
                        q.deck.push(id);
                        if n == 1 && !q.hand.is_empty() {
                            return self.defer(Pending::Ability(link, 2));
                        }
                    } else {
                        q.field.push(Unit::new(id, self.turn));
                        if link == InvitingWink
                            && !q.hand.is_empty()
                            && q.field.len() < self.capacity(1 - a)
                        {
                            return self.defer(Pending::Ability(link, 1));
                        }
                    }
                }
                FieryFighting | DinoCry | AlloyBuild => {
                    let p = &mut self.seats[a];
                    let id = if link == FieryFighting {
                        p.hand.remove(index)
                    } else {
                        p.discard.remove(index)
                    };
                    p.field[slot].energy.push(id);
                    if link == FieryFighting {
                        p.field[slot].hand_attached(triggers, self.turn)
                    }
                    if n == 0 {
                        let next = if link == FieryFighting {
                            1 + self.catalog.cards[id].energy() as usize
                        } else {
                            1
                        };
                        if self.extra_link_choices(link, next).len() > 1 {
                            return self.defer(Pending::Ability(link, next));
                        }
                    }
                }
                BugTurbo => {
                    let p = &mut self.seats[a];
                    if n.is_multiple_of(5) {
                        p.discard_energy(slot, &[index])
                    } else {
                        p.field[slot].energy.push(p.discard.remove(index));
                        if n % 5 > 1 && self.extra_link_choices(link, n - 1).len() > 1 {
                            return self.defer(Pending::Ability(link, n - 1));
                        }
                    }
                }
                EmergencyEvolution => {
                    let preserve = self.has_link(1 - a, PoisonSac);
                    let p = &mut self.seats[a];
                    let i = p.deck.iter().position(|&id| id == index).unwrap();
                    let u = &mut p.field[slot];
                    u.stack.push(p.deck.remove(i));
                    u.entered = self.turn;
                    u.used = false;
                    u.status.on_evolution(preserve)
                }
                _ => unreachable!("unregistered triggered power"),
            }
        }
        if link == EmergencyEvolution
            || is_exact_search(link) && (!matches!(link, Flock | CarryIn) || n > 0)
        {
            self.seats[a].deck.shuffle(&mut self.rng)
        }
        if link == Pillage && (n > 1 || n == 1 && choice.is_some()) {
            self.seats[1 - a].deck.shuffle(&mut self.rng)
        }
        if link == DinoCry {
            self.finish_turn()
        } else {
            self.settle_main()
        }
    }
}
