//! Continuous modifiers are evaluated for the holder at the moment of use.
//! A damage rule is captured before mutable attack resolution. Placing counters
//! and taking damage outside of an attack must never use this path.
use crate::game::*;
use Link::*;

pub(in crate::game) struct DamageRule {
    pub(in crate::game) link: Option<Link>,
    own_turn: bool,
    dodge: bool,
    remaining: u16,
}

impl DamageRule {
    pub(in crate::game) fn resolve(
        self,
        damage: u16,
        bypass: bool,
        rng: &mut ChaCha8Rng,
        coins: &mut Coins,
    ) -> u16 {
        if self.prevents(damage, bypass, rng, coins) {
            return 0;
        }
        self.after_survival(damage, rng, coins)
    }
    pub(in crate::game) fn prevents(
        &self,
        damage: u16,
        bypass: bool,
        rng: &mut ChaCha8Rng,
        coins: &mut Coins,
    ) -> bool {
        damage == 0
            || !bypass
                && ((self.link == Some(HardShell) && damage >= 200)
                    || self.dodge && defense_flip(rng, coins, self.own_turn))
    }
    pub(in crate::game) fn after_survival(
        self,
        damage: u16,
        rng: &mut ChaCha8Rng,
        coins: &mut Coins,
    ) -> u16 {
        if damage >= self.remaining
            && self.remaining > 0
            && (self.link == Some(Sturdy)
                || self.link == Some(Guts) && defense_flip(rng, coins, self.own_turn))
        {
            return self.remaining.saturating_sub(10);
        }
        damage
    }
}

impl Game<'_> {
    pub(in crate::game) fn link_count(&self, a: usize, link: Link) -> usize {
        self.power_slots(a, Power::Link(link)).count()
    }
    pub(in crate::game) fn power_units(
        &self,
        a: usize,
        i: usize,
        element: Option<Element>,
    ) -> usize {
        let u = &self.seats[a].field[i];
        special::typed_units(
            &self.catalog.cards,
            &u.energy,
            self.holder(a, u),
            element.unwrap_or(Element::Colorless),
        )
    }
    fn any_special(&self, a: usize, i: usize) -> bool {
        self.seats[a].field[i]
            .energy
            .iter()
            .any(|&id| matches!(self.catalog.cards[id].kind, Kind::Special(_)))
    }
    pub(in crate::game) fn full_shield(&self, a: usize, i: usize) -> bool {
        if self.turn > 0
            && self.current() != a
            && self.seats[a].field[i].acerola_until == self.turn
            && self.seats[1 - a]
                .field
                .get(self.attacker_slot())
                .is_some_and(|u| self.catalog.cards[u.top()].stats().prizes > 1)
        {
            return true;
        }
        if i > 0 && self.has_link(a, SphericalShield) {
            return true;
        }
        match self.link(a, i) {
            Some(Scales) => {
                self.catalog.cards[self.seats[1 - a].field[self.attacker_slot()].top()]
                    .stats()
                    .tera
            }
            Some(MightyShell) => self.any_special(1 - a, self.attacker_slot()),
            _ => false,
        }
    }
    pub(in crate::game) fn damage_rule(&self, a: usize, i: usize) -> DamageRule {
        let u = &self.seats[a].field[i];
        let link = self.link(a, i);
        let dodge = match link {
            Some(Dodge) => true,
            Some(Stagger) => u.status.special == Some(Condition::Confused),
            Some(AdrenaPheromone) => self.typed(a, i, Element::Darkness),
            _ => false,
        };
        let remaining = match link {
            Some(Sturdy) if u.damage == 0 => self.hp(a, i),
            Some(Guts) => self.hp(a, i).saturating_sub(u.damage),
            _ => 0,
        };
        DamageRule {
            link,
            own_turn: a == self.current(),
            dodge,
            remaining,
        }
    }
    pub(in crate::game) fn has_mega(&self, a: usize, element: Option<Element>) -> bool {
        self.seats[a].field.iter().enumerate().any(|(i, u)| {
            self.catalog.cards[u.top()].stats().prizes == 3
                && element.is_none_or(|e| self.of_type(a, i, e))
        })
    }
    pub(in crate::game) fn ability_hp(&self, a: usize, i: usize) -> u16 {
        let units = |e| self.power_units(a, i, Some(e)) as u16;
        match self.link(a, i) {
            Some(TyrannicallyGutsy) if self.any_special(a, i) => 150,
            Some(ExpandingBody) if self.any_special(a, i) => 100,
            Some(IronNutrition) if units(Element::Metal) >= 3 => 100,
            Some(GrowingTall) if units(Element::Grass) >= 6 => 250,
            Some(Tumbleweed) => 50 * 6u16.saturating_sub(self.seats[1 - a].prizes.len() as u16),
            Some(MasterArts) => 40 * units(Element::Fighting),
            _ => 0,
        }
    }
    pub(in crate::game) fn ability_cost(
        &self,
        a: usize,
        name: &str,
        cost: &mut Vec<Element>,
    ) -> usize {
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let link = self.link(a, 0);
        match link {
            Some(Bubbles) if self.has_tera(a) && matches!(name, "舍身冲撞" | "Double-Edge") => {
                *cost = vec![Element::Psychic]
            }
            Some(AntiPlasma)
                if matches!(name, "三重冰霜" | "Trifrost")
                    && q.discard.iter().any(|&id| {
                        cards[id].name.contains("阿克罗玛") || cards[id].name.contains("Colress")
                    }) =>
            {
                *cost = vec![Element::Colorless]
            }
            _ => {}
        }
        if self.ability_target(a, 0) && self.link(1 - a, 0) == Some(AttackTax) {
            cost.push(Element::Colorless)
        }
        match link {
            Some(SnipersEye) if q.hand.len() == 4 => 60,
            Some(IncarnateSolidarity)
                if self.named(a, "龙卷云", "Tornadus")
                    && self.named(a, "雷电云", "Thundurus")
                    && self.named(a, "土地云", "Landorus")
                    && self.named(a, "眷恋云", "Enamorus") =>
            {
                60
            }
            Some(Hustle) => q.field.len().saturating_sub(1),
            Some(PrepWork) => p
                .discard
                .iter()
                .filter(|&&id| matches!(cards[id].name.as_str(), "海岱" | "Kofu"))
                .count(),
            Some(MonkeyTrio)
                if self.named(a, "花椰猿", "Simisage")
                    && self.named(a, "爆香猿", "Simisear")
                    && self.named(a, "冷水猿", "Simipour") =>
            {
                60
            }
            _ => 0,
        }
    }
}

