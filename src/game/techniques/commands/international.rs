//! Compound attacks that use more than one primitive command. Selections store
//! only public progress, never a hand or a deck that has not been revealed.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intl {
    QuickGift,
    FastFlight,
    ThunderClad,
    Bellyful,
    ReversingGust,
    Shapeshifter,
    BringDown,
    ChillingWings,
    PowerfulHand,
    HorrifyingBite,
    HugeBite,
    Grab,
    InfernalSlash,
    VoltaicFist,
    MayRefill(usize),
    SoothingMelody,
    TypedCannon(Element, u16),
    EnergizingSketch,
    ChainMill,
    SeventhKick,
    TarCannon,
    Kaleidowaltz,
    DozingDraw,
    RoastingBurn,
    SpendAll(Hit, bool),
    DireNails,
    TailGenerator,
    TwisterSpewing,
    NullifyingZero,
    Gormandizer,
    HazardousTail,
    HandTrim,
    PleasingPresent,
    Psyspear,
    GentleLight,
    CorrosiveLiquid,
    SnapInspection,
    GigaRailgun,
    Yeet,
    SpiritualEnd,
    BrainCrush,
    SkillThief,
    MatchaSpin,
    Fly,
    ChallengingDelivery,
    MakeWaves,
    BrutalWhirlpool,
    LureOut,
    // Progress of multi-step choices.
    Present(usize),
    InspectHand(usize),
    Lure(usize),
}
use Intl::*;

