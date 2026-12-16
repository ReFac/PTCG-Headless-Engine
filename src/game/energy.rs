//! Continuous energy checks. The holder's current printed attributes and
//! both public prize counts are used even for an already attached card.
use super::*;

/// Counters from separate Gengar ex are separate triggers. Electrified
/// Incisors places all eight at once. Neither is damage from an attack.
#[derive(Default, Clone, Copy)]
pub(super) struct HandTriggers {
    damage: u16,
    heal: u16,
    ordered: Option<[u16; 3]>,
}
impl Unit {
    pub(super) fn hand_attached(&mut self, triggers: HandTriggers, turn: u32) {
        self.from_hand = true;
        if let Some(counts) = triggers.ordered {
            for (pending, n) in self.attachment_triggers.iter_mut().zip(counts) {
                *pending += n;
            }
        } else {
            self.damage += triggers.damage;
            self.heal(triggers.heal, turn);
        }
    }

    fn apply_attachment_trigger(&mut self, index: usize, turn: u32) {
        self.attachment_triggers[index] -= 1;
        match index {
            0 => self.damage += 20,
            1 => self.damage += 80,
            2 => self.heal(90, turn),
            _ => unreachable!(),
        }
    }
}
impl Game<'_> {
    pub(super) fn hand_attachment_damage(&self, a: usize, slot: usize) -> u16 {
        let card = &self.catalog.cards[self.seats[a].field[slot].top()];
        80 * u16::from(self.electrified(a, slot))
            + if self.ability_counter_target(a, slot) {
                self.pulse(a)
            } else {
                0
            }
            + 20 * u16::from(
                self.venue_for(a) == Some(Stadium::SnowMountain)
                    && card.basic()
                    && card.stats().element != Element::Water,
            )
    }

    fn electrified(&self, owner: usize, slot: usize) -> bool {
        self.seats[owner].field[slot].status.electrified_until == self.turn
            && !self.cage_shields(owner, slot)
    }

    pub(super) fn hand_attachment_effects(&self, owner: usize, slot: usize) -> HandTriggers {
        let damage = self.hand_attachment_damage(owner, slot);
        let heal = self.attach_health(owner, slot);
        let ordered = (damage > 0 && heal > 0 && self.international_rules()).then(|| {
            let shock = u16::from(self.electrified(owner, slot));
            [(damage - 80 * shock) / 20, shock, 1]
        });
        HandTriggers {
            damage,
            heal,
            ordered,
        }
    }

    // Finish the originating effect (including any draws and extra attachments)
    // before rendering a choice. Triggers stay with the physical stack through
    // switches. Do not check for knockouts in the middle of these effects.
    pub(super) fn offer_attachment_order(&mut self, ending: bool) -> bool {
        let current = self.current();
        for owner in [current, 1 - current] {
            for (slot, u) in self.seats[owner].field.iter_mut().enumerate() {
                let remaining = u.attachment_triggers;
                if remaining == [0; 3] {
                    continue;
                }
                if remaining[2] > 0 && (remaining[0] > 0 || remaining[1] > 0) {
                    self.actor = current;
                    self.defer(Pending::AttachmentOrder {
                        owner,
                        slot,
                        remaining,
                        ending,
                    });
                    return true;
                }
                for (index, n) in remaining.into_iter().enumerate() {
                    for _ in 0..n {
                        u.apply_attachment_trigger(index, self.turn);
                    }
                }
            }
        }
        false
    }

    pub(super) fn choose_attachment_trigger(
        &mut self,
        owner: usize,
        slot: usize,
        index: usize,
        ending: bool,
    ) {
        self.seats[owner].field[slot].apply_attachment_trigger(index, self.turn);
        if ending {
            self.finish_turn()
        } else {
            self.settle_main()
        }
    }
}

