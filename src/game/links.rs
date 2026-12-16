//! Continuous effects are queries over the current board, never permanent changes to printed stats.
use super::*;

impl Game<'_> {
    pub(super) fn link(&self, a: usize, i: usize) -> Option<Link> {
        if !matches!(
            self.catalog.cards[self.seats[a].field[i].top()]
                .stats()
                .power,
            Some(Power::Link(_))
        ) {
            return None;
        }
        if let Some(Power::Link(l)) = self.power(a, i) {
            Some(l)
        } else {
            None
        }
    }
    pub(super) fn has_link(&self, a: usize, l: Link) -> bool {
        self.has_power(a, Power::Link(l))
    }
    // Resolved once for each attachment *from hand*, including those made by a power.
    pub(super) fn pulse(&self, a: usize) -> u16 {
        20 * self.link_count(1 - a, Link::ErodingCurse) as u16
            + 20 * u16::from(
                self.has_link(1 - a, Link::Pulse) && self.named(1 - a, "正电拍拍", "Plusle"),
            )
    }
    pub(super) fn can_heal(&self, a: usize, slot: usize) -> bool {
        !self.has_link(a, Link::FreezeHealing)
            && (!self.ability_target(a, slot)
                || !(self.has_link(1 - a, Link::FreezeHealing)
                    || (slot == 0
                        && !self.seats[a].promote
                        && self.has_link(1 - a, Link::BlockHealing))))
    }
    pub(super) fn healable(&self, a: usize) -> bool {
        self.seats[a]
            .field
            .iter()
            .enumerate()
            .any(|(j, u)| u.damage > 0 && self.can_heal(a, j))
    }
    pub(super) fn named(&self, a: usize, zh: &str, en: &str) -> bool {
        self.seats[a].field.iter().any(|u| {
            let name = &self.catalog.cards[u.top()].name;
            name == zh || name == en
        })
    }
    pub(super) fn typed(&self, a: usize, i: usize, e: Element) -> bool {
        let u = &self.seats[a].field[i];
        special::typed_units(&self.catalog.cards, &u.energy, self.holder(a, u), e) > 0
    }
    pub(super) fn accelerated(&self, a: usize, i: usize) -> bool {
        match self.link(a, i) {
            Some(Link::PartnerEvolution) => match self.catalog.cards[self.seats[a].field[i].top()]
                .name
                .as_str()
            {
                "盖盖虫" | "Karrablast" => self.named(a, "小嘴蜗", "Shelmet"),
                _ => self.named(a, "盖盖虫", "Karrablast"),
            },
            Some(Link::QuickEvolution) => true,
            Some(Link::SecondEvolution) => self.turn == 2,
            Some(Link::ExEvolution) => {
                self.catalog.cards[self.seats[1 - a].field[0].top()]
                    .stats()
                    .prizes
                    > 1
            }
            _ => false,
        }
    }
    pub(super) fn additional_hp(&self, a: usize, i: usize) -> u16 {
        let dark = self.link(a, i) == Some(Link::DarkPower) && self.typed(a, i, Element::Darkness);
        self.ability_hp(a, i)
            + 100 * u16::from(dark)
            + 40 * u16::from(self.has_link(a, Link::TeamHealth))
    }
    pub(super) fn link_retreat(&self, a: usize) -> usize {
        use Link::*;
        let p = &self.seats[a];
        let free = match self.link(a, 0) {
            Some(VoltFloat) => self.typed(a, 0, Element::Lightning),
            Some(FireFloat) => self.typed(a, 0, Element::Fire),
            Some(NoEnergyRetreat) => p.field[0].energy.is_empty(),
            Some(PsychicRetreat) => self.typed(a, 0, Element::Psychic),
            Some(WaterRetreat) => self.typed(a, 0, Element::Water),
            Some(OpponentExRetreat) => self.seats[1 - a]
                .field
                .iter()
                .any(|u| self.catalog.cards[u.top()].stats().prizes > 1),
            _ => false,
        };
        if free
            || self.has_link(a, JetCruise)
            || (self.has_link(a, CottonyCarrier)
                && self.catalog.cards[p.field[0].top()].field_basic())
            || (self.has_link(a, MetalBridge) && self.typed(a, 0, Element::Metal))
            || (self.has_link(a, MoonZone) && self.typed(a, 0, Element::Psychic))
        {
            return usize::MAX;
        }
        2 * (1..p.field.len())
            .filter(|&i| self.link(a, i) == Some(BenchPath))
            .count()
    }
    pub(super) fn link_defense(&self, a: usize, i: usize) -> u16 {
        use Link::*;
        let target = &self.catalog.cards[self.seats[a].field[i].top()];
        let mut stone = false;
        let mut n = 0;
        for j in 0..self.seats[a].field.len() {
            match self.link(a, j) {
                Some(ArmorTeam) => n += 10,
                Some(MetalArmor) if self.typed(a, i, Element::Metal) => n += 20,
                Some(StevenArmor) if j > 0 && target.affiliation("大吾的", "Steven") => {
                    stone = true
                }
                _ => {}
            }
        }
        let unit = &self.seats[a].field[i];
        match self.link(a, i) {
            Some(HighDensityArmor) if unit.damage == 0 => n += 60,
            Some(ThickFat)
                if self.of_type(1 - a, self.attacker_slot(), Element::Fire)
                    || self.of_type(1 - a, self.attacker_slot(), Element::Water) =>
            {
                n += 30
            }
            Some(RockArmor) if !unit.energy.is_empty() => n += 30,
            Some(SolidShell) => n += 30,
            Some(CrimsonArmor) if unit.damage == 0 => n += 80,
            _ => {}
        }
        if target.basic()
            && target.stats().element == Element::Colorless
            && self.has_link(a, CurlyWall)
            && self.seats[a]
                .field
                .iter()
                .filter(|u| {
                    matches!(
                        self.catalog.cards[u.top()].name.as_str(),
                        "爆炸头水牛" | "Bouffalant"
                    )
                })
                .count()
                >= 2
        {
            n += 60
        }
        if self.has_link(a, TundraWall) && self.typed(a, i, Element::Water) {
            n += 50;
        }
        n + 30 * u16::from(stone)
    }
    pub(super) fn link_blocks(&self, a: usize, i: usize) -> bool {
        if self.full_shield(a, i) || (i > 0 && self.link(a, 0) == Some(Link::BadWeather)) {
            return true;
        }
        if (1..self.seats[a].field.len()).any(|j| self.link(a, j) == Some(Link::AncientBulwark))
            && self.power_units(1 - a, self.attacker_slot(), None) <= 2
        {
            return true;
        }
        let source =
            self.catalog.cards[self.seats[1 - a].field[self.attacker_slot()].top()].stats();
        match self.link(a, i) {
            Some(Link::MimicBarrier) => {
                self.power_units(a, i, None) == self.power_units(1 - a, self.attacker_slot(), None)
            }
            Some(Link::Insulator) => source.element == Element::Lightning,
            Some(Link::TailArmor) => source.prizes > 1 && source.evolves_from.is_none(),
            Some(Link::PreventEx) => source.prizes > 1,
            Some(Link::FireGuard) => self.of_type(1 - a, self.attacker_slot(), Element::Fire),
            Some(Link::BenchGuard) => i != 0,
            _ => false,
        }
    }
    pub(super) fn link_bonus(&self, a: usize) -> u16 {
        use Link::*;
        let attacker = self.attacker_slot();
        let c = &self.catalog.cards[self.seats[a].field[attacker].top()];
        let s = c.stats();
        let mut n = 0;
        let mut hop = false;
        for i in 0..self.seats[a].field.len() {
            match self.link(a, i) {
                Some(SupremeOverlord) if i == attacker => {
                    n += 30 * 6u16.saturating_sub(self.seats[1 - a].prizes.len() as u16)
                }
                Some(SynchroPulse)
                    if i == attacker
                        && self.seats[a].hand.len() == self.seats[1 - a].hand.len() =>
                {
                    n += 80
                }
                Some(ExcitedPower)
                    if i == attacker && self.has_mega(a, Some(Element::Darkness)) =>
                {
                    n += 120
                }
                Some(RoyalCheer) => n += 20,
                Some(CompoundEyes) if i == attacker && self.power(1 - a, 0).is_some() => n += 50,
                Some(AngerPoint) if i == attacker && self.seats[a].field[attacker].damage >= 20 => {
                    n += 120
                }
                Some(BoneCheer) if i > 0 && matches!(c.name.as_str(), "嘎啦嘎啦" | "Marowak") => {
                    n += 30
                }
                Some(CobaltCommand)
                    if s.future && !matches!(c.name.as_str(), "铁头壳ex" | "Iron Crown ex") =>
                {
                    n += 20
                }
                Some(PrimalKnowledge)
                    if !self.catalog.cards[self.seats[1 - a].field[0].top()].basic() =>
                {
                    n += 30
                }
                Some(SunBoost) if matches!(s.element, Element::Grass | Element::Fire) => n += 20,
                Some(BasicBoost) if c.basic() => n += 30,
                Some(FireBoost) if self.of_type(a, attacker, Element::Fire) && !c.basic() => {
                    n += 10
                }
                Some(FightingBoost) if self.of_type(a, attacker, Element::Fighting) => n += 30,
                Some(CynthiaBoost) if c.affiliation("竹兰的", "Cynthia") => n += 30,
                Some(HopBoost) if c.affiliation("赫普的", "Hop") => hop = true,
                Some(DarkPower) if i == attacker && self.typed(a, attacker, Element::Darkness) => {
                    n += 100
                }
                _ => {}
            }
        }
        n + 30 * u16::from(hop)
            + self.seats[a].song_bonus
            + 120 * u16::from(self.seats[a].field[attacker].heart_boost == self.turn)
    }
    pub(super) fn link_penalty(&self, a: usize) -> u16 {
        let mut n = self.seats[a].field[self.attacker_slot()]
            .status
            .weakened
            .filter(|&(_, end)| end >= self.turn)
            .map_or(0, |(n, _)| n);
        if self.bench_attacker.is_none()
            && !self.seats[1 - a].promote
            && self.power(1 - a, 0) == Some(Power::JawFossil)
        {
            n += 30
        }
        if self.bench_attacker.is_some() || !self.ability_target(a, 0) {
            return n;
        }
        for j in 0..self.seats[1 - a].field.len() {
            match self.link(1 - a, j) {
                Some(Link::IntimidatingFang) if j == 0 => n += 30,
                Some(Link::LonelyGaze) if j == 0 => n += 20,
                Some(Link::ToolPenalty) if self.seats[a].field[0].tool.is_some() => n += 20,
                _ => {}
            }
        }
        n
    }
    pub(super) fn weakness_factor(&self) -> u16 {
        if self.has_link(self.actor, Link::AncientLaw) {
            return 4;
        }
        if (0..2)
            .any(|a| self.has_link(a, Link::TripleWeakness) && self.named(a, "电萤虫", "Volbeat"))
        {
            3
        } else {
            2
        }
    }
    pub(super) fn ace_locked(&self, a: usize) -> bool {
        self.seats[1 - a]
            .field
            .iter()
            .enumerate()
            .any(|(j, u)| u.tool.is_some() && self.link(1 - a, j) == Some(Link::AceLock))
    }
    pub(super) fn attack_blocked_by_hp(&self, a: usize) -> bool {
        match self.link(a, 0) {
            Some(Link::RestrictedActivation) if self.seats[a].hand.len() < 10 => return true,
            Some(Link::Lazy)
                if !self.seats[1 - a]
                    .field
                    .iter()
                    .any(|u| self.catalog.cards[u.top()].stats().prizes > 1) =>
            {
                return true
            }
            Some(Link::PowerSaver)
                if self.seats[a]
                    .field
                    .iter()
                    .filter(|u| self.catalog.cards[u.top()].affiliation("火箭队的", "Team Rocket"))
                    .count()
                    < 4 =>
            {
                return true
            }
            _ => {}
        }
        self.ability_target(a, 0)
            && self.has_link(1 - a, Link::LowHpLock)
            && self.hp(a, 0).saturating_sub(self.seats[a].field[0].damage) <= 40
    }
}

