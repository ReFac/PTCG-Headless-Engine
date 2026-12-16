use super::*;
impl Seat {
    pub(super) fn take_pair(&mut self, left: usize, right: usize) -> (usize, usize) {
        let first = self.hand.remove(left);
        let second = self.hand.remove(right - usize::from(left < right));
        (first, second)
    }
}
impl Game<'_> {
    pub(super) fn legendary_stadium(&self) -> bool {
        self.stadium.is_some_and(|(_, id)| {
            self.stadium_partner
                .is_some_and(|other| self.catalog.cards[id].pairs_with(&self.catalog.cards[other]))
        })
    }
    pub(super) fn venue(&self) -> Option<Stadium> {
        let (_, id) = self.stadium?;
        let Kind::Stadium(v) = self.catalog.cards[id].kind else {
            unreachable!()
        };
        if self.catalog.cards[id].stadium_half.is_some() && !self.legendary_stadium() {
            return None;
        }
        Some(v)
    }
    pub(super) fn tool(&self, a: usize, i: usize) -> Option<Tool> {
        if self.venue() == Some(Stadium::Tower) {
            return None;
        }
        let id = self.seats[a].field[i].tool?;
        let Kind::Tool(t) = self.catalog.cards[id].kind else {
            unreachable!()
        };
        Some(t)
    }
    /// Only these four effects can disable an opposing Active suppressor
    /// in the two supported pools. All four are non-Colorless Basics.
    fn silences(&self, source: usize, power: Power, owner: usize, slot: usize) -> bool {
        let unit = &self.seats[owner].field[slot];
        let card = &self.catalog.cards[unit.top()];
        let stats = card.stats();
        if source != owner && stats.power.is_some_and(Power::ignores_opposing_abilities) {
            return false;
        }
        match power {
            Power::Lock => card.field_basic() && stats.power != Some(Power::Lock),
            Power::Flutter => {
                source != owner
                    && slot == 0
                    && !self.seats[owner].promote
                    && stats.power != Some(Power::Flutter)
            }
            Power::Link(Link::Initialization) => stats.has_rule_box && !stats.future,
            Power::Link(Link::CursedLand) => {
                source != owner && unit.damage > 0 && stats.prizes == 1
            }
            _ => false,
        }
    }
    fn active_suppressors(&self) -> [Option<Power>; 2] {
        let mut locks = [0, 1].map(|a| {
            let p = &self.seats[a];
            if p.promote {
                return None;
            }
            self.catalog.cards[p.field.first()?.top()]
                .stats()
                .power
                .filter(|power| {
                    matches!(
                        power,
                        Power::Lock
                            | Power::Flutter
                            | Power::Link(Link::CursedLand | Link::Initialization)
                    )
                })
        });
        if let [Some(x), Some(y)] = locks {
            let blocks = [self.silences(0, x, 1, 0), self.silences(1, y, 0, 0)];
            let winner = match blocks {
                [false, false] => return locks,
                [true, false] => 0,
                [false, true] => 1,
                [true, true] => {
                    // Official Klefki Q&A: a pre-existing Ability applies first.
                    // At setup the player going first wins the simultaneous reveal.
                    let live = self.seats.each_ref().map(|p| p.field[0].suppression_live);
                    if live[0] == live[1] {
                        self.first
                    } else {
                        usize::from(live[1])
                    }
                }
            };
            locks[1 - winner] = None;
        }
        locks
    }
    pub(super) fn remember_suppression(&mut self) {
        if self.turn == 0 {
            return;
        }
        let active = self.active_suppressors();
        for (seat, lock) in self.seats.iter_mut().zip(active) {
            if let Some(u) = seat.field.first_mut() {
                u.suppression_live = lock.is_some();
            }
        }
    }
    fn passive(&self, a: usize, i: usize) -> Option<Power> {
        let c = &self.catalog.cards[self.seats[a].field[i].top()];
        let s = c.stats();
        let power = s.power?;
        if self
            .active_suppressors()
            .into_iter()
            .enumerate()
            .any(|(owner, lock)| lock.is_some_and(|l| self.silences(owner, l, a, i)))
        {
            return None;
        }
        if (s.evolves_from.is_some() && self.venue() == Some(Stadium::Pyroduct)
            || s.element == Element::Colorless && self.venue() == Some(Stadium::Watch))
            && self.venue_for(a).is_some()
        {
            return None;
        }
        // Only a currently functioning Gastrodon/Spiritomb can silence other
        // Pokémon. Their own printed stages fall outside their target sets.
        let source_in_play = |link: Link, bench_only: bool| {
            self.seats.iter().enumerate().any(|(owner, seat)| {
                seat.field
                    .iter()
                    .enumerate()
                    .skip(usize::from(bench_only && !seat.promote))
                    .any(|(slot, u)| {
                        let src = &self.catalog.cards[u.top()];
                        let effect = Power::Link(link);
                        let outside_target = if bench_only {
                            !src.stats().stage2
                        } else {
                            !src.name.ends_with('V')
                        };
                        outside_target
                            && src.stats().power == Some(effect)
                            && self.passive(owner, slot) == Some(effect)
                    })
            })
        };
        if s.stage2 && (i != 0 || self.seats[a].promote) && source_in_play(Link::BenchSilence, true)
            || c.basic() && c.name.ends_with('V') && source_in_play(Link::Fettered, false)
        {
            return None;
        }
        Some(power)
    }
    pub(super) fn power(&self, a: usize, i: usize) -> Option<Power> {
        // Face-down starters cannot enable or suppress either player's effects.
        if self.turn == 0 {
            return None;
        }
        let power = self.passive(a, i)?;
        if matches!(
            power,
            Power::Bomb | Power::Magnet | Power::Link(Link::ExplosiveEnergy)
        ) && (0..2).any(|p| {
            (0..self.seats[p].field.len()).any(|j| self.passive(p, j) == Some(Power::Damp))
        }) {
            return None;
        }
        Some(power)
    }
    pub(super) fn hp(&self, a: usize, i: usize) -> u16 {
        let s = self.catalog.cards[self.seats[a].field[i].top()].stats();
        if self.turn == 0 {
            // Face-down Pokémon have no continuous effects during setup.
            return s.hp;
        }
        let plus = self
            .active_tools(a, i)
            .map(|t| match Some(t) {
                Some(Tool::Charm) if s.evolves_from.is_none() => 50,
                Some(Tool::Ancient) if s.ancient => 60,
                _ => 0,
            })
            .sum::<u16>();
        (s.hp + plus + self.additional_hp(a, i) + self.field_hp(a, i) + self.energy_bonus(a, i))
            .saturating_sub(if s.stage2 && self.venue_for(a) == Some(Stadium::Gravity) {
                30
            } else {
                0
            })
    }
    pub(super) fn retreat(&self, a: usize) -> usize {
        let s = self.catalog.cards[self.seats[a].field[0].top()].stats();
        if s.evolves_from.is_none()
            && (0..self.seats[a].field.len()).any(|i| self.power(a, i) == Some(Power::Skyline))
        {
            return 0;
        }
        if self.free_retreat_energy(a) {
            return 0;
        }
        self.field_retreat(a)
            .saturating_sub(self.link_retreat(a))
            .saturating_sub(usize::from(self.modifier(a, Operation::RetreatDiscount)))
            .saturating_sub(2 * self.tool_count(a, 0, Tool::Balloon))
    }
    pub(super) fn protected(&self, a: usize, i: usize) -> bool {
        if self.seats[a].field[i].status.effect_shield_until >= self.turn {
            return true;
        }
        self.matching_energy(a, i, Element::Fighting, Special::Rocky) > 0
            || self.power(a, i) == Some(Power::Veil)
            || matches!(self.link(a, i), Some(Link::EffectGuard | Link::HideSneak))
            || self.full_shield(a, i)
            || (self.has_link(a, Link::Mycelium) && !self.seats[a].field[i].energy.is_empty())
            || (self.has_link(a, Link::RocketVeil) && {
                let c = &self.catalog.cards[self.seats[a].field[i].top()];
                c.basic() && c.affiliation("火箭队的", "Team Rocket")
            })
            || (i > 0 && self.link(a, i) == Some(Link::BenchGuard))
            || self.seats[a].field[i]
                .energy
                .iter()
                .any(|&id| matches!(self.catalog.cards[id].kind, Kind::Special(Special::Mist)))
    }
    pub(super) fn cleanse(&mut self) {
        for a in 0..2 {
            for i in 0..self.seats[a].field.len() {
                let id = self.seats[a].field[i].top();
                let immune = self.catalog.cards[id].relic().is_some()
                    || self.matching_energy(a, i, Element::Water, Special::Bubbly) > 0
                    || self.tool(a, i) == Some(Tool::Ancient)
                        && self.catalog.cards[id].stats().ancient;
                let therapy = self.seats[a].field[i].energy.iter().any(|&id| {
                    matches!(self.catalog.cards[id].kind, Kind::Special(Special::Therapy))
                });
                let awake = self.power(a, i) == Some(Power::Insomnia);
                let link = self.link(a, i);
                let festival = self.venue_for(a) == Some(Stadium::Festival)
                    && !self.seats[a].field[i].energy.is_empty();
                let s = &mut self.seats[a].field[i].status;
                if link == Some(Link::FireGuard) {
                    s.burned = false
                }
                if link == Some(Link::NoConfusion) && s.special == Some(Condition::Confused) {
                    s.special = None
                }
                if link == Some(Link::StaticPouch) && s.special == Some(Condition::Paralyzed) {
                    s.special = None
                }
                if immune || festival || link == Some(Link::PurifyingSalt) {
                    s.poisoned = false;
                    s.burned = false;
                    s.special = None
                }
                if therapy || (awake && s.special == Some(Condition::Asleep)) {
                    s.special = None
                }
            }
        }
    }
    pub(super) fn blocks_damage(&self, a: usize) -> bool {
        let source = self.catalog.cards[self.seats[a].field[self.attacker_slot()].top()].stats();
        let guard = self.power(1 - a, 0) == Some(Power::Guard)
            && self.power(a, self.attacker_slot()).is_some();
        let status = self.seats[1 - a].field[0].status;
        guard
            || self.neutralized(1 - a, 0)
            || self.future_barrier(1 - a, 0)
            || (status.psy_protection_until == self.turn
                && self.power(a, self.attacker_slot()).is_some())
            || (status.ability_wall_until == self.turn
                && self.power(a, self.attacker_slot()).is_some()
                && !matches!(
                    self.catalog.cards[self.seats[a].field[self.attacker_slot()].top()]
                        .name
                        .as_str(),
                    "花椰猿" | "Simisage"
                ))
            || status.evolution_shield_until == self.turn && source.evolves_from.is_some()
            || status.burned_shield_until == self.turn
                && self.seats[a].field[self.attacker_slot()].status.burned
            || status.damage_shield_until >= self.turn
            || status.ancient_wall_until >= self.turn && source.ancient
            || (status.wall_until >= self.turn && source.evolves_from.is_none())
            || self.link_blocks(1 - a, 0)
            || (self.seats[1 - a].field[0].status.basic_shield_until >= self.turn
                && source.evolves_from.is_none()
                && source.element != Element::Colorless)
    }
    pub(super) fn bonus_damage(&self, a: usize) -> u16 {
        let boost = if self.karate
            && self.catalog.cards[self.seats[1 - a].field[0].top()]
                .stats()
                .prizes
                >= 2
        {
            40
        } else {
            0
        };
        self.modifier(a, Operation::AttackBonus)
            + self.link_bonus(a)
            + self.field_attack(a)
            + self.energy_attack_bonus(a)
            + 30 * self.seats[a].trainer.premium
                * u16::from(self.of_type(a, self.attacker_slot(), Element::Fighting))
            + 80 * u16::from(
                self.seats[a].trainer.gladion
                    && !self.catalog.cards[self.seats[a].field[self.attacker_slot()].top()]
                        .stats()
                        .has_rule_box,
            )
            + boost
            + 30 * u16::from(
                self.seats[a].trainer.kieran
                    && self.catalog.cards[self.seats[1 - a].field[0].top()]
                        .stats()
                        .prizes
                        >= 2,
            )
            + self
                .active_tools(a, self.attacker_slot())
                .map(|t| match Some(t) {
                    Some(Tool::Belt)
                        if self.catalog.cards[self.seats[1 - a].field[0].top()]
                            .stats()
                            .prizes
                            >= 2 =>
                    {
                        50
                    }
                    Some(Tool::Mochi)
                        if self.seats[a].field[self.attacker_slot()].status.poisoned =>
                    {
                        40
                    }
                    _ => 0,
                })
                .sum::<u16>()
    }
    pub(super) fn has_tera(&self, a: usize) -> bool {
        self.seats[a]
            .field
            .iter()
            .any(|u| self.catalog.cards[u.top()].stats().tera)
    }
    pub(super) fn capacity(&self, a: usize) -> usize {
        if self.turn == 0 {
            return 6;
        }
        let foe = &self.seats[1 - a];
        if !foe.promote && !foe.field.is_empty() && self.link(1 - a, 0) == Some(Link::DustField) {
            return 4;
        }
        if self.venue() == Some(Stadium::Cavern) && self.has_tera(a) {
            9
        } else {
            6
        }
    }
    pub(super) fn can_use_stadium(&self) -> bool {
        if self.stadium_used {
            return false;
        }
        let p = &self.seats[self.actor];
        match self.venue() {
            Some(
                v @ (Stadium::Garden
                | Stadium::Surfing
                | Stadium::Prism
                | Stadium::Quarry
                | Stadium::Lumiose),
            ) => self.arena_available(v),
            Some(Stadium::Mesagoza) => !p.deck.is_empty(),
            Some(
                Stadium::Academy | Stadium::CyclingRoad | Stadium::MoonlitHill | Stadium::GrandTree,
            ) => self.available_venue_action(),
            Some(Stadium::Center) => self.supported && self.healable(self.actor),
            Some(Stadium::Fanfare) => self.healable(self.actor),
            Some(Stadium::Factory) => !p.deck.is_empty() && self.rocket_supporter_played(),
            Some(Stadium::City) => p.discard.iter().any(|&id| {
                matches!(
                    self.catalog.cards[id].kind,
                    Kind::Energy(Element::Lightning)
                )
            }),
            Some(Stadium::Town) => !p.deck.is_empty() && p.field.len() < self.capacity(self.actor),
            Some(Stadium::Gym | Stadium::Mall) => !p.deck.is_empty(),
            _ => false,
        }
    }
    pub(super) fn use_stadium(&mut self) {
        self.stadium_used = true;
        match self.venue().unwrap() {
            v @ (Stadium::Garden
            | Stadium::Surfing
            | Stadium::Prism
            | Stadium::Quarry
            | Stadium::Lumiose) => self.open_arena(v),
            Stadium::Mesagoza => {
                if flip_coin(&mut self.rng, &mut self.coins, false) {
                    self.search_for(Trainer::PokeBall, 1)
                }
            }
            venue @ (Stadium::Academy
            | Stadium::CyclingRoad
            | Stadium::MoonlitHill
            | Stadium::GrandTree) => self.open_venue_action(venue),
            Stadium::Center => self.venue_heal(false),
            Stadium::Fanfare => self.venue_heal(true),
            Stadium::Factory => self.seats[self.actor].draw(2),
            Stadium::City => self.defer(Pending::City(2)),
            Stadium::Town => self.search_for(Trainer::FindPlain, 1),
            Stadium::Gym => self.search_for(Trainer::FindMarnie, 1),
            Stadium::Mall => self.search_for(Trainer::FindTools, 1),
            _ => unreachable!(),
        }
    }
    pub(super) fn discard_stadium(&mut self) {
        if let Some((owner, old)) = self.stadium.take() {
            self.seats[owner].discard.push(old);
            self.seats[owner]
                .discard
                .extend(self.stadium_partner.take());
            self.trim_first = owner;
        }
    }
    pub(super) fn replace_stadium(&mut self, hand: usize, partner: Option<usize>) {
        let a = self.actor;
        self.discard_stadium();
        let p = &mut self.seats[a];
        let id = if let Some(right) = partner {
            let (left, right) = p.take_pair(hand, right);
            self.stadium_partner = Some(right);
            left
        } else {
            p.hand.remove(hand)
        };
        p.played.push(id);
        p.played.extend(self.stadium_partner);
        self.stadium = Some((a, id));
        self.stadium_played = true;
        self.stadium_used = false;
        self.settle_main()
    }
    pub(super) fn evolve(&mut self, hand: usize, slot: usize) {
        self.evolve_with_counters(hand, slot, 0)
    }
    pub(super) fn evolve_with_counters(&mut self, hand: usize, slot: usize, damage: u16) {
        let a = self.actor;
        let preserve = self.has_link(1 - a, Link::PoisonSac);
        let p = &mut self.seats[a];
        let u = &mut p.field[slot];
        p.played.push(p.hand[hand]);
        u.stack.push(p.hand.remove(hand));
        u.entered = self.turn;
        u.used = false;
        u.status.on_evolution(preserve);
        u.damage += damage;
        if self.has_link(1 - a, Link::DarkPulse) && self.ability_counter_target(a, slot) {
            self.seats[a].field[slot].damage += 40;
        }
        if self.trigger_link(a, slot, true) {
            return;
        }
        if matches!(self.power(a, slot), Some(Power::Marnie | Power::Infernal))
            && !self.seats[a].deck.is_empty()
        {
            self.defer(Pending::PumpStart(
                self.power(a, slot) == Some(Power::Marnie),
            ))
        } else if self.power(a, slot) == Some(Power::Jewels)
            && self.has_tera(a)
            && !self.seats[a].deck.is_empty()
        {
            self.defer(Pending::Jewels)
        } else {
            self.settle_main()
        }
    }
    pub(super) fn settle_main(&mut self) {
        if self.offer_attachment_order(false) {
            return;
        }
        self.resume = Resume::Main;
        self.phase = Phase::Main;
        self.cleanse();
        self.resolve_knockouts();
        self.advance()
    }
    pub(super) fn discard_unit(&mut self, a: usize, i: usize) {
        let p = &mut self.seats[a];
        let mut u = p.field.remove(i);
        p.discard.append(&mut u.stack);
        p.discard.append(&mut u.energy);
        p.discard.extend(u.take_tools())
    }
}
