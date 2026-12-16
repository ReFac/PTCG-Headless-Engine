//! Additional activated powers and on-play choices. Hidden deck contents
//! become available only after the ability's owner has committed to using it.
use crate::game::*;
use std::collections::BTreeSet;
use Link::*;

impl Link {
    pub(in crate::game) fn has_english_choice(self) -> bool {
        matches!(
            self,
            CastOffShell
                | MultiplyingCocoon
                | PsychicDrawTwo
                | PsychicDrawThree
                | HaphazardHammer
                | BoisterousWind
                | DestructiveHeadbutting
                | MaternalCall
                | SinisterSurge
                | FrilledGenerator
                | GatheringBlossoms
                | ScentCollection
                | NighttimeManeuvers
                | LastDitchCatch
                | RulersRoar
                | EnergizingPresent
                | DeepSeaDraw
                | BuddyBoost
        )
    }
}

impl Game<'_> {
    /// Buddy Boost has two independent optional attachments. Once either
    /// element is chosen, only the other is available for the second one.
    fn buddy_options(&self, required: Option<Element>, mut add: impl FnMut(usize, usize)) {
        let p = &self.seats[self.actor];
        let cards = &self.catalog.cards;
        for (index, &id) in p.hand.iter().enumerate() {
            let Kind::Energy(e @ (Element::Lightning | Element::Fire)) = cards[id].kind else {
                continue;
            };
            if p.hand[..index].contains(&id) || required.is_some_and(|wanted| wanted != e) {
                continue;
            }
            for (slot, u) in p.field.iter().enumerate() {
                if u.status.no_attach_until != self.turn
                    && matches!(
                        cards[u.top()].name.as_str(),
                        "Electivire" | "Magmortar" | "电击魔兽" | "鸭嘴炎兽"
                    )
                {
                    add(slot, index)
                }
            }
        }
    }
    pub(in crate::game) fn english_actions(&self, link: Link, slot: usize, out: &mut Vec<Action>) {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let deck = !p.deck.is_empty();
        let active = slot == 0;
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
            RunErrand | EnergizingPresent | NighttimeManeuvers if active && deck => add(0, 0),
            AlluringWings if active && (deck || !q.deck.is_empty()) => add(0, 0),
            SolarTransfer => {
                for (source, u) in p.field.iter().enumerate() {
                    if let Some(index) = u
                        .energy
                        .iter()
                        .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Grass)))
                    {
                        for target in 0..p.field.len() {
                            if source != target {
                                out.push(Action::Power {
                                    slot,
                                    source,
                                    target,
                                    index,
                                    count: 0,
                                });
                            }
                        }
                    }
                }
            }
            BubbleGathering | WashOut => {
                for (source, u) in p.field.iter().enumerate() {
                    if source == if link == BubbleGathering { slot } else { 0 } {
                        continue;
                    }
                    for (i, &id) in u.energy.iter().enumerate() {
                        if !u.energy[..i].contains(&id)
                            && (link == BubbleGathering
                                || special::typed_card_units(
                                    cards,
                                    &u.energy,
                                    id,
                                    self.holder(a, u),
                                    Element::Water,
                                ) > 0)
                        {
                            add(source, i)
                        }
                    }
                }
            }
            ExcitedTurbo if self.has_mega(a, Some(Element::Fire)) => {
                if let Some(index) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Fire)))
                {
                    for (target, u) in p.field.iter().enumerate().skip(1) {
                        if u.status.no_attach_until != self.turn
                            && self.of_type(a, target, Element::Fire)
                        {
                            add(target, index)
                        }
                    }
                }
            }
            SinisterSurge
                if deck && (1..p.field.len()).any(|i| self.of_type(a, i, Element::Darkness)) =>
            {
                add(0, 0)
            }
            ExcitedHeal if self.has_mega(a, Some(Element::Grass)) => {
                for (target, u) in p.field.iter().enumerate() {
                    if u.damage > 0 && self.can_heal(a, target) {
                        add(target, 0);
                    }
                }
            }
            ExcitedDash if !active && self.has_mega(a, None) => add(slot, 0),
            BoisterousWind | DestructiveHeadbutting
                if (link == BoisterousWind || active)
                    && self.ability_target(1 - a, 0)
                    && !q.field[0].energy.is_empty() =>
            {
                add(0, 0)
            }
            LethargicCharge
                if !active
                    && p.field[0].status.no_attach_until != self.turn
                    && cards[p.field[0].top()].affiliation("青木的", "Larry") =>
            {
                for (index, &id) in p.hand.iter().enumerate() {
                    let c = &cards[id];
                    if !p.hand[..index].contains(&id)
                        && (matches!(c.kind, Kind::Energy(_))
                            || matches!(c.kind, Kind::Special(_))
                                && p.locks.venue_special != self.turn
                                && self.holder(a, &p.field[0]).allows(c))
                    {
                        add(0, index)
                    }
                }
            }
            LovelyFragrance if self.healable(a) => add(0, 0),
            FrilledGenerator if deck && p.played.iter().any(|&id| cards[id].name == "Canari") => {
                add(slot, 0)
            }
            GatheringBlossoms | ScentCollection | DeepSeaDraw if deck => add(0, 0),
            SkyHunt | GrandWing if !q.hand.is_empty() => add(0, 0),
            FlaringMagic if deck && p.hand.len() <= 7 => {
                if let Some(index) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Fire)))
                {
                    add(0, index);
                }
            }
            MortalShuriken if active => {
                if let Some(index) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Water)))
                {
                    for target in 0..q.field.len() {
                        if self.ability_counter_target(1 - a, target) {
                            add(target, index)
                        }
                    }
                }
            }
            SpitefulEvolution
                if self.turn > 2
                    && p.locks.evolve != self.turn
                    && p.field[slot].status.no_evolve_until != self.turn =>
            {
                for (index, &id) in p.hand.iter().enumerate() {
                    if !p.hand[..index].contains(&id)
                        && matches!(&cards[id].kind,Kind::Pokemon(s)
                        if s.evolves_from.as_ref()==Some(&cards[p.field[slot].top()].name))
                        && self.hand_mon_allowed(a, &cards[id])
                    {
                        add(slot, index)
                    }
                }
            }
            CallBuddy if deck && p.hand.is_empty() => add(0, 0),
            BuddyBoost => self.buddy_options(None, add),
            MaternalCall if self.can_force_switch(1 - a) => add(0, 0),
            _ => {}
        }
    }

    pub(in crate::game) fn use_english_power(
        &mut self,
        link: Link,
        slot: usize,
        target: usize,
        index: usize,
    ) {
        let a = self.actor;
        let p = &mut self.seats[a];
        match link {
            RunErrand => p.draw(2),
            AlluringWings => {
                p.draw(1);
                self.seats[1 - a].draw(1);
            }
            ExcitedTurbo | LethargicCharge => {
                self.attach_from_hand(index, target);
                if self.pending.is_some() {
                    return;
                }
            }
            BubbleGathering | WashOut => {
                let id = p.field[target].energy.remove(index);
                p.field[if link == BubbleGathering { slot } else { 0 }]
                    .energy
                    .push(id)
            }
            SinisterSurge | ScentCollection | GatheringBlossoms | NighttimeManeuvers
            | FrilledGenerator | EnergizingPresent => {
                return self.defer(Pending::Ability(link, slot))
            }
            ExcitedHeal => p.field[target].heal(60, self.turn),
            ExcitedDash => p.switch(slot),
            LovelyFragrance => self.heal_team(a, 30),
            BoisterousWind | DestructiveHeadbutting | MaternalCall => {
                if flip_coin(&mut self.rng, &mut self.coins, false) {
                    return self.defer(Pending::Ability(link, 1));
                }
            }
            SkyHunt => {
                if flip_coin(&mut self.rng, &mut self.coins, false) {
                    let q = &mut self.seats[1 - a];
                    let i = self.rng.gen_range(0..q.hand.len());
                    q.discard.push(q.hand.remove(i));
                }
            }
            GrandWing => {
                let q = &mut self.seats[1 - a];
                q.hand.shuffle(&mut self.rng);
                q.deck.splice(..0, q.hand.drain(..));
                q.draw(4);
            }
            FlaringMagic => {
                p.discard.push(p.hand.remove(index));
                p.draw(7 - p.hand.len());
            }
            MortalShuriken => {
                p.discard.push(p.hand.remove(index));
                self.seats[1 - a].field[target].damage += 60;
            }
            SpitefulEvolution => return self.evolve_with_counters(index, slot, 20),
            CallBuddy => return self.search_for(Trainer::FindSupporter, 1),
            BuddyBoost => {
                let next = if self.catalog.cards[p.hand[index]].energy() == Element::Fire {
                    1
                } else {
                    0
                };
                self.attach_from_hand(index, target);
                if self.english_choices(link, next).len() > 1 {
                    return self.defer(Pending::Ability(link, next));
                }
            }
            DeepSeaDraw => {
                p.draw(1);
                return self.defer(Pending::Ability(link, 0));
            }
            _ => unreachable!("unregistered active power"),
        }
        self.settle_main()
    }

    pub(in crate::game) fn english_choices(&self, link: Link, n: usize) -> Vec<Action> {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        let mut optional = true;
        match link {
            PsychicDrawTwo | PsychicDrawThree | LastDitchCatch => add(0, 0),
            HaphazardHammer | CastOffShell | MultiplyingCocoon if n == 0 => add(0, 0),
            RulersRoar if n < 16 => add(n, 0),
            HaphazardHammer | BoisterousWind | DestructiveHeadbutting => {
                optional = false;
                let energy = &q.field[0].energy;
                for (index, id) in energy.iter().enumerate() {
                    if !energy[..index].contains(id) {
                        add(0, index)
                    }
                }
            }
            MaternalCall => {
                optional = false;
                for i in 1..q.field.len() {
                    if self.ability_switch(1 - a, i) {
                        add(i, 0)
                    }
                }
            }
            BuddyBoost => self.buddy_options(
                Some(if n == 0 {
                    Element::Fire
                } else {
                    Element::Lightning
                }),
                add,
            ),
            DeepSeaDraw => {
                for (index, id) in p.hand.iter().enumerate() {
                    if !p.hand[..index].contains(id) {
                        add(0, index)
                    }
                }
            }
            RulersRoar | EnergizingPresent => {
                let attach = link == RulersRoar;
                for (index, &id) in p
                    .deck
                    .iter()
                    .rev()
                    .take(if attach { 4 } else { 6 })
                    .enumerate()
                {
                    if matches!(cards[id].kind, Kind::Energy(_))
                        || (!attach && matches!(cards[id].kind, Kind::Special(_)))
                    {
                        add(if attach { n - 16 } else { 0 }, index)
                    }
                }
            }
            _ => {
                // A search names a card ID, never its position in the deck.
                optional = link != NighttimeManeuvers;
                for id in p.deck.iter().copied().collect::<BTreeSet<_>>() {
                    let c = &cards[id];
                    match link {
                        CastOffShell if c.name == "Shedinja" => add(0, id),
                        MultiplyingCocoon if matches!(c.name.as_str(), "Silcoon" | "Cascoon") => {
                            add(0, id)
                        }
                        SinisterSurge if matches!(c.kind, Kind::Energy(Element::Darkness)) => {
                            for i in 1..p.field.len() {
                                if self.of_type(a, i, Element::Darkness) {
                                    add(i, id)
                                }
                            }
                        }
                        FrilledGenerator if matches!(c.kind, Kind::Energy(Element::Lightning)) => {
                            add(n % 16, id)
                        }
                        GatheringBlossoms
                            if matches!(c.kind, Kind::Pokemon(_))
                                && c.affiliation("莉佳的", "Erika") =>
                        {
                            add(0, id)
                        }
                        ScentCollection if matches!(c.kind, Kind::Energy(Element::Psychic)) => {
                            add(0, id)
                        }
                        NighttimeManeuvers => add(0, id),
                        _ => {}
                    }
                }
            }
        }
        if optional || out.is_empty() {
            out.push(Action::Skip)
        }
        out
    }

    pub(in crate::game) fn resolve_english_power(
        &mut self,
        link: Link,
        n: usize,
        choice: Option<(usize, usize)>,
    ) {
        let a = self.actor;
        let p = &mut self.seats[a];
        match link {
            PsychicDrawTwo | PsychicDrawThree if choice.is_some() => {
                p.draw(if link == PsychicDrawTwo { 2 } else { 3 })
            }
            LastDitchCatch if choice.is_some() => {
                self.used_powers.push(Power::Link(LastDitchCatch));
                return self.search_for(Trainer::FindSupporter, 1);
            }
            CastOffShell | MultiplyingCocoon if n == 0 => {
                if choice.is_some() {
                    return self.defer(Pending::Ability(link, 1));
                }
            }
            HaphazardHammer if n == 0 => {
                if choice.is_some() && flip_coin(&mut self.rng, &mut self.coins, false) {
                    return self.defer(Pending::Ability(link, 1));
                }
            }
            HaphazardHammer | BoisterousWind | DestructiveHeadbutting => {
                if let Some((_, i)) = choice {
                    let q = &mut self.seats[1 - a];
                    if link == BoisterousWind {
                        q.hand.push(q.field[0].energy.remove(i))
                    } else {
                        q.discard_energy(0, &[i]);
                    }
                }
            }
            MaternalCall => {
                if let Some((slot, _)) = choice {
                    self.seats[1 - a].switch(slot)
                }
            }
            BuddyBoost => {
                if let Some((slot, index)) = choice {
                    self.attach_from_hand(index, slot)
                }
            }
            DeepSeaDraw => {
                if let Some((_, index)) = choice {
                    p.deck.insert(0, p.hand.remove(index))
                }
            }
            RulersRoar if n < 16 => {
                if choice.is_some() {
                    return self.defer(Pending::Ability(link, 16 + n));
                }
            }
            RulersRoar | EnergizingPresent => {
                let attach = link == RulersRoar;
                let mut window =
                    p.deck
                        .split_off(p.deck.len().saturating_sub(if attach { 4 } else { 6 }));
                if let Some((slot, index)) = choice {
                    let id = window.remove(window.len() - 1 - index);
                    if attach {
                        p.field[slot].energy.push(id);
                    } else {
                        p.public_picks.push(id);
                        p.hand.push(id);
                    }
                }
                window.shuffle(&mut self.rng);
                p.deck.splice(..0, window);
            }
            CastOffShell | MultiplyingCocoon | FrilledGenerator | SinisterSurge
            | GatheringBlossoms | ScentCollection | NighttimeManeuvers => {
                if let Some((slot, id)) = choice {
                    let i = p.deck.iter().position(|&v| v == id).unwrap();
                    p.deck.remove(i);
                    match link {
                        CastOffShell | MultiplyingCocoon => p.field.push(Unit::new(id, self.turn)),
                        FrilledGenerator | SinisterSurge => {
                            p.field[slot].energy.push(id);
                            if link == SinisterSurge {
                                p.field[slot].damage += 20;
                            }
                        }
                        GatheringBlossoms | ScentCollection => {
                            p.public_picks.push(id);
                            p.hand.push(id);
                        }
                        NighttimeManeuvers => {
                            p.deck.shuffle(&mut self.rng);
                            p.deck.push(id);
                            return self.settle_main();
                        }
                        _ => unreachable!(),
                    }
                    // Only the owner may take a second card. Its target is
                    // the same Heliolisk, even when there are multiple copies.
                    if matches!(link, FrilledGenerator | ScentCollection)
                        && n < 16
                        && !p.deck.is_empty()
                    {
                        return self.defer(Pending::Ability(link, 16 + n));
                    }
                }
                p.deck.shuffle(&mut self.rng);
            }
            _ => {}
        }
        self.settle_main()
    }
}