impl Game<'_> {
    pub(super) fn holder(&self, a: usize, u: &Unit) -> special::Holder {
        special::Holder::new(
            &self.catalog.cards[u.top()],
            self.seats[a].prizes.len() > self.seats[1 - a].prizes.len(),
        )
        .with_growth(self.has_link(a, Link::WildGrowth))
    }
    pub(super) fn matching_energy(&self, a: usize, slot: usize, ty: Element, kind: Special) -> u16 {
        let u = &self.seats[a].field[slot];
        let cards = &self.catalog.cards;
        let n = u
            .energy
            .iter()
            .filter(|&&id| matches!(cards[id].kind,Kind::Special(s) if s==kind))
            .count() as u16;
        if n > 0 && self.of_type(a, slot, ty) {
            n
        } else {
            0
        }
    }
    pub(super) fn energy_bonus(&self, a: usize, i: usize) -> u16 {
        20 * self.matching_energy(a, i, Element::Grass, Special::Growing)
    }
    pub(super) fn free_retreat_energy(&self, a: usize) -> bool {
        self.matching_energy(a, 0, Element::Metal, Special::Magnetic) > 0
    }
    pub(super) fn energy_attack_bonus(&self, a: usize) -> u16 {
        20 * self.matching_energy(
            a,
            self.attacker_slot(),
            Element::Lightning,
            Special::Voltaic,
        )
    }
    pub(super) fn expire_energy(&mut self, owner: usize) {
        let cards = &self.catalog.cards;
        let p = &mut self.seats[owner];
        for u in &mut p.field {
            u.energy.retain(|&id| {
                if matches!(cards[id].kind, Kind::Special(Special::Ignition)) {
                    p.discard.push(id);
                    false
                } else {
                    true
                }
            });
        }
    }
    pub(super) fn enforce_energy(&mut self) {
        let cards = &self.catalog.cards;
        for p in &mut self.seats {
            for u in &mut p.field {
                let holder = special::Holder::new(&cards[u.top()], false);
                u.energy.retain(|&id| {
                    if holder.allows(&cards[id]) {
                        true
                    } else {
                        p.discard.push(id);
                        false
                    }
                })
            }
        }
    }
    pub(super) fn psychic_choices(&self) -> Vec<Action> {
        let p = &self.seats[self.actor];
        let cards = &self.catalog.cards;
        let mut actions: Vec<_> = p
            .deck
            .iter()
            .copied()
            .filter(|&id| cards[id].basic() && cards[id].stats().element == Element::Psychic)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|index| Action::Resolve { slot: 0, index })
            .collect();
        actions.push(Action::Skip);
        actions
    }
    pub(super) fn psychic_pick(&mut self, n: usize, choice: Option<(usize, usize)>) {
        let a = self.actor;
        if let Some((_, id)) = choice {
            let p = &mut self.seats[a];
            let index = p.deck.iter().position(|&c| c == id).unwrap();
            p.field.push(Unit::new(p.deck.remove(index), self.turn));
            if n > 1 && !p.deck.is_empty() && p.field.len() < self.capacity(a) {
                return self.defer(Pending::PsychicEnergy(n - 1));
            }
        }
        self.seats[a].deck.shuffle(&mut self.rng);
        self.cleanse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, fixture, id, zh, zh_fixture};
    use Element::*;
    fn holder(key: &str, energy: &[&str]) -> Unit {
        let mut u = Unit::new(id(key), 0);
        u.energy = energy.iter().map(|x| id(x)).collect();
        u
    }
    #[test]
    fn prism_mutates_with_current_stage_and_ignition_expires_only_on_owner_end() {
        let mut g = fixture();
        let mut u = holder("sv5-3", &["zsv10pt5-86", "rsv10pt5-86"]);
        let cards = &g.catalog.cards;
        assert_eq!(special::total_units(cards, &u.energy, g.holder(0, &u)), 2);
        assert_eq!(
            special::missing_for(cards, &u.energy, &[Fire, Water], g.holder(0, &u)),
            1
        );
        u.stack.push(id("sv5-4"));
        assert_eq!(special::total_units(cards, &u.energy, g.holder(0, &u)), 4);
        assert_eq!(
            special::missing_for(cards, &u.energy, &[Fire, Water], g.holder(0, &u)),
            2
        );
        assert!(special::payments(cards, &u.energy, 3, g.holder(0, &u)).contains(&vec![1]));
        g.seats[0].field.push(u.clone());
        g.seats[1].field.push(u);
        choose(&mut g, |a| matches!(a, Action::End));
        assert_eq!(g.seats[0].field[1].energy, [id("zsv10pt5-86")]);
        assert_eq!(g.seats[0].discard, [id("rsv10pt5-86")]);
        assert_eq!(g.seats[1].field[1].energy.len(), 2);
        choose(&mut g, |a| matches!(a, Action::End));
        assert_eq!(g.seats[1].field[1].energy.len(), 1);
    }

    #[test]
    fn reversal_rechecks_prize_lead_and_rule_box_after_each_board_change() {
        let mut g = zh_fixture();
        let mut u = Unit::new(zh("cn-010cd38cbba1aca9"), 0);
        u.energy.push(zh("逆转能量"));
        g.seats[0].field[0] = u;
        assert_eq!(g.observe().attack_info[0].attached_units, 1);
        g.seats[1].prizes.pop();
        assert_eq!(g.observe().attack_info[0].attached_units, 3);
        assert_eq!(g.observe().attack_info[0].missing, 0);
        assert_eq!(g.factor(0, crate::formula::Factor::OurColored(Water)), 3);
        assert_eq!(g.factor(1, crate::formula::Factor::TheirTotalEnergy), 3);
        g.seats[0].prizes.pop();
        assert_eq!(g.observe().attack_info[0].attached_units, 1);
        g.seats[1].prizes.pop();
        for name in ["cn-984053263ac7bde3", "cn-0fae4d3ecc5a52aa"] {
            g.seats[0].field[0].stack = vec![zh(name)];
            assert_eq!(g.observe().attack_info[0].attached_units, 1);
        }
        for c in g.catalog.cards.iter() {
            if let Kind::Pokemon(s) = &c.kind {
                if s.prizes == 1 && !s.tera && s.evolves_from.is_some() {
                    assert!(
                        g.catalog.source(&c.id).unwrap()["rules"]
                            .as_array()
                            .is_none_or(|r| r.is_empty()),
                        "unexpected rule box {}",
                        c.id
                    );
                }
            }
        }
    }

    #[test]
    fn rocket_affiliation_and_flexible_pair_are_not_four_wildcards() {
        let mut g = fixture();
        g.seats[0].field.push(holder("sv10-79", &[]));
        g.seats[0].hand.push(id("sv10-182"));
        assert!(!g
            .legal()
            .iter()
            .any(|a| matches!(a, Action::Attach { slot: 0, .. })));
        choose(&mut g, |a| matches!(a, Action::Attach { slot: 1, .. }));
        let cards = &g.catalog.cards;
        let u = &g.seats[0].field[1];
        for cost in [
            [Darkness, Psychic],
            [Psychic, Psychic],
            [Darkness, Darkness],
            [Psychic, Colorless],
        ] {
            assert_eq!(u.missing(cards, &cost), 0);
        }
        assert_eq!(u.missing(cards, &[Water, Grass]), 2);
        assert_eq!(u.missing(cards, &[Psychic, Darkness, Darkness]), 1);
        let mut mixed = u.clone();
        mixed.energy.push(id("zsv10pt5-86"));
        assert_eq!(mixed.missing(cards, &[Psychic, Darkness, Water]), 0);
        assert_eq!(mixed.missing(cards, &[Psychic, Water, Water]), 1);
        g.seats[0].field[1].stack = vec![id("sv5-3")];
        g.enforce_energy();
        assert!(g.seats[0].field[1].energy.is_empty());
        assert_eq!(g.seats[0].discard, [id("sv10-182")]);
        let mut cn = zh_fixture();
        cn.seats[0].field[0] = Unit::new(zh("cn-a6f59d6f7a2a3542"), 0);
        cn.seats[0].hand = vec![zh("火箭队能量")];
        choose(&mut cn, |a| matches!(a, Action::Attach { slot: 0, .. }));
        assert_eq!(cn.observe().attack_info[0].attached_units, 2);
    }

    #[test]
    fn continuous_grass_metal_lightning_bonuses_require_matching_holder() {
        let mut g = fixture();
        let attachments = ["me3-86", "me3-86", "me4-85", "me5-84", "me5-84"];
        for (key, hp, retreat, bonus) in [
            ("sv5-3", 100, 1, 0),
            ("sv5-112", 90, 0, 0),
            ("sv5-53", g.catalog.cards[id("sv5-53")].stats().hp, 2, 40),
        ] {
            g.seats[0].field[0] = holder(key, &attachments);
            assert_eq!(g.hp(0, 0), hp);
            assert_eq!(g.retreat(0), retreat);
            assert_eq!(g.bonus_damage(0), bonus);
            let u = &g.seats[0].field[0];
            assert_eq!(
                u.missing(
                    &g.catalog.cards,
                    &[Metal, Grass, Grass, Lightning, Lightning]
                ),
                0
            );
        }
    }
    #[test]
    fn water_status_fighting_effect_and_dark_bench_protection_are_distinct() {
        let mut g = fixture();
        for key in ["sv5-44", "sv5-82", "sv5-102"] {
            let mut u = holder(key, &["me3-87", "me4-84", "me5-83"]);
            u.status.special = Some(Condition::Asleep);
            u.status.burned = true;
            u.status.poisoned = true;
            g.seats[1].field.truncate(1);
            g.seats[1].field.push(u);
            g.cleanse();
            let s = g.seats[1].field[1].status;
            assert_eq!(s.poisoned, key != "sv5-44");
            assert_eq!(s.special.is_some(), key != "sv5-44");
            assert_eq!(s.burned, key != "sv5-44");
            assert_eq!(g.protected(1, 1), key == "sv5-82");
            g.hit_bench(1, 1, 20);
            assert_eq!(
                g.seats[1].field[1].damage,
                if key == "sv5-102" { 0 } else { 20 }
            );
        }
    }
    #[test]
    fn psychic_hand_attachment_filters_and_stops_after_first_optional_pick() {
        let mut g = fixture();
        g.seats[0].field[0] = holder("sv5-67", &[]);
        g.seats[0].deck = vec![id("sv5-44"), id("sv5-64"), id("sv5-64")];
        g.seats[0].hand = vec![id("me3-88")];
        assert!(g.observe().searchable.is_empty());
        choose(&mut g, |a| matches!(a, Action::Attach { slot: 0, .. }));
        assert_eq!(g.pending, Some(Pending::PsychicEnergy(2)));
        assert_eq!(g.legal().len(), 2);
        choose(
            &mut g,
            |a| matches!(a,Action::Resolve{index,..} if *index==id("sv5-64")),
        );
        choose(&mut g, |a| matches!(a, Action::Skip));
        assert_eq!(g.phase, Phase::Main);
        assert!(g.attached);
        assert_eq!(g.seats[0].field[1].top(), id("sv5-64"));
        assert_eq!(g.seats[0].deck.len(), 2);
        assert!(g.observe().searchable.is_empty());
    }
    #[test]
    fn nitro_returns_on_own_fire_attack_discard_only() {
        let mut g = fixture();
        g.seats[0].field[0] = holder("sv7-23", &["me4-86", "sve-2", "sve-2"]);
        choose(
            &mut g,
            |a| matches!(a,Action::Attack{attack:0,discard} if discard==&[0]),
        );
        assert_eq!(g.seats[0].hand, [id("me4-86")]);
        let mut g = fixture();
        g.seats[0].field[0] = holder("sv7-23", &["me4-86"]);
        g.seats[0].field.push(holder("sv5-44", &[]));
        choose(&mut g, |a| matches!(a, Action::Retreat { .. }));
        assert_eq!(g.seats[0].discard, [id("me4-86")]);
        assert!(g.seats[0].hand.is_empty());
    }
}