impl Game<'_> {
    // These choices are based on the board, the acting hand and zone sizes.
    // No lookahead into the deck is used to decide whether a search can start.
    pub(super) fn link_actions(&self, link: Link, slot: usize, out: &mut Vec<Action>) {
        use Link::*;
        let a = self.actor;
        let p = &self.seats[a];
        let u = &p.field[slot];
        let cards = &self.catalog.cards;
        let mut add = |target: usize, index| {
            if matches!(
                link,
                FireFlow
                    | WaterFlow
                    | ElectricFlow
                    | StoneArms
                    | HandCharge
                    | PsyDraw
                    | Trio
                    | TherapyAttach
            ) && (p.field[target].status.no_attach_until == self.turn
                || link == TherapyAttach && p.locks.venue_special == self.turn)
            {
                return;
            }

            out.push(Action::Power {
                slot,
                source: 0,
                target,
                index,
                count: 0,
            })
        };
        let deck = !p.deck.is_empty();
        let first_basic = |e| {
            p.hand
                .iter()
                .position(|&i| matches!(cards[i].kind,Kind::Energy(ty) if ty==e))
        };
        match link {
            TherapyAttach => {
                if let Some(i) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Special(Special::Therapy)))
                {
                    for j in 0..p.field.len() {
                        add(j, i)
                    }
                }
            }
            DrawOne | FindVenue | FindCynthia | TopThree | TopDragon | MetalMaker if deck => {
                add(0, 0)
            }
            FindEvolution if deck && !u.energy.is_empty() => add(0, 0),
            DualEngine
                if deck
                    && p.field.iter().any(|u| {
                        matches!(
                            cards[u.top()].stats().element,
                            Element::Psychic | Element::Metal
                        )
                    }) =>
            {
                add(0, 0)
            }
            DrawToFive | SwapTop
                if (link == DrawToFive && p.hand.len() <= 5) || (link == SwapTop && deck) =>
            {
                for (i, id) in p.hand.iter().enumerate() {
                    if !p.hand[..i].contains(id) {
                        add(0, i)
                    }
                }
            }
            DrawDiscard if deck && p.hand.len() < 6 => {
                if let Some(i) = u
                    .energy
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Lightning)))
                {
                    add(0, i)
                }
            }
            BottomDraw if deck || !p.hand.is_empty() => add(0, 0),
            Cycle if deck && self.named(a, "太阳岩", "Solrock") => {
                if let Some(i) = first_basic(Element::Fighting) {
                    add(0, i)
                }
            }
            BurnCost
                if self.ability_target(1 - a, 0) && !self.seats[1 - a].field[0].status.burned =>
            {
                if let Some(i) = first_basic(Element::Fire) {
                    add(0, i)
                }
            }
            ActiveHeal | EvolutionHeal | SelfHeal
                if p.field[0].damage > 0 && self.can_heal(a, 0) =>
            {
                if (link != EvolutionHeal || !cards[p.field[0].top()].basic())
                    && (link != SelfHeal || slot == 0)
                {
                    add(0, 0)
                }
            }
            GrassHeal if self.typed(a, slot, Element::Grass) => {
                for (j, v) in p.field.iter().enumerate() {
                    if v.damage > 0 && self.can_heal(a, j) {
                        add(j, 0)
                    }
                }
            }
            RecoverSmall if slot == 0 && p.field.len() < self.capacity(a) => {
                for (i, &id) in p.discard.iter().enumerate() {
                    if !p.discard[..i].contains(&id)
                        && cards[id].basic()
                        && cards[id].stats().hp <= 70
                    {
                        add(0, i)
                    }
                }
            }
            ForceSwitch if slot == 0 && self.can_force_switch(1 - a) => add(0, 0),
            Dynamo | Generator | RockHeal => {
                let e = if link == RockHeal {
                    Element::Fighting
                } else {
                    Element::Lightning
                };
                if let Some(index) = p
                    .discard
                    .iter()
                    .position(|&i| matches!(cards[i].kind,Kind::Energy(ty) if ty==e))
                {
                    for j in usize::from(link == Dynamo)..p.field.len() {
                        add(j, index)
                    }
                }
            }
            Trio => {
                let e = cards[u.top()].stats().element;
                if self.named(a, "急冻鸟", "Articuno")
                    && self.named(a, "闪电鸟", "Zapdos")
                    && self.named(a, "火焰鸟", "Moltres")
                {
                    if let Some(i) = first_basic(e) {
                        add(slot, i)
                    }
                }
            }
            FireFlow | WaterFlow | ElectricFlow | StoneArms | HandCharge | PsyDraw => {
                for (i, &id) in p.hand.iter().enumerate() {
                    let Kind::Energy(e) = cards[id].kind else {
                        continue;
                    };
                    if p.hand[..i].contains(&id) {
                        continue;
                    }
                    for (j, v) in p.field.iter().enumerate() {
                        let dest = &cards[v.top()];
                        let ok = match link {
                            FireFlow => e == Element::Fire,
                            WaterFlow => e == Element::Water,
                            ElectricFlow => {
                                e == Element::Lightning && dest.affiliation("奇树的", "Iono")
                            }
                            StoneArms => e == Element::Fighting && self.of_type(a, j, e),
                            PsyDraw => e == Element::Psychic && j > 0,
                            _ => true,
                        };
                        if ok {
                            add(j, i)
                        }
                    }
                }
            }
            _ => self.extra_link_actions(link, slot, out),
        }
    }
    pub(super) fn use_link(&mut self, link: Link, slot: usize, target: usize, index: usize) {
        use Link::*;
        let a = self.actor;
        let triggers = if matches!(
            link,
            FireFlow
                | WaterFlow
                | ElectricFlow
                | StoneArms
                | HandCharge
                | PsyDraw
                | Trio
                | TherapyAttach
        ) {
            self.hand_attachment_effects(a, target)
        } else {
            Default::default()
        };
        let can_heal = link == RockHeal && self.can_heal(a, target);
        let p = &mut self.seats[a];
        match link {
            DrawOne => p.draw(1),
            DrawToFive => {
                p.deck.insert(0, p.hand.remove(index));
                p.draw(5 - p.hand.len())
            }
            SwapTop => std::mem::swap(&mut p.hand[index], p.deck.last_mut().unwrap()),
            DrawDiscard => {
                p.discard_energy(slot, &[index]);
                p.draw(6 - p.hand.len())
            }
            BottomDraw => {
                p.hand.shuffle(&mut self.rng);
                p.deck.splice(..0, p.hand.drain(..));
                p.draw(1)
            }
            Cycle => {
                p.discard.push(p.hand.remove(index));
                p.draw(3)
            }
            BurnCost => {
                p.discard.push(p.hand.remove(index));
                self.seats[1 - a].field[0].status.burned = true
            }
            ActiveHeal | EvolutionHeal | GrassHeal | SelfHeal => {
                let n = match link {
                    SelfHeal => 50,
                    GrassHeal => 30,
                    _ => 20,
                };
                p.field[target].heal(n, self.turn)
            }
            FindVenue | FindEvolution | FindCynthia => {
                let filter = match link {
                    FindVenue => Trainer::FindStadium,
                    FindCynthia => Trainer::FindCynthia,
                    _ => Trainer::Jacq,
                };
                self.search_for(filter, 1);
                return;
            }
            RecoverSmall => p.field.push(Unit::new(p.discard.remove(index), self.turn)),
            ForceSwitch => {
                self.actor = 1 - a;
                self.defer(Pending::Blower);
                return;
            }
            Dynamo | Generator | RockHeal => {
                let holder = &mut p.field[target];
                holder.energy.push(p.discard.remove(index));
                if can_heal {
                    holder.heal(30, self.turn)
                }
            }
            FireFlow | WaterFlow | ElectricFlow | StoneArms | HandCharge | PsyDraw | Trio
            | TherapyAttach => {
                p.field[target].energy.push(p.hand.remove(index));
                p.field[target].hand_attached(triggers, self.turn);
                if link == PsyDraw {
                    p.draw(2)
                }
            }
            MetalMaker | DualEngine | TopDragon | TopThree => {
                let n = match link {
                    MetalMaker => 4,
                    TopDragon => 6,
                    TopThree => 3,
                    _ => 0,
                };
                self.defer(Pending::Ability(link, n));
                return;
            }
            _ => return self.extra_use(link, slot, target, index),
        }
        self.settle_main()
    }
}