impl Game<'_> {
    pub(in crate::game) fn trainer_protected(&self, a: usize, i: usize, supporter: bool) -> bool {
        if self.mimicking {
            return self.protected(a, i);
        }
        self.link(a, i) == Some(Unnerve)
            || (supporter
                && (self.link(a, 0) == Some(WideWall)
                    || (i > 0
                        && self.link(a, 0) == Some(PrincessCurtain)
                        && self.catalog.cards[self.seats[a].field[i].top()]
                            .stats()
                            .printed_basic)
                    || self.power(a, i) == Some(Power::SailFossil)))
    }
    pub(in crate::game) fn return_locked(&self, a: usize) -> bool {
        self.has_link(1 - a, Lifeboat)
    }
    pub(in crate::game) fn recycle_locked(&self, a: usize) -> bool {
        !self.mimicking && self.has_link(1 - a, SandHide)
    }
    pub(in crate::game) fn recovery_locked(&self, a: usize) -> bool {
        !self.mimicking && self.has_link(1 - a, SlimeColony)
    }
    pub(in crate::game) fn attach_health(&self, a: usize, i: usize) -> u16 {
        if self.link(a, 0) == Some(AutoHeal) && self.can_heal(a, i) {
            90
        } else {
            0
        }
    }
    pub(in crate::game) fn venue_for(&self, a: usize) -> Option<Stadium> {
        let venue = self.venue()?;
        if self.named(a, "太阳岩", "Solrock")
            && self.seats[a].field.iter().enumerate().any(|(i, u)| {
                self.catalog.cards[u.top()].stats().power == Some(Power::Link(NewMoon))
                    && self.link(a, i) == Some(NewMoon)
            })
        {
            None
        } else {
            Some(venue)
        }
    }
    pub(in crate::game) fn counter_protected(&self, a: usize, i: usize) -> bool {
        self.cage_shields(a, i)
            || self.protected(a, i)
            || (i > 0
                && self.has_link(a, StellarVeil)
                && self.catalog.cards[self.seats[1 - a].field[0].top()].basic())
    }
    pub(in crate::game) fn secondary_type(&self, a: usize, i: usize) -> Option<Element> {
        let u = &self.seats[a].field[i];
        let printed = self.catalog.cards[u.top()].stats().element;
        match self.link(a, i) {
            Some(DoubleType) => Some(if printed == Element::Fighting {
                Element::Psychic
            } else {
                Element::Fighting
            }),
            Some(DualType) => Some(if printed == Element::Fire {
                Element::Grass
            } else {
                Element::Fire
            }),
            Some(DualCore)
                if u.tool.is_some_and(|id| {
                    matches!(self.catalog.cards[id].kind, Kind::Tool(Tool::Future))
                }) =>
            {
                Some(if printed == Element::Metal {
                    Element::Fighting
                } else {
                    Element::Metal
                })
            }
            _ => None,
        }
    }
    pub(in crate::game) fn of_type(&self, a: usize, i: usize, e: Element) -> bool {
        self.catalog.cards[self.seats[a].field[i].top()]
            .stats()
            .element
            == e
            || self.secondary_type(a, i) == Some(e)
    }
}

