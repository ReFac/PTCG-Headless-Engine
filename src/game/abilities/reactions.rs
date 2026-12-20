//! Interruptions with explicit continuations. One reaction is visible at a
//! time. A later reaction always re-checks its targets after the earlier one.
use crate::game::*;
use std::collections::{BTreeSet, VecDeque};
use Link::*;

#[derive(Clone, Copy, Default, PartialEq)]
enum ResumeAfter {
    #[default]
    Main,
    Damage,
    End,
    Prizes {
        other: usize,
    },
    JointPrizes {
        first_mask: u16,
    },
    AttackPrizes {
        shuffle: bool,
    },
}
#[derive(Clone, Default)]
pub(in crate::game) struct Reactions {
    queue: VecDeque<(usize, Link, usize)>,
    after: ResumeAfter,
    pub festival: Option<usize>,
    pub encore: Option<usize>,
}
impl Link {
    fn on_entering_active_spot(self) -> bool {
        matches!(self, Tachyon | AssaultHunt | ThermalReactor | Buzzing)
    }

    pub(in crate::game) fn reaction(self) -> bool {
        matches!(
            self,
            ClawCounter
                | SandyFlapping
                | PhotonCord
                | FallBackReload
                | LustrousAssist
                | MetalRoad
                | AlertSmoke
                | GoldCoffin
                | DeepCatch
                | LightningRod
                | EmergencyCarry
                | ZeroToHero
                | FarFlying
                | PreciousGift
                | RescueBoat
                | LuckyPrize
        ) || self.on_entering_active_spot()
    }
}
impl Game<'_> {
    /// A hidden prize with an unresolved Lucky Prize ability is not in hand
    /// yet. Count it only for physical conservation, never as a hand card.
    pub(in crate::game) fn unclaimed_prizes(&self, a: usize) -> impl Iterator<Item = Id> + '_ {
        let pending = match self.pending {
            Some(Pending::Ability(LuckyPrize, id)) if self.actor == a => Some(id),
            _ => None,
        };
        pending.into_iter().chain(
            self.reactions
                .queue
                .iter()
                .filter_map(move |&(owner, l, id)| (owner == a && l == LuckyPrize).then_some(id)),
        )
    }
    fn offer(&mut self, a: usize, link: Link, n: usize) {
        self.reactions.queue.push_back((a, link, n));
    }
    pub(in crate::game) fn knockout_effects(&self) -> Vec<(usize, Link, usize)> {
        if self.pending == Some(Pending::KnockoutOrder) {
            self.reactions.queue.iter().copied().collect()
        } else {
            Vec::new()
        }
    }

    pub(in crate::game) fn choose_knockout_effect(&mut self, index: usize) {
        let (owner, link, n) = self.reactions.queue.remove(index).unwrap();
        self.actor = owner;
        self.defer(Pending::Ability(link, n));
    }

    // February 2026 international rules. The turn player orders simultaneous
    // KO triggers. The effect owner still makes the choices within a trigger.
    // Damage triggers (ClawCounter/AlertSmoke) are resolved separately first.
    fn order_knockouts(&mut self) -> bool {
        if self.reactions.queue.len() < 2
            || !self.reactions.queue.iter().all(|&(_, l, _)| {
                matches!(
                    l,
                    EmergencyCarry
                        | GoldCoffin
                        | SandyFlapping
                        | PhotonCord
                        | DeepCatch
                        | LightningRod
                )
            })
            || !self.international_rules()
        {
            return false;
        }
        let actor = self.actor;
        let mut queue = std::mem::take(&mut self.reactions.queue);
        queue.retain(|&(owner, link, n)| {
            self.actor = owner;
            // Unrestricted search depends only on the public deck count.
            if link == GoldCoffin {
                !self.seats[owner].deck.is_empty()
            } else {
                self.reaction_choices(link, n)
                    .iter()
                    .any(|a| matches!(a, Action::Resolve { .. }))
            }
        });
        self.reactions.queue = queue;
        if self.reactions.queue.len() < 2 {
            self.actor = actor;
            return false;
        }
        self.actor = self.current();
        self.reactions.after = ResumeAfter::Damage;
        self.defer(Pending::KnockoutOrder);
        true
    }

    /// Only commit to an interrupt when at least one public action exists.
    /// No deck contents are read to offer a deck search.
    fn offer_next(&mut self, after: ResumeAfter) -> bool {
        let previous = self.actor;
        while !self.reactions.queue.is_empty() {
            if after == ResumeAfter::Damage && self.order_knockouts() {
                return true;
            }
            let Some((a, l, n)) = self.reactions.queue.pop_front() else {
                break;
            };
            self.actor = a;
            if (l == AlertSmoke
                && self.seats[a].field.len() < self.capacity(a)
                && !self.seats[a].deck.is_empty())
                || self
                    .reaction_choices(l, n)
                    .iter()
                    .any(|c| matches!(c, Action::Resolve { .. }))
            {
                self.reactions.after = after;
                self.defer(Pending::Ability(l, n));
                return true;
            }
            if l == LuckyPrize {
                // An earlier prize might have taken the final Bench slot.
                self.seats[a].hand.push(n);
            }
        }
        self.actor = previous;
        false
    }
    pub(in crate::game) fn offer_flapping(&mut self, a: usize) -> bool {
        self.offer(a, SandyFlapping, 0);
        self.offer_next(ResumeAfter::Main)
    }
    pub(in crate::game) fn after_hit_choices(&mut self, b: usize) -> bool {
        if self.hit.is_none() && self.bench_hits == 0 {
            return false;
        }
        for i in 0..self.seats[b].field.len() {
            if self.bench_hits & (1 << i) == 0
                && !self.hit.is_some_and(|(a, j, _)| (a, j) == (b, i))
            {
                continue;
            }
            let link = self.link(b, i);
            if i == 0 {
                if let Some(l @ (ClawCounter | AlertSmoke)) = link {
                    self.offer(b, l, 0)
                }
            }
            if !self.lethal_damage(b, i) {
                continue;
            }
            if let Some(l @ (EmergencyCarry | GoldCoffin | SandyFlapping | PhotonCord)) = link {
                if l == GoldCoffin || i == 0 {
                    self.offer(b, l, i)
                }
            }
            if self.has_link(b, DeepCatch) && self.of_type(b, i, Element::Water) {
                self.offer(b, DeepCatch, i)
            }
            for j in 0..self.seats[b].field.len() {
                if i != j && self.link(b, j) == Some(LightningRod) {
                    self.offer(b, LightningRod, i * 16 + j)
                }
            }
        }
        self.offer_next(ResumeAfter::Damage)
    }
    pub(in crate::game) fn offer_switched(&mut self, ending: bool) -> bool {
        let a = self.current();
        // A forced switch outside the controller's turn does not trigger these powers.
        self.seats[1 - a].switched = None;
        let p = &mut self.seats[a];
        let departed = p.switched.take();
        if p.promote || p.field.is_empty() {
            return false;
        }
        if let Some(i) = departed {
            if self.ability_target(a, 0) && self.link(1 - a, 0) == Some(SwirlingProse) {
                self.seats[a].field[0].status.apply(Condition::Confused);
                self.cleanse();
            }
            if i > 0 && self.ability_counter_target(a, i) {
                self.seats[a].field[i].damage += 20 * self.link_count(1 - a, Holes) as u16;
            }
            if i > 0
                && i < self.seats[a].field.len()
                && self.link(a, i) == Some(FallBackReload)
                && !self.seats[a].field[i].used
            {
                self.offer(a, FallBackReload, i);
            }
            if self.link(a, 0) == Some(MetalRoad) && !self.seats[a].field[0].used {
                self.offer(a, MetalRoad, 0);
            }
            if matches!(
                self.catalog.cards[self.seats[a].field[0].top()]
                    .name
                    .as_str(),
                "Mega Latias ex" | "超级拉帝亚斯ex"
            ) {
                for j in 1..self.seats[a].field.len() {
                    if self.link(a, j) == Some(LustrousAssist) && !self.seats[a].field[j].used {
                        self.offer(a, LustrousAssist, j)
                    }
                }
            }
            if self.ability_target(a, 0) && self.has_link(1 - a, LavaZone) {
                self.seats[a].field[0].status.apply(Condition::Burned);
                self.cleanse()
            }
            if i > 0
                && i < self.seats[a].field.len()
                && self.link(a, i) == Some(ZeroToHero)
                && !self.seats[a].field[i].used
            {
                self.offer(a, ZeroToHero, i)
            }
            if !self.seats[a].field[0].used {
                if let Some(link) = self.link(a, 0).filter(|l| l.on_entering_active_spot()) {
                    self.offer(a, link, 0);
                }
            }
        }
        for i in 0..self.seats[a].field.len() {
            if std::mem::take(&mut self.seats[a].field[i].from_hand)
                && i > 0
                && self.link(a, i) == Some(FarFlying)
            {
                self.offer(a, FarFlying, i)
            }
            if ending
                && self.link(a, i) == Some(PreciousGift)
                && self.seats[a].field[i].damage < self.hp(a, i)
            {
                self.offer(a, PreciousGift, i)
            }
        }
        self.offer_next(if ending {
            ResumeAfter::End
        } else {
            ResumeAfter::Main
        })
    }
    // Commit the full set of positions before revealing any face-down prize.
    // Compact the public mask in the same pass and preserve the order of both lists.
    fn collect_prizes(&mut self, a: usize, selected: u16) {
        let active_turn = a == self.current() && self.resume != Resume::NextTurn;
        let p = &mut self.seats[a];
        if active_turn {
            p.award_record(self.turn, selected.count_ones() as usize);
        }
        if !p.known_prizes.is_empty() {
            // The owner learns every taken card, including Lucky Prize.
            for i in 0..p.prizes.len() {
                if selected & (1 << i) != 0 {
                    p.revise_prize(p.prizes[i], None);
                }
            }
        }
        let revealed = std::mem::take(&mut p.face_up);
        let mut lucky = vec![];
        let mut i = 0;
        p.prizes.retain(|&id| {
            let bit = 1 << i;
            let keep = selected & bit == 0;
            if keep {
                if revealed & bit != 0 {
                    p.face_up |= 1 << (i - (selected & (bit-1)).count_ones());
                }
            } else if active_turn && revealed & bit == 0
                && matches!(&self.catalog.cards[id].kind,Kind::Pokemon(s) if s.power==Some(Power::Link(LuckyPrize))) {
                lucky.push(id);
            } else {
                p.hand.push(id);
            }
            i+=1;
            keep
        });
        for id in lucky {
            self.offer(a, LuckyPrize, id)
        }
    }

    fn lucky_draw(&mut self, a: usize, n: usize) -> bool {
        let len = self.seats[a].prizes.len();
        let remaining = n.min(len);
        if remaining == 0 {
            return false;
        }
        if self.is_player(a) {
            self.actor = a;
            self.defer(Pending::Claim {
                remaining,
                selected: 0,
            });
            return true;
        }
        self.collect_prizes(a, ((1 << remaining) - 1) << (len - remaining));
        false
    }

    /// Umbreon ex and Gholdengo take prizes during the attack. Even a bot
    /// selects the slots for these attacks, as for other explicit zone choices.
    pub(in crate::game) fn attack_prizes(&mut self, count: usize, shuffle: bool) {
        let remaining = count.min(self.seats[self.actor].prizes.len());
        if remaining == 0 {
            return;
        }
        self.reactions.after = ResumeAfter::AttackPrizes { shuffle };
        self.defer(Pending::Claim {
            remaining,
            selected: 0,
        });
    }

    pub(in crate::game) fn choose_prize(&mut self, remaining: usize, selected: u16, index: usize) {
        let selected = selected | (1 << index);
        if remaining > 1 {
            return self.defer(Pending::Claim {
                remaining: remaining - 1,
                selected,
            });
        }
        match self.reactions.after {
            // Lock both sets of positions before removing a single prize.
            // The second chooser cannot infer any first award or Lucky Prize.
            ResumeAfter::Prizes { other } if other > 0 && self.is_player(1 - self.actor) => {
                self.reactions.after = ResumeAfter::JointPrizes {
                    first_mask: selected,
                };
                self.lucky_draw(1 - self.actor, other);
                return;
            }
            ResumeAfter::JointPrizes { first_mask } => {
                self.reactions.after = ResumeAfter::Prizes { other: 0 };
                self.collect_prizes(1 - self.actor, first_mask);
                self.collect_prizes(self.actor, selected);
            }
            ResumeAfter::Prizes { other } => {
                // A subsequent Lucky Prize claim belongs solely to its owner.
                self.reactions.after = ResumeAfter::Prizes { other: 0 };
                self.collect_prizes(self.actor, selected);
                self.lucky_draw(1 - self.actor, other);
            }
            _ => self.collect_prizes(self.actor, selected),
        }
        self.actor = self.current();
        self.continue_reactions();
    }

    pub(in crate::game) fn offer_lucky(&mut self, take: [usize; 2]) -> bool {
        // Both players must commit before either receives cards. Otherwise
        // a queued Lucky Prize changes the opponent's visible hand count
        // while the local player is still selecting face-down positions.
        let first = self.current();
        for player in [first, 1 - first] {
            if self.is_player(player) && self.lucky_draw(player, take[player]) {
                let other = take[1 - player].min(self.seats[1 - player].prizes.len());
                self.reactions.after = ResumeAfter::Prizes { other };
                return true;
            }
        }
        for (a, n) in take.into_iter().enumerate() {
            if n > 0 {
                self.lucky_draw(a, n);
            }
        }
        self.offer_next(ResumeAfter::Prizes { other: 0 })
    }
    pub(in crate::game) fn offer_lifeboat(&mut self) -> bool {
        let a = self.actor;
        if (0..2).any(|b| {
            self.seats[b].field.len() < self.capacity(b)
                && self.seats[b]
                    .discard
                    .iter()
                    .any(|&id| self.catalog.cards[id].basic())
        }) {
            self.defer(Pending::Ability(RescueBoat, 0));
            self.reactions.after = ResumeAfter::Main;
            self.actor = a;
            true
        } else {
            false
        }
    }

    fn typed_sources(&self, a: usize, i: usize, e: Element) -> Vec<usize> {
        let u = &self.seats[a].field[i];
        let cards = &self.catalog.cards;
        u.energy
            .iter()
            .enumerate()
            .filter_map(|(k, &id)| {
                (special::typed_card_units(cards, &u.energy, id, self.holder(a, u), e) > 0)
                    .then_some(k)
            })
            .collect()
    }
    fn carry_payments(&self, a: usize) -> Vec<Vec<usize>> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let energy = &self.seats[a].field[0].energy;
        let sources = self.typed_sources(a, 0, Element::Water);
        for (j, &x) in sources.iter().enumerate() {
            if seen.insert(vec![energy[x]]) {
                out.push(vec![x])
            }
            for &y in &sources[j + 1..] {
                let mut pair = vec![energy[x], energy[y]];
                pair.sort_unstable();
                if seen.insert(pair) {
                    out.push(vec![x, y])
                }
            }
        }
        out
    }
    pub(in crate::game) fn reaction_choices(&self, link: Link, n: usize) -> Vec<Action> {
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        let mut optional = true;
        match link {
            SandyFlapping if !q.deck.is_empty() => add(0, 0),
            FallBackReload if p.field[n % 16].status.no_attach_until != self.turn => {
                if let Some(index) = p
                    .hand
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Water)))
                {
                    add(n % 16, index)
                }
            }
            LustrousAssist | MetalRoad => {
                for (i, u) in p.field.iter().enumerate().skip(1) {
                    for (j, &id) in u.energy.iter().enumerate() {
                        if !u.energy[..j].contains(&id)
                            && (link == LustrousAssist
                                || special::typed_card_units(
                                    cards,
                                    &u.energy,
                                    id,
                                    self.holder(a, u),
                                    Element::Metal,
                                ) > 0)
                        {
                            add(i, j)
                        }
                    }
                }
            }
            PhotonCord => {
                // A mandatory "up to" Ability on public cards starts at one.
                // After the first move the other Energy is optional.
                optional = n != 0;
                if let Some(j) = p.field[0]
                    .energy
                    .iter()
                    .position(|&id| matches!(cards[id].kind, Kind::Energy(Element::Lightning)))
                {
                    for i in 1..p.field.len() {
                        if n == 0 || n == i {
                            add(i, j);
                        }
                    }
                }
            }
            ClawCounter if self.ability_target(1 - a, self.attacker_slot()) => {
                let attacker = self.attacker_slot();
                let unit = &q.field[attacker];
                optional = false;
                // Tuck Tail and similar attacks already moved the Energy,
                // even though physical removal waits for the knockout snapshot.
                if unit.status.exit.is_none() && !unit.history.return_after_attack {
                    for (i, id) in unit.energy.iter().enumerate() {
                        if !unit.energy[..i].contains(id) {
                            add(attacker, i)
                        }
                    }
                }
            }
            AlertSmoke | GoldCoffin | Buzzing | ZeroToHero => {
                // ZeroToHero uses the source slot as the precommit state.
                let prompt = (link == ZeroToHero && n < 16) || (link == Buzzing && n == 0);
                if prompt {
                    if !p.deck.is_empty() {
                        add(0, 0)
                    }
                } else {
                    optional = link != GoldCoffin;
                    for id in p.deck.iter().copied().collect::<BTreeSet<_>>() {
                        let c = &cards[id];
                        let ok = match link {
                            GoldCoffin => true,
                            AlertSmoke => {
                                p.field.len() < self.capacity(a)
                                    && matches!(c.kind, Kind::Pokemon(_))
                                    && (c.name.contains("瓦斯弹") || c.name.contains("Koffing"))
                            }
                            ZeroToHero => matches!(c.name.as_str(), "海豚侠ex" | "Palafin ex"),
                            _ => matches!(c.kind, Kind::Energy(Element::Grass)),
                        };
                        if ok {
                            add(0, id)
                        }
                    }
                }
            }
            EmergencyCarry => {
                optional = false;
                for i in 1..p.field.len() {
                    for j in 0..self.carry_payments(a).len() {
                        add(i, j)
                    }
                }
            }
            // The Water Energy is still attached until the knockout is committed.
            DeepCatch if !self.return_locked(a) => {
                if p.field[n]
                    .energy
                    .iter()
                    .any(|&id| matches!(cards[id].kind, Kind::Energy(Element::Water)))
                {
                    add(n, 0)
                }
            }
            LightningRod => {
                for i in self.typed_sources(a, n / 16, Element::Lightning) {
                    add(n % 16, i)
                }
            }
            Tachyon => {
                for i in 0..q.field.len() {
                    if self.ability_counter_target(1 - a, i) {
                        add(i, 0)
                    }
                }
            }
            AssaultHunt => {
                for (i, u) in q.field.iter().enumerate().skip(1) {
                    if self.ability_switch(1 - a, i) && cards[u.top()].field_basic() {
                        add(i, 0)
                    }
                }
            }
            ThermalReactor => {
                for i in 1..p.field.len() {
                    for j in self.typed_sources(a, i, Element::Fire) {
                        add(i, j)
                    }
                }
            }
            FarFlying => add(n, 0),
            PreciousGift if !p.deck.is_empty() && p.hand.len() < 8 => add(n, 0),
            RescueBoat if n == 0 => add(0, 0),
            RescueBoat => {
                optional = false;
                if p.field.len() < self.capacity(a) {
                    for (j, &id) in p.discard.iter().enumerate() {
                        if cards[id].basic() && !p.discard[..j].contains(&id) {
                            add(0, j)
                        }
                    }
                }
            }
            LuckyPrize if p.field.len() + usize::from(p.promote) < self.capacity(a) => add(0, 0),
            _ => {}
        }
        if optional || out.is_empty() {
            out.push(Action::Skip)
        }
        out
    }
    pub(in crate::game) fn resolve_reaction(
        &mut self,
        link: Link,
        n: usize,
        choice: Option<(usize, usize)>,
    ) {
        let a = self.actor;
        let cards = &self.catalog.cards;
        if let Some((slot, index)) = choice {
            // Declining is free. The use belongs to the Pokémon, even if it
            // moves to the Bench and back before the turn ends.
            if link.on_entering_active_spot() {
                self.seats[a].field[0].used = true;
            }
            match link {
                SandyFlapping => self.mill_top(1 - a, 2),
                FallBackReload => {
                    self.seats[a].field[slot].used = true;
                    self.attach_from_hand(index, slot);
                    if n < 16 && self.reaction_choices(link, 16 + slot).len() > 1 {
                        return self.defer(Pending::Ability(link, 16 + slot));
                    }
                }
                MetalRoad | LustrousAssist => {
                    let p = &mut self.seats[a];
                    p.field[n].used = true;
                    let id = p.field[slot].energy.remove(index);
                    p.field[0].energy.push(id);
                    if self.reaction_choices(link, n).len() > 1 {
                        return self.defer(Pending::Ability(link, n));
                    }
                }
                PhotonCord => {
                    let p = &mut self.seats[a];
                    let id = p.field[0].energy.remove(index);
                    p.field[slot].energy.push(id);
                    if n == 0 && self.reaction_choices(link, slot).len() > 1 {
                        return self.defer(Pending::Ability(link, slot));
                    }
                }
                ClawCounter => self.seats[1 - a].discard_energy(slot, &[index]),
                DeepCatch => {
                    let p = &mut self.seats[a];
                    let u = &mut p.field[n];
                    for i in (0..u.energy.len()).rev() {
                        if matches!(cards[u.energy[i]].kind, Kind::Energy(Element::Water)) {
                            p.hand.push(u.energy.remove(i));
                        }
                    }
                }
                LightningRod | ThermalReactor => {
                    let p = &mut self.seats[a];
                    let (src, dst) = if link == LightningRod {
                        (n / 16, slot)
                    } else {
                        (slot, 0)
                    };
                    let id = p.field[src].energy.remove(index);
                    p.field[dst].energy.push(id);
                    if link == ThermalReactor && self.reaction_choices(link, 0).len() > 1 {
                        return self.defer(Pending::Ability(link, 0));
                    }
                }
                EmergencyCarry => {
                    for i in self.carry_payments(a)[index].iter().rev() {
                        let id = self.seats[a].field[0].energy.remove(*i);
                        self.seats[a].field[slot].energy.push(id)
                    }
                }
                Tachyon => self.seats[1 - a].field[slot].damage += 20,
                AssaultHunt => self.seats[1 - a].switch(slot),
                FarFlying => self.seats[a].switch(slot),
                PreciousGift => {
                    let p = &mut self.seats[a];
                    p.draw(8 - p.hand.len())
                }
                Buzzing if n == 0 => {
                    return self.defer(Pending::Ability(link, 3));
                }
                ZeroToHero if n < 16 => {
                    self.seats[a].field[n].used = true;
                    return self.defer(Pending::Ability(link, 16 + n));
                }
                GoldCoffin | AlertSmoke | Buzzing | ZeroToHero => {
                    let p = &mut self.seats[a];
                    let i = p.deck.iter().position(|&id| id == index).unwrap();
                    let id = p.deck.remove(i);
                    match link {
                        GoldCoffin => p.hand.push(id),
                        AlertSmoke => {
                            p.field.push(Unit::new(id, self.turn));
                            if n == 0 && !p.deck.is_empty() && p.field.len() < self.capacity(a) {
                                return self.defer(Pending::Ability(link, 1));
                            }
                        }
                        Buzzing => {
                            p.field[0].energy.push(id);
                            if n > 1 && !p.deck.is_empty() {
                                return self.defer(Pending::Ability(link, n - 1));
                            }
                        }
                        _ => {
                            let top = p.field[n - 16].stack.last_mut().unwrap();
                            p.deck.push(std::mem::replace(top, id))
                        }
                    }
                }
                RescueBoat if n == 0 => {
                    self.offer(1 - a, RescueBoat, 1);
                    self.offer(a, RescueBoat, 1);
                }
                RescueBoat => {
                    let p = &mut self.seats[a];
                    p.field.push(Unit::new(p.discard.remove(index), self.turn))
                }
                LuckyPrize => {
                    let p = &mut self.seats[a];
                    p.field.push(Unit::new(n, self.turn));
                    if flip_coin(&mut self.rng, &mut self.coins, false) && self.lucky_draw(a, 1) {
                        return;
                    }
                }
                _ => unreachable!(),
            }
        }
        if link == LuckyPrize && choice.is_none() {
            self.seats[a].hand.push(n);
        }
        if matches!(link, GoldCoffin | AlertSmoke)
            || link == ZeroToHero && n >= 16
            || link == Buzzing && n > 0
        {
            self.seats[a].deck.shuffle(&mut self.rng)
        }
        self.continue_reactions();
    }

    fn continue_reactions(&mut self) {
        let after = self.reactions.after;
        if self.offer_next(after) {
            return;
        }
        self.actor = self.current();
        match after {
            ResumeAfter::Main => self.settle_main(),
            ResumeAfter::Damage => self.finish_hits(),
            ResumeAfter::End => self.end_effects(),
            ResumeAfter::AttackPrizes { shuffle } => {
                if shuffle {
                    let p = &mut self.seats[self.actor];
                    p.deck.append(&mut p.hand);
                    p.deck.shuffle(&mut self.rng);
                }
                self.cleanse();
                self.finish_turn()
            }
            ResumeAfter::Prizes { .. } | ResumeAfter::JointPrizes { .. } => {
                self.check_score();
                self.advance()
            }
        }
    }
}