impl Game<'_> {
    /// "Does nothing" and changes to base damage are decided before any
    /// modifiers, prevention rolls, attack damage reactions or later effects.
    pub(in crate::game) fn adjust_international(
        &mut self,
        effect: Effect,
        adj: &mut calculation::Adjustment,
    ) -> bool {
        let Effect::Process(Execute(International(rule))) = effect else {
            return true;
        };
        let a = self.current();
        let v = &self.seats[1 - a].field[0];
        let p = &self.seats[a];
        let cards = &self.catalog.cards;
        match rule {
            HugeBite => {
                if v.damage > 0 {
                    adj.damage = Some(30);
                }
                true
            }
            InfernalSlash => {
                // Count first so a failed attack never pays a partial cost.
                let fire: Vec<_> = p
                    .hand
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &id)| {
                        Filter::Printed(Element::Fire)
                            .accepts(&cards[id])
                            .then_some(i)
                    })
                    .take(4)
                    .collect();
                if fire.len() != 4 {
                    return false;
                }
                let p = &mut self.seats[a];
                for i in fire.into_iter().rev() {
                    p.discard.push(p.hand.remove(i));
                }
                true
            }
            SeventhKick => p.hand.len() == 7,
            RoastingBurn => v.status.burned,
            BrainCrush => v.status.special == Some(Condition::Confused),
            GigaRailgun => p.field[0]
                .energy
                .iter()
                .any(|&id| matches!(cards[id].kind, Kind::Special(Special::Voltaic))),
            Fly => self.heads(1) == 1,
            _ => true,
        }
    }

    pub(super) fn international_start(&mut self, rule: Intl, index: usize, copy: bool) {
        use Destination::{Active, Bench, Field, Rear, Secret};
        use Filter::{Any, BasicEnergy, Energy, Pokemon, Printed};
        use Source::{Deck, Discard};
        let a = self.current();
        let b = 1 - a;
        let cards = &self.catalog.cards;
        let p = &self.seats[a];
        let q = &self.seats[b];
        let u = &p.field[0];
        match rule {
            // Damage and costs have already been resolved by adjust_international.
            HugeBite | InfernalSlash | SeventhKick | RoastingBurn | BrainCrush | GigaRailgun => {}
            Fly => self.seats[a].field[0].status.shield_until = self.turn + 1,
            QuickGift => self.resource_start(Take(Deck, Any, Secret, 1, false)),
            FastFlight => {
                let p = &mut self.seats[a];
                p.discard.append(&mut p.hand);
                p.draw(5);
            }
            ThunderClad => self.resource_start(Take(Deck, Energy, Active, 1, true)),
            Bellyful => {
                if self.heads(2) == 2 {
                    self.technique(Recover(Target::One, u16::MAX), 0, 0, false);
                }
            }
            ReversingGust => {
                if self.heads(1) == 1 {
                    self.choose_command(International(rule));
                }
            }
            Shapeshifter => {
                if let Some(&id) = p.deck.last() {
                    self.mill_top(a, 1);
                    if matches!(cards[id].kind, Kind::Trainer(t) if t.supporter()) {
                        self.mimic_discarded(id);
                    }
                }
            }
            BringDown | VoltaicFist | SoothingMelody | Yeet => {
                self.choose_command(International(rule))
            }
            MayRefill(n) => {
                if p.hand.len() < n && !p.deck.is_empty() {
                    self.choose_command(International(rule));
                }
            }
            ChillingWings => {
                self.strike_start(All(Area::Any, Hit::Damage(20)));
                if !self.stopped(b, 0) {
                    self.seats[b].field[0].status.apply(Condition::Asleep);
                }
            }
            PowerfulHand => {
                self.strike_start(All(Area::Active, Hit::Counters(p.hand.len() as u16 * 2)))
            }
            HorrifyingBite => {
                let n = self.chain_heads();
                if n > 0 {
                    self.random_loss(n, true);
                }
            }
            Grab | Gormandizer | EnergizingSketch | Kaleidowaltz => {
                let command = match rule {
                    Grab => Take(Deck, Any, Secret, self.chain_heads(), true),
                    Gormandizer => Take(Deck, BasicEnergy, Active, self.chain_heads(), true),
                    EnergizingSketch => Take(Discard, BasicEnergy, Rear, self.heads(3), true),
                    _ => Take(Deck, BasicEnergy, Field, 2 * self.heads(3), true),
                };
                self.resource_start(command);
            }
            TypedCannon(element, rate) => {
                let n = special::typed_units(cards, &u.energy, self.holder(a, u), element);
                self.choose_command(Strike(Area::Any, Hit::Damage(n as u16 * rate), 1, 0));
            }
            ChainMill => {
                let n = self.chain_heads();
                self.mill_top(b, n);
            }
            TarCannon => {
                if p.discard
                    .iter()
                    .filter(|&&id| Printed(Element::Fighting).accepts(&cards[id]))
                    .count()
                    >= 10
                {
                    self.choose_command(Strike(Area::Any, Hit::Damage(140), 1, 0));
                }
            }
            DozingDraw => {
                self.seats[a].field[0].status.apply(Condition::Asleep);
                self.seats[a].draw(2);
            }
            SpendAll(hit, shuffle) => {
                // All attached cards, even ones supplying several units,
                // constitute a single forced payment. Reuse discard triggers.
                if shuffle {
                    let p = &mut self.seats[a];
                    p.deck.append(&mut p.field[0].energy);
                    p.deck.shuffle(&mut self.rng);
                } else {
                    for i in (0..u.energy.len()).rev() {
                        self.discard_for_attack(0, i);
                    }
                }
                self.choose_command(Strike(Area::Any, hit, 1, 0));
            }
            DireNails => {
                self.technique(
                    DualStatus(Condition::Burned, Condition::Poisoned),
                    0,
                    0,
                    false,
                );
                self.technique(Pivot(false), 0, 0, false);
            }
            TailGenerator => {
                let n = q
                    .field
                    .iter()
                    .map(|v| special::total_units(cards, &v.energy, self.holder(b, v)))
                    .sum();
                self.resource_start(Take(
                    Discard,
                    Printed(Element::Lightning),
                    Destination::Lightning,
                    n,
                    true,
                ));
            }
            TwisterSpewing => {
                if p.played.iter().any(|&id| cards[id].name == "Tarragon") {
                    self.mill_top(b, 3);
                }
            }
            NullifyingZero => {
                for i in 0..q.field.len() {
                    if self.heads(1) == 1 {
                        self.strike_damage(i, 150, false);
                    }
                }
            }
            HazardousTail => {
                self.friendly_damage(a, 0, 70);
                self.technique(
                    DualStatus(Condition::Paralyzed, Condition::Poisoned),
                    0,
                    0,
                    false,
                );
            }
            HandTrim => self.random_loss(q.hand.len().saturating_sub(5), false),
            PleasingPresent => {
                self.actor = b;
                self.choose_command(International(Present(3)));
            }
            Psyspear => {
                let m = &cards[self.source_for(copy)].stats().attacks[index];
                let quote = self.quote(index, m);
                if quote.attached_units + quote.any_discount >= quote.cost.len() + 2 {
                    self.choose_command(Strike(Area::Bench, Hit::Damage(120), 1, 0));
                }
            }
            GentleLight => {
                for owner in [a, b] {
                    for i in 0..self.seats[owner].field.len() {
                        if owner == a || !self.stopped(owner, i) {
                            self.recover(owner, i, 30);
                        }
                    }
                }
            }
            CorrosiveLiquid => {
                // Evaluate protection while the original Tools and Energy
                // are still in play, then remove both kinds simultaneously.
                let targets: Vec<_> = (0..q.field.len())
                    .filter(|&i| !self.stopped(b, i))
                    .collect();
                let q = &mut self.seats[b];
                for i in targets {
                    let v = &mut q.field[i];
                    q.discard.extend(v.take_tools());
                    v.energy.retain(|&id| {
                        if Filter::Special.accepts(&cards[id]) {
                            q.discard.push(id);
                            false
                        } else {
                            true
                        }
                    });
                }
                self.cleanse();
            }
            SnapInspection => {
                let n = self.heads(3);
                if n > 0 {
                    self.choose_command(International(InspectHand(n)));
                }
            }
            SpiritualEnd | MatchaSpin => {
                let n = p.discard.iter().filter(|&&id| {
                    matches!(&cards[id].kind, Kind::Pokemon(s) if s.power == Some(Power::Link(Link::HideSneak)))
                }).count();
                if rule == SpiritualEnd && n >= 13 {
                    self.choose_command(Strike(Area::Any, Hit::Multiply(4), 2, 0));
                } else if rule == MatchaSpin && n >= 6 {
                    self.strike_start(All(Area::Any, Hit::Counters(4)));
                }
            }
            SkillThief => {
                if p.hand.is_empty() {
                    // Enter the team selection directly, without a coin toss.
                    self.defer(Pending::Borrow(borrow::Selection::Source(
                        borrow::Invocation::FlipTeam,
                    )));
                }
            }
            ChallengingDelivery => {
                if self.heads(2) == 2 {
                    self.resource_start(Take(Deck, Pokemon, Bench, 1, true));
                }
            }
            MakeWaves => {
                self.reshuffle(a, 4);
                self.reshuffle(b, 4);
            }
            BrutalWhirlpool => {
                if self.legendary_stadium() {
                    self.strike_start(All(Area::Bench, Hit::Damage(50)));
                }
            }
            LureOut => {
                let q = &mut self.seats[b];
                let n = q.deck.len().min(5);
                q.revealed_returns.extend(q.deck.iter().rev().take(n));
                self.choose_command(International(Lure(n)));
            }
            InspectHand(_) | Lure(_) | Present(_) => unreachable!("continuation without attack"),
        }
    }

    pub(super) fn international_choices(
        &self,
        rule: Intl,
        add: &mut impl FnMut(usize, usize),
    ) -> bool {
        let a = self.current();
        let b = 1 - a;
        let p = &self.seats[a];
        let q = &self.seats[b];
        let cards = &self.catalog.cards;
        match rule {
            VoltaicFist | MayRefill(_) => {
                add(0, 0);
                true
            }
            ReversingGust => {
                for i in 0..q.field.len() {
                    add(i, 0)
                }
                false
            }
            BringDown => {
                let mut targets = vec![];
                let mut least = u16::MAX;
                for owner in [a, b] {
                    for (i, u) in self.seats[owner].field.iter().enumerate() {
                        if owner == a && i == 0 {
                            continue;
                        }
                        let hp = self.hp(owner, i).saturating_sub(u.damage);
                        if hp < least {
                            targets.clear();
                            least = hp;
                        }
                        if hp == least {
                            targets.push((owner, i));
                        }
                    }
                }
                for (owner, i) in targets {
                    add(owner, i);
                }
                false
            }
            SoothingMelody => {
                for (i, u) in p.field.iter().enumerate().skip(1) {
                    if u.damage > 0 && self.of_type(a, i, Element::Psychic) && self.can_heal(a, i) {
                        add(i, 0);
                    }
                }
                false
            }
            Yeet => {
                for i in 0..p.hand.len() {
                    add(0, i)
                }
                true
            }
            InspectHand(_) => {
                for id in q.hand.iter().copied().collect::<BTreeSet<_>>() {
                    add(0, id);
                }
                false
            }
            Present(_) => {
                let owner = self.actor;
                let hand = &self.seats[owner].hand;
                for (index, &id) in hand.iter().enumerate() {
                    if Filter::BasicEnergy.accepts(&cards[id]) && !hand[..index].contains(&id) {
                        for (i, u) in self.seats[owner].field.iter().enumerate() {
                            if u.status.no_attach_until != self.turn
                                && self.holder(owner, u).allows(&cards[id])
                            {
                                add(i, index);
                            }
                        }
                    }
                }
                true
            }
            Lure(n) => {
                if q.field.len() < self.capacity(b) {
                    for id in q
                        .deck
                        .iter()
                        .rev()
                        .take(n)
                        .copied()
                        .collect::<BTreeSet<_>>()
                    {
                        if cards[id].basic() && self.can_enter_normally(&cards[id]) {
                            add(0, id);
                        }
                    }
                }
                true
            }
            _ => unreachable!("no selection for {rule:?}"),
        }
    }

    pub(super) fn international_finish(&mut self, rule: Intl, choice: Option<(usize, usize)>) {
        let a = self.current();
        let b = 1 - a;
        match rule {
            Present(n) => {
                if let Some((slot, hand)) = choice {
                    self.attach_from_hand(hand, slot);
                    self.cleanse();
                    if n > 1 {
                        return self.choose_command(International(Present(n - 1)));
                    }
                }
                if self.actor == b {
                    self.actor = a;
                    self.choose_command(International(Present(3)));
                }
            }
            Lure(n) => {
                let q = &mut self.seats[b];
                if let Some((_, id)) = choice {
                    let index = q.deck.iter().rposition(|&x| x == id).unwrap();
                    q.deck.remove(index);
                    q.field.push(Unit::new(id, self.turn));
                    if n > 1 {
                        return self.choose_command(International(Lure(n - 1)));
                    }
                }
                q.deck.shuffle(&mut self.rng);
            }
            _ => {
                let Some((slot, index)) = choice else {
                    return;
                };
                match rule {
                    ReversingGust if !self.stopped(b, slot) => {
                        if slot == 0 {
                            self.seats[b].field[0].status.exit = Some(Exit::Deck);
                        } else {
                            self.shuffle_unit(b, slot);
                        }
                    }
                    ReversingGust => {}
                    BringDown => {
                        let owner = slot;
                        if owner == a || !self.stopped(owner, index) {
                            self.seats[owner].field[index].damage = self.hp(owner, index);
                        }
                    }
                    VoltaicFist => {
                        self.friendly_damage(a, 0, 60);
                        if !self.stopped(b, 0) {
                            self.seats[b].field[0].status.apply(Condition::Paralyzed);
                        }
                    }
                    MayRefill(n) => self.technique(DrawTo(n), 0, 0, false),
                    SoothingMelody => self.recover(a, slot, 120),
                    Yeet => {
                        let p = &mut self.seats[a];
                        p.discard.push(p.hand.remove(index));
                        if !p.hand.is_empty() {
                            self.choose_command(International(Yeet));
                        }
                    }
                    InspectHand(n) => {
                        let q = &mut self.seats[b];
                        let i = q.hand.iter().position(|&id| id == index).unwrap();
                        q.revealed_returns.push(index);
                        q.deck.push(q.hand.remove(i));
                        if n > 1 && !q.hand.is_empty() {
                            return self.choose_command(International(InspectHand(n - 1)));
                        }
                        q.deck.shuffle(&mut self.rng);
                    }
                    _ => unreachable!("no selection for {rule:?}"),
                }
            }
        }
    }
}
