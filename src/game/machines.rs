use super::*;
impl Game<'_> {
    pub(super) fn machine_available(&self) -> bool {
        !self.machine_options().is_empty()
    }
    pub(super) fn machine_options(&self) -> Vec<Tool> {
        let a = self.actor;
        let mut out = vec![];
        for t in self.active_tools(a, 0) {
            let cost = match t {
                Tool::CoreMemory
                    if self.catalog.cards[self.seats[a].field[0].top()].name
                        == "Mega Zygarde ex" =>
                {
                    vec![Element::Fighting; 4]
                }
                Tool::RayCap => vec![Element::Colorless],
                Tool::Fluorite => vec![Element::Grass, Element::Water, Element::Psychic],
                Tool::Crisis if self.seats[1 - a].prizes.len() == 1 => vec![Element::Colorless; 3],
                Tool::Ambush => vec![Element::Colorless; 3],
                Tool::Evolution | Tool::Devolution | Tool::Turbo => vec![Element::Colorless],
                _ => continue,
            };
            let test = crate::cards::Attack {
                name: String::new(),
                cost,
                damage: 0,
                effect: Effect::Draw(0),
            };
            if self.quote(0, &test).missing == 0 && !out.contains(&t) {
                out.push(t)
            }
        }
        out
    }
    pub(super) fn machine(&mut self) {
        let options = self.machine_options();
        if options.len() > 1 {
            return self.defer(Pending::Ability(Link::ToolRack, 0));
        }
        self.execute_machine(options[0])
    }
    pub(super) fn execute_machine(&mut self, t: Tool) {
        let a = self.actor;
        if self.seats[a].field[0]
            .status
            .falters(self.turn, &mut self.rng, &mut self.coins)
        {
            self.finish_turn();
            return;
        }
        if self.seats[a].field[0].status.special == Some(Condition::Confused)
            && !flip_coin(&mut self.rng, &mut self.coins, true)
        {
            self.seats[a].field[0].damage += 30 + self.seats[a].field[0].status.confusion_extra;
            self.finish_turn();
            return;
        }
        match t {
            t @ (Tool::Crisis | Tool::Ambush | Tool::Fluorite) => self.use_machine(t),
            Tool::CoreMemory => {
                self.strike_damage(0, 350, false);
                for i in (0..self.seats[a].field[0].energy.len()).rev() {
                    self.discard_for_attack(0, i)
                }
                self.finish_turn()
            }
            Tool::RayCap => self.delta_gift(0),
            Tool::Evolution => self.defer(Pending::MachineEvo(0)),
            Tool::Turbo => self.defer(Pending::Turbo(2)),
            Tool::Devolution => {
                for i in 0..self.seats[1 - a].field.len() {
                    if self.return_locked(1 - a)
                        || self.protected(1 - a, i)
                        || self.seats[1 - a].field[i].status.shield_until >= self.turn
                    {
                        continue;
                    }
                    let preserve = self.has_link(a, Link::PoisonSac);
                    let p = &mut self.seats[1 - a];
                    let u = &mut p.field[i];
                    if u.stack.len() > 1 {
                        p.hand.push(u.stack.pop().unwrap());
                        u.entered = self.turn;
                        u.status.on_evolution(preserve);
                    }
                }
                self.finish_turn()
            }
            _ => unreachable!(),
        }
    }
    pub(super) fn clear_machines(&mut self) {
        // The end-of-turn discard is itself a Tool effect.
        if self.venue() == Some(Stadium::Tower) {
            return;
        }
        let p = &mut self.seats[self.current()];
        for u in &mut p.field {
            let indices = u
                .tools()
                .enumerate()
                .filter_map(|(i, id)| self.catalog.cards[id].is_machine().then_some(i))
                .collect::<Vec<_>>();
            for i in indices.into_iter().rev() {
                p.discard.push(u.remove_tool(i))
            }
        }
    }
    pub(super) fn share_available(&self, a: usize, start: usize) -> bool {
        let p = &self.seats[a];
        (start..p.field.len())
            .any(|i| self.has_tool(a, i, Tool::Share) && p.field[i].damage < self.hp(a, i))
            && p.field[0]
                .energy
                .iter()
                .any(|&id| matches!(self.catalog.cards[id].kind, Kind::Energy(_)))
    }
    pub(super) fn deck_choice(&self) -> bool {
        matches!(
            self.pending,
            Some(
                Pending::Arena(
                    arena::Decision::Fire
                        | arena::Decision::Lightning
                        | arena::Decision::Quarry(_)
                        | arena::Decision::Lumiose
                        | arena::Decision::Delta(_)
                ) | Pending::Equipment(equipment::Event::Hope(..))
                    | Pending::PsychicEnergy(_)
                    | Pending::Process(
                        Technique::Grow
                            | Technique::Charge(_)
                            | Technique::ChargeActive(..)
                            | Technique::Execute(techniques::commands::Command::PsychicAttachment(
                                _
                            ))
                            | Technique::Execute(techniques::commands::Command::Exchange(
                                techniques::commands::Zone::Disguise
                            ))
                            | Technique::Execute(techniques::commands::Command::Plan(
                                techniques::commands::InspectDeck::Stack(_)
                            ))
                            | Technique::Execute(techniques::commands::Command::Take(
                                techniques::commands::Source::Deck,
                                ..
                            ))
                    )
                    | Pending::Ability(Link::CastOffShell | Link::MultiplyingCocoon, 1..)
                    | Pending::Ability(
                        Link::FrilledGenerator
                            | Link::SinisterSurge
                            | Link::GatheringBlossoms
                            | Link::NighttimeManeuvers
                            | Link::ScentCollection,
                        _
                    )
                    | Pending::Ability(Link::Dig, 1..)
                    | Pending::Ability(
                        Link::DualEngine
                            | Link::Electrogenesis
                            | Link::RisingSun
                            | Link::JourneyBond
                            | Link::RocketCall
                            | Link::ShiveryChill
                            | Link::ExplosiveEnergy
                            | Link::EmergencyEvolution,
                        _
                    )
                    | Pending::Ability(Link::Flock | Link::CarryIn | Link::Buzzing, 1..)
                    | Pending::Ability(Link::GoldCoffin | Link::AlertSmoke, _)
                    | Pending::Ability(Link::ZeroToHero, 16..)
                    | Pending::Follow(extra::Follow::Diverse(..) | extra::Follow::Replace)
                    | Pending::MachineEvo(_)
                    | Pending::Turbo(_)
                    | Pending::Pump(..)
                    | Pending::FirePump(..)
            )
        )
    }
    pub(super) fn remove_stadium(&mut self) {
        if self.stadium.is_some() {
            // Resolute Heart vs Calamity Storm: a lethal hit triggers
            // survival using pre-discard HP. Apply the 10 HP result to
            // the new maximum. Losing HP alone cannot trigger survival.
            let saved = self.hit.and_then(|(owner, slot, _)| {
                let u = self.seats[owner].field.get(slot)?;
                (u.survived_hit && u.damage + 10 == self.hp(owner, slot)).then_some((owner, slot))
            });
            self.discard_stadium();
            self.cleanse();
            if let Some((owner, slot)) = saved {
                let hp = self.hp(owner, slot);
                self.seats[owner].field[slot].damage = hp.saturating_sub(10);
            }
        }
    }
    pub(super) fn has_power(&self, owner: usize, power: Power) -> bool {
        self.power_slots(owner, power).next().is_some()
    }
    // Suppression can disable the printed ability, but never grant another one.
    pub(super) fn power_slots(&self, a: usize, power: Power) -> impl Iterator<Item = usize> + '_ {
        let field = &self.seats[a].field;
        (0..field.len()).filter(move |&i| {
            self.catalog.cards[field[i].top()].stats().power == Some(power)
                && self.power(a, i) == Some(power)
        })
    }
    // Direct bench damage can be reduced or prevented. Counter placement
    // follows its own effect path and must not mark a damage knockout.
    pub(super) fn hit_bench(&mut self, owner: usize, slot: usize, amount: u16) {
        debug_assert!(slot > 0);
        let s = self.catalog.cards[self.seats[owner].field[slot].top()].stats();
        if self.future_barrier(owner, slot)
            || self.matching_energy(owner, slot, Element::Darkness, Special::Shadowy) > 0
            || self.neutralized(owner, slot)
            || self.link_blocks(owner, slot)
            || self.catalog.cards[self.seats[owner].field[slot].top()].relic()
                == Some(equipment::Relic::Plume)
            || s.tera
            || (s.prizes == 1 && self.has_power(owner, Power::Flower))
        {
            return;
        }
        let band = self.tool_count(owner, slot, Tool::Band) as u16
            * u16::from(s.evolves_from.is_some() && !s.stage2);
        let amount = amount
            .saturating_sub(self.link_penalty(1 - owner))
            .saturating_sub(self.armor(owner, slot))
            .saturating_sub(self.field_defense(owner, slot));
        let damage = amount.saturating_sub(30 * band);
        let damage = self.protection(owner, slot).apply(
            &mut self.seats[owner],
            slot,
            damage,
            false,
            &mut self.rng,
            &mut self.coins,
        );
        if damage > 0 {
            self.seats[owner].field[slot].record_hit(damage, self.turn);
            self.mark_attack_damage(owner, slot);
            self.bench_hits |= 1 << slot;
        }
    }
}

impl Card {
    pub(super) fn is_machine(&self) -> bool {
        matches!(
            self.kind,
            Kind::Tool(
                Tool::Turbo
                    | Tool::Evolution
                    | Tool::Devolution
                    | Tool::Crisis
                    | Tool::Ambush
                    | Tool::Fluorite
            )
        )
    }
}