impl Status {
    pub(in crate::game) fn on_evolution(&mut self, preserve_poison: bool) {
        let old = *self;
        *self = Self::default();
        if old.valley && old.special == Some(Condition::Confused) {
            self.special = old.special;
            self.valley = true
        }
        if preserve_poison && old.poisoned {
            self.poisoned = true;
            self.poison_extra = old.poison_extra;
        }
    }
}
impl Game<'_> {
    pub(in crate::game) fn can_enter_normally(&self, c: &Card) -> bool {
        !matches!(&c.kind,Kind::Pokemon(s) if s.power==Some(Power::Link(HeroSpirit)))
    }
    pub(in crate::game) fn hand_mon_allowed(&self, a: usize, c: &Card) -> bool {
        if !self.can_enter_normally(c) {
            return false;
        }
        !(self.link(1 - a, 0) == Some(GlaringEyes)
            && c.stats().power.is_some()
            && !c.affiliation("火箭队的", "Team Rocket"))
    }
    pub(in crate::game) fn bench_from_hand(&self, a: usize, c: &Card) -> bool {
        if self.turn == 0 {
            return c.opening_role().can_place(self.seats[a].field.is_empty());
        }
        if !matches!(c.kind, Kind::Pokemon(_)) || !self.hand_mon_allowed(a, c) {
            return false;
        }
        let foe = &self.seats[1 - a];
        c.basic()
            || match c.stats().power {
                Some(Power::Link(ExcitedDive)) => self.has_mega(a, Some(Element::Colorless)),
                Some(Power::Link(EmergencySpin)) => foe
                    .field
                    .iter()
                    .any(|u| self.catalog.cards[u.top()].stats().stage2),
                Some(Power::Link(SwellingFlash)) => self.seats[a].prizes.len() > foe.prizes.len(),
                _ => false,
            }
    }
}

impl Power {
    /// Includes an opponent's continuous Ability suppression (official
    /// Luminous Wing vs Initialization ruling), but not our own effects.
    pub(in crate::game) fn ignores_opposing_abilities(self) -> bool {
        matches!(
            self,
            Power::AmberFossil | Power::Link(HideSneak | LuminousWing)
        )
    }
}

impl Game<'_> {
    /// Targets of an opposing Pokémon's ability, independent of attack,
    /// item and supporter immunity. The source's own field is unaffected.
    pub(in crate::game) fn ability_target(&self, owner: usize, slot: usize) -> bool {
        self.seats[owner].field.get(slot).is_some_and(|_| {
            !self
                .power(owner, slot)
                .is_some_and(Power::ignores_opposing_abilities)
        })
    }
    pub(in crate::game) fn ability_switch(&self, owner: usize, slot: usize) -> bool {
        slot > 0 && self.ability_target(owner, 0) && self.ability_target(owner, slot)
    }
    pub(in crate::game) fn can_force_switch(&self, owner: usize) -> bool {
        (1..self.seats[owner].field.len()).any(|i| self.ability_switch(owner, i))
    }
}

fn defense_flip(rng: &mut ChaCha8Rng, coins: &mut Coins, own_turn: bool) -> bool {
    coins.defensive.push(coins.events.len());
    // Psyduck limits the attacking player's flips, never the defender's.
    if own_turn {
        return flip_coin(rng, coins, false);
    }
    let forced = std::mem::take(&mut coins.forced);
    let heads = flip_coin(rng, coins, false);
    coins.forced = forced;
    heads
}
