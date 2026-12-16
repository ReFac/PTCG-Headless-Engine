//! Activated Link powers. Source and target slots are validated before any
//! card leaves its zone. The only deck information used here is its size.
use crate::game::*;
use Link::*;
impl Game<'_> {
    pub(in crate::game) fn extra_link_actions(
        &self,
        link: Link,
        slot: usize,
        out: &mut Vec<Action>,
    ) {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let active = slot == 0;
        let deck = !p.deck.is_empty();
        let status = q.field[0].status;
        let mut add = |target, index| {
            out.push(Action::Power {
                slot,
                source: 0,
                target,
                index,
                count: 0,
            })
        };
        match link {
            LuringLight if deck || !q.deck.is_empty() => add(0, 0),
            NightGate | Torrent | Freedom | Chains => {
                for (j, u) in p.field.iter().enumerate().skip(1) {
                    let c = &cards[u.top()];
                    if link == Chains
                        && (c.stats().element != Element::Darkness
                            || matches!(c.name.as_str(), "桃歹郎ex" | "Pecharunt ex"))
                    {
                        continue;
                    }
                    if link != Freedom || active || j == slot {
                        add(j, 0)
                    }
                }
                if link == Torrent && p.field.len() == 1 && self.can_force_switch(1 - a) {
                    add(0, 0)
                }
            }
            Intimidate | TemptingLure if self.can_force_switch(1 - a) => add(0, 0),
            Charge | SeethingSpirit | MagneticAbsorption => {
                for (i, &id) in p.discard.iter().enumerate() {
                    let Kind::Energy(e) = cards[id].kind else {
                        continue;
                    };
                    if p.discard[..i].contains(&id)
                        || (link == MagneticAbsorption
                            && (q.prizes.len() > 4 || e != Element::Fighting))
                    {
                        continue;
                    }
                    if link == SeethingSpirit {
                        for j in 0..p.field.len() {
                            add(j, i)
                        }
                    } else {
                        add(slot, i)
                    }
                }
            }
            Showtime if !active => add(slot, 0),
            SoothingFlower if active => {
                for (j, u) in p.field.iter().enumerate() {
                    if u.damage > 0 && self.can_heal(a, j) {
                        add(j, 0)
                    }
                }
            }
            Materials | Trade if deck => {
                for (i, id) in p.hand.iter().enumerate() {
                    if !p.hand[..i].contains(id) {
                        add(0, i)
                    }
                }
            }
            Reconstruction if deck => {
                let mut seen = std::collections::BTreeSet::new();
                for x in 0..p.hand.len() {
                    for y in x + 1..p.hand.len() {
                        let mut ids = [p.hand[x], p.hand[y]];
                        ids.sort_unstable();
                        if seen.insert(ids) {
                            add(x, y)
                        }
                    }
                }
            }
            RocketBrain | StrangeBehavior if !(0..2).any(|b| self.has_link(b, NoCounterMove)) => {
                for (i, u) in p.field.iter().enumerate() {
                    if u.damage < 10
                        || (link == RocketBrain
                            && !cards[u.top()].affiliation("火箭队的", "Team Rocket"))
                    {
                        continue;
                    }
                    for j in 0..p.field.len() {
                        if i != j && (link == RocketBrain || j == slot) {
                            add(j, i)
                        }
                    }
                }
            }
            SoothingLight
                if active
                    && self.ability_target(1 - a, 0)
                    && status.special != Some(Condition::Asleep) =>
            {
                add(0, 0)
            }
            PoisonBog
                if self.ability_target(1 - a, 0) && self.stadium.is_some() && !status.poisoned =>
            {
                add(0, 0)
            }
            ScaldingSteam if active && self.ability_target(1 - a, 0) && !status.burned => add(0, 0),
            Slime
                if self.ability_target(1 - a, 0)
                    && !(status.burned
                        && status.poisoned
                        && status.special == Some(Condition::Confused)) =>
            {
                add(0, 0)
            }
            FireOff => {
                for (j, u) in p.field.iter().enumerate().skip(1) {
                    for (i, &id) in u.energy.iter().enumerate() {
                        if !u.energy[..i].contains(&id)
                            && special::typed_card_units(
                                cards,
                                &u.energy,
                                id,
                                self.holder(a, u),
                                Element::Fire,
                            ) > 0
                        {
                            add(j, i)
                        }
                    }
                }
            }
            ZoomingDraw | MysteriousComet => {
                for j in 0..if link == ZoomingDraw {
                    1
                } else {
                    q.field.len()
                } {
                    if link == ZoomingDraw || self.ability_counter_target(1 - a, j) {
                        add(j, 0)
                    }
                }
            }
            GoldenFlame => {
                let count = p
                    .hand
                    .iter()
                    .filter(|&&id| matches!(cards[id].kind, Kind::Energy(Element::Fire)))
                    .count()
                    .min(2);
                for (j, u) in p.field.iter().enumerate().skip(1) {
                    if u.status.no_attach_until != self.turn
                        && cards[u.top()].affiliation("阿响的", "Ethan")
                    {
                        for n in 1..=count {
                            add(j, n)
                        }
                    }
                }
            }
            MammothHauler | GuidingDance if deck => add(0, 0),
            Teleport if active => add(0, 0),
            Distort if active && (!q.hand.is_empty() || !q.deck.is_empty()) => add(0, 0),
            RipeningCharge | Bouquet => {
                if let Some(i) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Grass)))
                {
                    if link == Bouquet {
                        for j in 1..q.field.len() {
                            if self.ability_counter_target(1 - a, j) {
                                add(j, i)
                            }
                        }
                    } else {
                        for (j, u) in p.field.iter().enumerate() {
                            if u.status.no_attach_until != self.turn {
                                add(j, i)
                            }
                        }
                    }
                }
            }
            Waddle if !active => add(0, 0),
            Nurse
                if p.field[0].status.poisoned
                    || p.field[0].status.burned
                    || p.field[0].status.special.is_some() =>
            {
                add(0, 0)
            }
            HummingHeal if self.healable(a) => add(0, 0),
            EchoingVision if active && !q.hand.is_empty() => add(0, 0),
            Hunt if !q.hand.is_empty() && q.field.len() < self.capacity(1 - a) => add(0, 0),
            PsychicVision if deck || !q.deck.is_empty() => add(0, 0),
            StarGazing if !q.deck.is_empty() => add(0, 0),
            LeftoverHunt if !self.recovery_locked(a) => {
                let count = p
                    .discard
                    .iter()
                    .filter(|&&id| matches!(cards[id].kind, Kind::Tool(Tool::Leftovers)))
                    .count()
                    .min(2);
                for n in 1..=count {
                    add(0, n)
                }
            }
            Electrogenesis | JourneyBond | RocketCall | Snack | ExplosiveEnergy if deck => {
                add(0, 0)
            }
            ShiveryChill if deck && active => add(0, 0),
            RisingSun if deck && !active => add(0, 0),
            ShadowPower
                if deck
                    && p.hand.len() < 8
                    && p.played.iter().any(|&id| {
                        matches!(
                            cards[id].name.as_str(),
                            "阿杏的秘招" | "Janine's Secret Art" | "Janine’s Secret Art"
                        )
                    }) =>
            {
                add(0, 0)
            }
            Teaser => {
                if let Some(i) = p.hand.iter().position(|&id| {
                    matches!(cards[id].name.as_str(), "悠闲尾草" | "Chill Teaser Toy")
                }) {
                    for j in 1..q.field.len() {
                        if self.ability_switch(1 - a, j) {
                            add(j, i)
                        }
                    }
                }
            }
            FieryFighting | DinoCry => {
                if self
                    .extra_link_choices(link, 0)
                    .iter()
                    .any(|c| matches!(c, Action::Resolve { .. }))
                {
                    add(0, 0)
                }
            }
            TorrentialHeart => add(slot, 0),
            IncendiarySong => {
                if let Some(i) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Fire)))
                {
                    add(0, i)
                }
            }
            PrimalWing if active && !self.return_locked(1 - a) => {
                for (i, u) in q.field.iter().enumerate() {
                    if u.stack.len() > 1 {
                        add(i, 0)
                    }
                }
            }
            BugTurbo
                if !p.field[slot].energy.is_empty()
                    || p.discard
                        .iter()
                        .any(|&id| matches!(cards[id].kind, Kind::Energy(_))) =>
            {
                add(slot, 0)
            }
            EmergencyEvolution
                if deck && self.hp(a, slot).saturating_sub(p.field[slot].damage) <= 30 =>
            {
                add(slot, 0)
            }
            BoomDrum if deck && self.link(a, 0) == Some(FestivalLead) => add(0, 0),
            _ => self.english_actions(link, slot, out),
        }
    }

    pub(in crate::game) fn extra_use(
        &mut self,
        link: Link,
        slot: usize,
        target: usize,
        index: usize,
    ) {
        let a = self.actor;
        let cards = &self.catalog.cards;
        let triggers = if matches!(link, GoldenFlame | RipeningCharge) {
            self.hand_attachment_effects(a, target)
        } else {
            Default::default()
        };
        let heal = link == RipeningCharge && self.can_heal(a, target);
        let p = &mut self.seats[a];
        match link {
            LuringLight => {
                p.draw(1);
                self.seats[1 - a].draw(1)
            }
            NightGate | Intimidate | Showtime | Freedom | Chains | Torrent => {
                if target != 0 {
                    p.switch(target)
                }
                if link == Chains {
                    p.field[0].status.apply(Condition::Poisoned);
                }
                if matches!(link, Intimidate | Torrent) && self.can_force_switch(1 - a) {
                    self.actor = 1 - a;
                    return self.defer(Pending::Blower);
                }
            }
            Charge | SeethingSpirit | MagneticAbsorption => {
                p.field[target].energy.push(p.discard.remove(index))
            }
            SoothingFlower => p.field[target].heal(60, self.turn),
            Materials | Trade | Reconstruction => {
                p.discard.push(p.hand.remove(index));
                if link == Reconstruction {
                    p.discard.push(p.hand.remove(target));
                }
                p.draw(match link {
                    Materials => 3,
                    Trade => 2,
                    _ => 1,
                })
            }
            StrangeBehavior | RocketBrain => {
                p.field[index].damage -= 10;
                p.field[target].damage += 10;
            }
            SoothingLight => self.seats[1 - a].field[0].status.apply(Condition::Asleep),
            ScaldingSteam => self.seats[1 - a].field[0].status.apply(Condition::Burned),
            PoisonBog => self.seats[1 - a].field[0].status.apply(Condition::Poisoned),
            FireOff => {
                let id = p.field[target].energy.remove(index);
                p.field[0].energy.push(id);
            }
            ZoomingDraw => {
                p.field[slot].damage += 10;
                p.draw(1)
            }
            GoldenFlame => {
                for _ in 0..index {
                    let i = p
                        .hand
                        .iter()
                        .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Fire)))
                        .unwrap();
                    p.field[target].energy.push(p.hand.remove(i));
                    p.field[target].hand_attached(triggers, self.turn);
                }
            }
            MammothHauler | GuidingDance => {
                if link == MammothHauler || flip_coin(&mut self.rng, &mut self.coins, false) {
                    return self.search_for(Trainer::PokeBall, 1);
                }
            }
            TemptingLure | Slime => {
                if flip_coin(&mut self.rng, &mut self.coins, false) {
                    return self.defer(Pending::Ability(link, 0));
                }
            }
            Teleport => {
                let mut u = p.field.remove(0);
                p.deck.append(&mut u.stack);
                p.deck.append(&mut u.energy);
                p.deck.extend(u.take_tools());
                p.deck.shuffle(&mut self.rng);
                p.promote = true;
            }
            Distort => {
                let q = &mut self.seats[1 - a];
                q.deck.append(&mut q.hand);
                q.deck.shuffle(&mut self.rng);
                q.draw(3)
            }
            RipeningCharge => {
                let unit = &mut p.field[target];
                unit.energy.push(p.hand.remove(index));
                unit.hand_attached(triggers, self.turn);
                if heal {
                    unit.heal(30, self.turn)
                }
            }
            Bouquet => {
                p.discard.push(p.hand.remove(index));
                self.seats[1 - a].field[target].damage += 30;
            }
            Waddle => {
                if !p.deck.is_empty() {
                    p.discard.push(p.deck.remove(0));
                }
                let mut u = p.field.remove(slot);
                p.deck.push(u.stack.pop().unwrap());
                p.discard.append(&mut u.stack);
                p.discard.append(&mut u.energy);
                p.discard.extend(u.take_tools());
            }
            Nurse => {
                let s = &mut p.field[0].status;
                s.poisoned = false;
                s.burned = false;
                s.special = None
            }
            HummingHeal => self.heal_team(a, 20),
            MysteriousComet => {
                self.seats[1 - a].field[target].damage += 20;
                self.discard_unit(a, slot);
                if slot == 0 {
                    self.seats[a].promote = true
                }
            }
            LeftoverHunt => {
                for _ in 0..index {
                    let i = p
                        .discard
                        .iter()
                        .position(|&id| matches!(cards[id].kind, Kind::Tool(Tool::Leftovers)))
                        .unwrap();
                    let id = p.discard.remove(i);
                    p.public_picks.push(id);
                    p.hand.push(id);
                }
            }
            ShadowPower => p.draw(8 - p.hand.len()),
            Teaser => {
                p.discard.push(p.hand.remove(index));
                self.seats[1 - a].switch(target)
            }
            ExplosiveEnergy => {
                p.field[slot].damage = u16::MAX;
                return self.defer(Pending::Ability(link, 5));
            }
            Electrogenesis | RisingSun => return self.defer(Pending::Ability(link, slot)),
            EchoingVision | Hunt | PsychicVision | StarGazing | JourneyBond | RocketCall
            | ShiveryChill | Snack | FieryFighting | DinoCry => {
                return self.defer(Pending::Ability(link, 0))
            }
            TorrentialHeart => {
                p.field[slot].damage += 50;
                p.field[slot].heart_boost = self.turn;
            }
            IncendiarySong => {
                p.discard.push(p.hand.remove(index));
                p.song_bonus += 60;
            }
            PrimalWing => {
                let keep = self.has_link(a, PoisonSac);
                let q = &mut self.seats[1 - a];
                let u = &mut q.field[target];
                q.hand.push(u.stack.pop().unwrap());
                u.entered = self.turn;
                u.used = false;
                u.status.on_evolution(keep)
            }
            BugTurbo => {
                if flip_coin(&mut self.rng, &mut self.coins, false) {
                    return self.defer(Pending::Ability(link, slot * 5 + 4));
                } else if !p.field[slot].energy.is_empty() {
                    return self.defer(Pending::Ability(link, slot * 5));
                }
            }
            EmergencyEvolution => return self.defer(Pending::Ability(link, slot)),
            BoomDrum => return self.search_for(Trainer::FindAny, 1),
            _ => return self.use_english_power(link, slot, target, index),
        }
        self.settle_main()
    }
    pub(in crate::game) fn heal_team(&mut self, a: usize, amount: u16) {
        for j in 0..self.seats[a].field.len() {
            if self.can_heal(a, j) {
                let u = &mut self.seats[a].field[j];
                u.heal(amount, self.turn)
            }
        }
    }
}
