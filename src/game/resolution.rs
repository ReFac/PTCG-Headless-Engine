//! Explicit choices for effects spanning several decisions or changing actor.
//! Only the actor is given look-ahead cards, after committing to an effect.
use super::*;
impl Game<'_> {
    pub(super) fn defer(&mut self, pending: Pending) {
        self.pending = Some(pending);
        self.phase = Phase::Resolve;
    }
    pub(super) fn visible_top(&self) -> Vec<usize> {
        if let Some(Pending::Process(Technique::Execute(techniques::commands::Command::Plan(p)))) =
            self.pending
        {
            return self.inspected_cards(p);
        }
        if let Some(Pending::Process(Technique::Execute(
            techniques::commands::Command::Exchange(techniques::commands::Zone::SeenPrize(i)),
        ))) = self.pending
        {
            return vec![self.seats[1 - self.actor].prizes[i]];
        }
        if let Some(Pending::Item(s)) = self.pending {
            return self.item_private(s);
        }
        match self.pending {
            Some(Pending::Ability(Link::PsychicVision, _)) => {
                return [1 - self.actor, self.actor]
                    .iter()
                    .flat_map(|&i| self.seats[i].deck.last().copied())
                    .collect()
            }
            Some(Pending::Ability(Link::StarGazing, _)) => {
                return self.seats[1 - self.actor]
                    .deck
                    .iter()
                    .rev()
                    .take(2)
                    .copied()
                    .collect()
            }
            _ => {}
        }
        let n = match self.pending {
            Some(Pending::Process(Technique::Execute(techniques::commands::Command::Take(
                techniques::commands::Source::Top(n),
                ..,
            )))) => n,
            Some(Pending::Ability(
                Link::TopDragon
                | Link::TopThree
                | Link::MetalMaker
                | Link::EvolveAttach
                | Link::FullBloom
                | Link::EnergizedSteps,
                n,
            )) => n,
            Some(Pending::Ability(Link::EnergizingPresent, _)) => 6,
            Some(Pending::Ability(Link::RulersRoar, 16..)) => 4,
            Some(Pending::Ability(Link::Snack, _)) => 1,
            Some(Pending::Recon) => 2,
            Some(Pending::Attract) => 6,
            Some(Pending::Generator(left)) => 3 + left,
            _ => 0,
        };
        self.seats[self.actor]
            .deck
            .iter()
            .rev()
            .take(n)
            .copied()
            .collect()
    }
    pub(super) fn resolutions(&self) -> Vec<Action> {
        use Pending::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        let mut optional = false;
        match self.pending.unwrap() {
            Ability(l, n) => return self.link_choices(l, n),
            PsychicEnergy(_) => return self.psychic_choices(),
            Process(t) => return self.technique_choices(t),
            Borrow(s) => return self.source_options(s),
            Equipment(s) => return self.gear_choices(s),
            Claim { selected, .. } => {
                return (0..p.prizes.len())
                    .filter(|i| selected & (1 << i) == 0)
                    .map(|index| Action::Resolve { slot: 0, index })
                    .collect()
            }
            AttachmentOrder {
                slot, remaining, ..
            } => {
                return remaining
                    .iter()
                    .enumerate()
                    .filter_map(|(index, &n)| (n > 0).then_some(Action::Resolve { slot, index }))
                    .collect()
            }
            KnockoutOrder => {
                return (0..self.knockout_effects().len())
                    .map(|index| Action::Resolve { slot: 0, index })
                    .collect()
            }
            CheckOrder => {
                return (0..self.check_effects().len())
                    .map(|index| Action::Resolve { slot: 0, index })
                    .collect()
            }
            Arena(s) => return self.arena_options(s),
            Calculate(s) => return self.calc_options(s),
            Follow(f) => return self.follow_actions(f),
            Item(s) => return self.item_choices(s),
            BurnVenue | PumpStart(_) => {
                optional = true;
                add(0, 0)
            }
            Attract => {
                optional = true;
                for (i, id) in self.visible_top().into_iter().enumerate() {
                    if matches!(cards[id].kind,Kind::Trainer(t) if t.supporter()) {
                        add(0, i)
                    }
                }
            }
            BreakEnergy => {
                for (i, id) in q.field[0].energy.iter().enumerate() {
                    if !q.field[0].energy[..i].contains(id) {
                        add(0, i)
                    }
                }
            }
            Shadow | Arc(_) => {
                for j in 1..q.field.len() {
                    add(j, 0)
                }
            }
            Share(start) => {
                optional = true;
                for j in start..p.field.len() {
                    if self.has_tool(a, j, Tool::Share) && p.field[j].damage < self.hp(a, j) {
                        for (i, &id) in p.field[0].energy.iter().enumerate() {
                            if matches!(cards[id].kind, Kind::Energy(_)) {
                                add(j, i)
                            }
                        }
                    }
                }
            }
            e @ (MachineEvo(_) | Turbo(_) | Pump(..) | FirePump(..)) => {
                // Public card index, never a position in a hidden deck.
                optional = true;
                for id in p
                    .deck
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    let c = &cards[id];
                    for (j, u) in p.field.iter().enumerate() {
                        let base = &cards[u.top()];
                        let ok = match e {
                            MachineEvo(prev) => {
                                j > 0
                                    && j != prev
                                    && self.can_enter_normally(c)
                                    && matches!(&c.kind,Kind::Pokemon(s) if s.evolves_from.as_ref()==Some(&base.name))
                            }
                            Turbo(_) => j > 0 && matches!(c.kind, Kind::Energy(_)),
                            FirePump(_, chosen) => {
                                (chosen == usize::MAX || chosen == j)
                                    && matches!(c.kind, Kind::Energy(_))
                            }
                            Pump(_, dark) => {
                                if dark {
                                    base.marnie()
                                        && matches!(c.kind, Kind::Energy(Element::Darkness))
                                } else {
                                    matches!(c.kind, Kind::Energy(Element::Fire))
                                }
                            }
                            _ => false,
                        };
                        if ok {
                            add(j, id)
                        }
                    }
                }
            }
            Trim(i) => {
                for j in usize::from(!self.seats[i].promote)..self.seats[i].field.len() {
                    add(j, 0)
                }
            }
            Blower => {
                for j in 1..p.field.len() {
                    if self.ability_switch(a, j) {
                        add(j, 0)
                    }
                }
            }
            Hawk => {
                optional = true;
                for x in 1..q.field.len() {
                    for y in x + 1..q.field.len() {
                        if self.ability_counter_target(1 - a, x)
                            && self.ability_counter_target(1 - a, y)
                        {
                            add(x, y)
                        }
                    }
                }
            }
            Jewels => {
                optional = true;
                add(0, 0)
            }
            Recon => {
                for j in 0..p.deck.len().min(2) {
                    add(0, j)
                }
            }
            Generator(_) => {
                optional = true;
                if let Some(index) = self
                    .visible_top()
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Lightning)))
                {
                    for j in 1..p.field.len() {
                        if cards[p.field[j].top()].stats().element == Element::Lightning {
                            add(j, index)
                        }
                    }
                }
            }
            Spread(_) => {
                for j in 1..q.field.len() {
                    if !self.counter_protected(1 - a, j) {
                        add(j, 0)
                    }
                }
            }
            Snipe(_) => {
                for j in 0..q.field.len() {
                    add(j, 0)
                }
            }
            effect => {
                optional = !matches!(
                    effect,
                    Magnet(3) | Ash(5) | Rod(3) | City(2) | Charge(2, _) | Restore(3)
                );
                for (i, &id) in p.discard.iter().enumerate() {
                    if p.discard[..i].contains(&id) {
                        continue;
                    }
                    let basic = matches!(cards[id].kind, Kind::Energy(_));
                    match effect {
                        Magnet(_) if basic => {
                            for j in 0..p.field.len() {
                                if cards[p.field[j].top()].stats().element == Element::Lightning {
                                    add(j, i)
                                }
                            }
                        }
                        City(_) if matches!(cards[id].kind, Kind::Energy(Element::Lightning)) => {
                            add(0, i)
                        }
                        Ash(_) if matches!(cards[id].kind, Kind::Pokemon(_)) => add(0, i),
                        Rod(_) if basic || matches!(cards[id].kind, Kind::Pokemon(_)) => add(0, i),
                        Restore(_)
                            if matches!(cards[id].name.as_str(), "夜巡灵" | "Duskull")
                                && p.field.len() < self.capacity(a) =>
                        {
                            add(0, i)
                        }
                        Charge(_, target) if basic => {
                            for j in 1..p.field.len() {
                                if target == 0 || target == j {
                                    add(j, i)
                                }
                            }
                        }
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
    pub(super) fn resolve_choice(&mut self, choice: Option<(usize, usize)>) {
        use Pending::*;
        let effect = self.pending.take().unwrap();
        let a = self.actor;
        self.phase = Phase::Main;
        if let PsychicEnergy(n) = effect {
            return self.psychic_pick(n, choice);
        }
        if let Process(t) = effect {
            return self.resolve_technique(t, choice);
        }
        if let Ability(l, n) = effect {
            return self.resolve_link(l, n, choice);
        }
        if let Borrow(s) = effect {
            return self.choose_source(s, choice);
        }
        if let Equipment(s) = effect {
            return self.gear_resolve(s, choice);
        }
        if let Claim {
            remaining,
            selected,
        } = effect
        {
            return self.choose_prize(remaining, selected, choice.unwrap().1);
        }
        if let AttachmentOrder {
            owner,
            slot,
            ending,
            ..
        } = effect
        {
            return self.choose_attachment_trigger(owner, slot, choice.unwrap().1, ending);
        }
        if let KnockoutOrder = effect {
            return self.choose_knockout_effect(choice.unwrap().1);
        }
        if let CheckOrder = effect {
            return self.choose_check_effect(choice.unwrap().1);
        }
        if let Arena(s) = effect {
            return self.resolve_arena(s, choice);
        }
        if let Calculate(s) = effect {
            return self.resolve_calculation(s, choice);
        }
        if let Follow(f) = effect {
            return self.follow(f, choice);
        }
        if let Item(s) = effect {
            return self.item_select(s, choice);
        }
        if let Some((slot, index)) = choice {
            let preserve = self.has_link(1 - a, Link::PoisonSac);
            let p = &mut self.seats[a];
            let again = match effect {
                Claim { .. }
                | CheckOrder
                | KnockoutOrder
                | AttachmentOrder { .. }
                | PsychicEnergy(_)
                | Process(_)
                | Borrow(_)
                | Equipment(_)
                | Arena(_)
                | Calculate(_)
                | Follow(_)
                | Item(_)
                | Ability(..) => unreachable!(),
                Attract => {
                    let id = p.deck.remove(p.deck.len() - 1 - index);
                    p.hand.push(id);
                    p.public_picks.push(id);
                    None
                }
                Share(_) => {
                    let id = p.field[0].energy.remove(index);
                    p.field[slot].energy.push(id);
                    if self.share_available(a, slot + 1) {
                        Some(Share(slot + 1))
                    } else {
                        None
                    }
                }
                PumpStart(dark) => Some(Pump(if dark { 5 } else { 3 }, dark)),
                e @ (MachineEvo(_) | Turbo(_) | Pump(..) | FirePump(..)) => {
                    let i = p.deck.iter().position(|&id| id == index).unwrap();
                    let id = p.deck.remove(i);
                    let u = &mut p.field[slot];
                    if let MachineEvo(prev) = e {
                        u.stack.push(id);
                        u.status.on_evolution(preserve);
                        u.used = false;
                        u.entered = self.turn;
                        (prev == 0).then_some(MachineEvo(slot))
                    } else {
                        u.energy.push(id);
                        match e {
                            Turbo(n) if n > 1 => Some(Turbo(n - 1)),
                            Pump(n, dark) if n > 1 => Some(Pump(n - 1, dark)),
                            FirePump(n, _) if n > 1 => Some(FirePump(n - 1, slot)),
                            _ => None,
                        }
                    }
                }
                BurnVenue => {
                    self.remove_stadium();
                    None
                }
                BreakEnergy => {
                    self.seats[1 - a].discard_energy(0, &[index]);
                    None
                }
                Arc(n) => {
                    self.hit_bench(1 - a, slot, n);
                    None
                }
                Shadow => {
                    self.hit_bench(1 - a, slot, 30);
                    None
                }
                Ash(n) => {
                    p.deck.push(p.discard.remove(index));
                    (n > 1).then_some(Ash(n - 1))
                }
                Trim(owner) => {
                    self.discard_unit(owner, slot);
                    self.after_replacement();
                    return;
                }
                Hawk => {
                    for i in [slot, index] {
                        self.seats[1 - a].field[i].damage += 10
                    }
                    None
                }
                Jewels => {
                    self.search_for(Trainer::FindTrainer, 2);
                    return;
                }
                Blower => {
                    p.switch(slot);
                    self.actor = 1 - a;
                    None
                }
                Recon => {
                    let n = p.deck.len().min(2);
                    let id = p.deck.remove(p.deck.len() - 1 - index);
                    p.hand.push(id);
                    if n == 2 {
                        let other = p.deck.pop().unwrap();
                        p.deck.insert(0, other)
                    }
                    None
                }
                Generator(n) => {
                    let id = p.deck.remove(p.deck.len() - 1 - index);
                    p.field[slot].energy.push(id);
                    (n > 1).then_some(Generator(n - 1))
                }
                Magnet(n) => {
                    p.field[slot].energy.push(p.discard.remove(index));
                    (n > 1).then_some(Magnet(n - 1))
                }
                Charge(n, _) => {
                    p.field[slot].energy.push(p.discard.remove(index));
                    (n > 1).then_some(Charge(n - 1, slot))
                }
                Rod(n) => {
                    p.deck.push(p.discard.remove(index));
                    (n > 1).then_some(Rod(n - 1))
                }
                City(n) => {
                    let id = p.discard.remove(index);
                    p.hand.push(id);
                    p.public_picks.push(id);
                    (n > 1).then_some(City(n - 1))
                }
                Restore(n) => {
                    p.field.push(Unit::new(p.discard.remove(index), self.turn));
                    (n > 1).then_some(Restore(n - 1))
                }
                Spread(n) => {
                    self.seats[1 - a].field[slot].damage += 10;
                    (n > 1).then_some(Spread(n - 1))
                }
                Snipe(amount) => {
                    self.strike_damage(slot, amount, false);
                    None
                }
            };
            if let Some(next) = again {
                self.defer(next);
                return;
            }
        }
        if matches!(effect, Share(_)) {
            self.actor = 1 - a;
            self.complete_turn();
            return;
        }
        if matches!(
            effect,
            Generator(_)
                | Rod(_)
                | Ash(_)
                | Attract
                | Turbo(_)
                | MachineEvo(_)
                | Pump(..)
                | FirePump(..)
        ) {
            self.seats[a].deck.shuffle(&mut self.rng)
        }
        if matches!(
            effect,
            Spread(_)
                | Charge(..)
                | Snipe(_)
                | Restore(_)
                | Shadow
                | Arc(_)
                | BreakEnergy
                | Turbo(_)
                | MachineEvo(_)
                | BurnVenue
                | FirePump(..)
        ) {
            self.finish_turn()
        } else {
            self.settle_main()
        }
    }
}
