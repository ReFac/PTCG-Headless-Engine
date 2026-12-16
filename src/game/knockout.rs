//! One wave has one board snapshot. Resolve every knocked-out Pokémon's
//! effects and prize modifiers before removing any source from the field.
use super::*;

#[derive(Clone, Copy, Default)]
struct Source {
    ex: bool,
    bounty: bool,
    active_bonus: usize,
}

struct Knockout {
    owner: usize,
    slot: usize,
    prizes: usize,
    damage: bool,
    legacy: bool,
    return_stack: bool,
}

impl Game<'_> {
    /// Called at the damage step, before devolution, moving counters or
    /// losing an HP bonus. A subsequent KO can have a different cause.
    pub(super) fn mark_attack_damage(&mut self, owner: usize, slot: usize) {
        let hp = self.hp(owner, slot);
        let u = &mut self.seats[owner].field[slot];
        u.lethal_hit = (u.damage >= hp).then(|| u.top());
    }

    pub(super) fn lethal_damage(&self, a: usize, i: usize) -> bool {
        let u = &self.seats[a].field[i];
        u.lethal_hit == Some(u.top()) && u.damage >= self.hp(a, i)
    }

    pub(super) fn ko_coin(&mut self, owner: usize) -> bool {
        // Psyduck affects flips made by its opponent on that opponent's
        // next turn. A defensive trigger is flipped by the defender.
        let old = self.coins.forced;
        self.coins.forced = owner == self.current()
            && self.resume != Resume::NextTurn
            && self.seats[owner].locks.tails == self.turn;
        let heads = flip_coin(&mut self.rng, &mut self.coins, false);
        self.coins.forced = old;
        heads
    }

    fn knockout_source(&self) -> Source {
        let current = self.current();
        let p = &self.seats[current];
        if p.promote || (self.hit.is_none() && self.bench_hits == 0) {
            return Source::default();
        }
        let slot = self
            .post_switch
            .filter(|&(a, _)| a == current)
            .map_or(self.attacker_slot(), |(_, i)| i);
        let Some(attacker) = p.field.get(slot) else {
            return Source::default();
        };
        let c = &self.catalog.cards[attacker.top()];
        Source {
            ex: c.stats().prizes > 1,
            bounty: self.link(current, slot) == Some(Link::BasicBounty),
            active_bonus: usize::from(self.briar && c.stats().tera)
                + 3 * usize::from(p.trainer.anthea && c.affiliation("N的", "N")),
        }
    }

    /// Defensive abilities with a flip precede Wonder Kiss. Preserve the
    /// difference between reducing by one and taking no prizes at all.
    fn defensive_awards(&mut self, faint: [u16; 2]) -> [[Option<usize>; 9]; 2] {
        let mut modifiers = [[Some(0); 9]; 2];
        for a in [self.current(), 1 - self.current()] {
            let mask = faint[a];
            for (slot, value) in modifiers[a].iter_mut().enumerate() {
                if mask & (1 << slot) == 0 {
                    continue;
                }
                match self.link(a, slot) {
                    Some(Link::Mirage)
                        if slot == 0 && !self.seats[a].promote && self.ko_coin(a) =>
                    {
                        *value = Some(1)
                    }
                    Some(Link::ShatteringCrystal) if self.ko_coin(a) => *value = None,
                    _ => {}
                }
            }
        }
        modifiers
    }

    fn plan_ko(
        &mut self,
        owner: usize,
        slot: usize,
        source: Source,
        reduction: Option<usize>,
        wonder: bool,
        first_wave: bool,
    ) -> Knockout {
        let active = slot == 0 && !self.seats[owner].promote;
        let extra = active && wonder && self.ko_coin(1 - owner);
        let u = &self.seats[owner].field[slot];
        let c = &self.catalog.cards[u.top()];
        let damage = first_wave
            && owner != self.current()
            && self.resume != Resume::NextTurn
            && self.lethal_damage(owner, slot);
        let mut more = c.stats().prizes + usize::from(extra);
        let mut less = reduction.unwrap_or(0);
        let mut none = reduction.is_none() || c.relic() == Some(equipment::Relic::Doll);
        let mut legacy = false;
        let mut return_stack = false;
        if self.resume != Resume::NextTurn
            && owner != self.current()
            && u.status.bonus_prize_turn == self.turn
        {
            more += 2;
        }
        if damage {
            let link = self.link(owner, slot);
            // Infinite Shadow replaces the discard. Mentally Calm is checked
            // on this wave's shared board, before either player loses a source.
            return_stack = link == Some(Link::InfiniteShadow) && !self.return_locked(owner);
            none |= source.ex && link == Some(Link::FragileHusk);
            less += usize::from(
                link == Some(Link::OhNoYouDont) && self.named(owner, "桃歹郎ex", "Pecharunt ex"),
            );
            less += usize::from(
                source.ex
                    && self.of_type(owner, slot, Element::Darkness)
                    && self.has_link(owner, Link::ShadowyConcealment),
            );
            less += usize::from(
                self.venue_for(owner) == Some(Stadium::Summit)
                    && self.of_type(owner, slot, Element::Colorless),
            );
            legacy = !self.seats[owner].legacy_used
                && u.energy.iter().any(|&id| {
                    matches!(self.catalog.cards[id].kind, Kind::Special(Special::Legacy))
                });
            less += usize::from(legacy);
            for tool in self.active_tools(owner, slot) {
                match tool {
                    Tool::Pearl if c.affiliation("莉莉艾的", "Lillie") => less += 1,
                    Tool::LuxCape if !c.stats().has_rule_box => more += 1,
                    _ => {}
                }
            }
            more += usize::from(source.bounty && c.field_basic());
            more += usize::from(self.hit == Some((owner, slot, true)));
            if active {
                more += source.active_bonus;
            }
        }
        // Sum adjustments per target before clamping. Reductions can cancel
        // bonus prizes but cannot consume a different target's prizes.
        let prizes = if none { 0 } else { more.saturating_sub(less) };
        Knockout {
            owner,
            slot,
            prizes,
            damage,
            legacy,
            return_stack,
        }
    }

    fn commit_ko(&mut self, event: Knockout, take: &mut [usize; 2]) {
        let Knockout {
            owner,
            slot,
            prizes,
            damage,
            legacy,
            return_stack,
        } = event;
        let current = self.current();
        let p = &mut self.seats[owner];
        let c = &self.catalog.cards[p.field[slot].top()];
        if self.resume != Resume::NextTurn && owner != current {
            p.last_ko = self.turn;
            if c.affiliation("火箭队的", "Team Rocket") {
                p.rocket_ko = self.turn;
            }
            if damage {
                p.last_damage_ko = self.turn;
                if c.affiliation("赫普的", "Hop") {
                    p.hop_lost = self.turn;
                }
                if c.stats().element == Element::Fighting {
                    p.fighting_lost = self.turn;
                }
                if c.affiliation("阿响的", "Ethan") {
                    p.ethan_lost = self.turn;
                }
            }
        }
        take[1 - owner] += prizes;
        p.legacy_used |= legacy;
        p.knockout_count += 1;
        if let Some(exits) = &mut p.audit_knockouts {
            exits.push(audit::Exit::new(&p.field[slot], slot));
        }
        if return_stack {
            p.hand.append(&mut p.field[slot].stack);
        }
        if slot == 0 {
            p.promote = true;
        }
        self.discard_unit(owner, slot);
    }

    pub(super) fn finish_attack_knockouts(&mut self) {
        // Snapshot the attacker's identity before effects move either stack.
        // Promotion or trimming can request a second KO check in this same
        // phase, but must never repeat these exits.
        let current = self.current();
        let source = self.knockout_source();
        let p = &self.seats[current];
        if !p.promote && p.field[0].history.return_after_attack {
            self.shuffle_unit(current, 0);
        }
        self.pending_exits();
        self.knockout_waves(source);
    }

    pub(super) fn resolve_knockouts(&mut self) {
        self.knockout_waves(self.knockout_source())
    }

    pub(super) fn after_replacement(&mut self) {
        // Losing a Benched source or promoting a suppressor changes HP
        // immediately. Do not draw, tick poison, or heal before this check.
        self.remember_suppression();
        self.cleanse();
        self.resolve_knockouts();
        self.advance()
    }

    fn knockout_waves(&mut self, source: Source) {
        self.check_entries();
        let mut take = [0; 2];
        let mut first_wave = true;
        loop {
            let mut faint = [0_u16; 2];
            for (i, p) in self.seats.iter().enumerate() {
                for (j, u) in p.field.iter().enumerate() {
                    if u.damage >= self.hp(i, j) {
                        faint[i] |= 1 << j;
                    }
                }
            }
            if faint == [0, 0] {
                break;
            }
            let reductions = self.defensive_awards(faint);
            let wonder = [0, 1].map(|i| self.has_power(i, Power::PrizeFlip));
            let mut wave = Vec::new();
            for i in [self.current(), 1 - self.current()] {
                for slot in (0..self.seats[i].field.len()).rev() {
                    if faint[i] & (1 << slot) != 0 {
                        wave.push(self.plan_ko(
                            i,
                            slot,
                            source,
                            reductions[i][slot],
                            wonder[1 - i],
                            first_wave,
                        ));
                    }
                }
            }
            for ko in wave {
                self.commit_ko(ko, &mut take);
            }
            first_wave = false;
        }
        if self.hit.is_some() || self.bench_hits != 0 {
            for p in &mut self.seats {
                for u in &mut p.field {
                    u.lethal_hit = None;
                    u.survived_hit = false;
                }
            }
        }
        self.bench_hits = 0;
        self.hit = None;
        if !self.offer_lucky(take) {
            self.check_score();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{choose, fixture, id, zh, zh_fixture};

    fn mon(name: &str) -> Unit {
        Unit::new(id(name), 0)
    }
    fn attack(g: &mut Game<'_>) {
        choose(g, |a| matches!(a, Action::Attack { attack: 0, .. }));
    }
    fn summit(g: &mut Game<'_>) {
        g.stadium = Some((1, id("me6-96")));
        g.stadium_partner = Some(id("me6-97"));
    }

    // Official Legendary Summit FAQ: Claydol hits Toucannon, then
    // Trumbeak is Knocked Out by the change to max HP, not by damage.
    #[test]
    fn devolution_is_not_damage_even_when_the_attack_also_hit() {
        for stadium in [false, true] {
            for legacy in [false, true] {
                let mut g = fixture();
                let mut attacker = mon("me4-47");
                attacker.energy.push(id("sve-6"));
                g.seats[0].field[0] = attacker;
                let mut bird = mon("me5-66");
                bird.stack.extend([id("me5-67"), id("me5-68")]);
                bird.damage = 70;
                if legacy {
                    bird.energy.push(id("sv6-167"));
                }
                g.seats[1].field = vec![bird, mon("sv5-44")];
                if stadium {
                    summit(&mut g);
                }
                attack(&mut g);
                assert_eq!(g.phase, Phase::Promote);
                assert_eq!(g.seats[1].hand, [id("me5-68")]);
                assert!(g.seats[1].discard.contains(&id("me5-67")));
                assert_eq!(g.seats[0].prizes.len(), 5);
                assert_eq!(g.seats[1].last_ko, 3);
                assert_eq!(g.seats[1].last_damage_ko, 0);
                assert!(!g.seats[1].legacy_used);
            }
        }
    }

    #[test]
    fn two_discounts_cancel_the_extra_prize_per_victim() {
        for pearl in [false, true] {
            for legacy in [false, true] {
                let mut g = fixture();
                let mut hydreigon = mon("rsv10pt5-67");
                hydreigon.energy = vec![id("sve-7"); 5];
                g.seats[0].field[0] = hydreigon;
                let mut cutiefly = mon("sv9-66");
                if pearl {
                    cutiefly.tool = Some(id("sv9-151"));
                }
                if legacy {
                    cutiefly.energy.push(id("sv6-167"));
                }
                g.seats[1].field = vec![cutiefly, mon("sv5-44")];
                attack(&mut g);
                assert_eq!(g.phase, Phase::Promote);
                assert_eq!(
                    g.seats[0].prizes.len(),
                    4 + usize::from(pearl) + usize::from(legacy)
                );
                assert_eq!(g.seats[1].legacy_used, legacy);
                assert_eq!(g.seats[1].last_damage_ko, 3);
            }
        }
    }

    #[test]
    fn losing_a_health_aura_cannot_upgrade_an_earlier_hit_to_a_damage_ko() {
        for swap in [true, false] {
            let mut g = fixture();
            let mut victim = mon("sv5-44");
            victim.damage = 80;
            victim.energy.push(id("sv6-167"));
            g.seats[1].field = vec![mon("sv5-44"), mon("sv9-37"), victim];
            if swap {
                g.seats[1].field.swap(1, 2);
            }
            let aura = if swap { 2 } else { 1 };
            let other = 3 - aura;
            assert_eq!(g.hp(1, other), 150);
            g.hit_bench(1, other, 40);
            g.hit_bench(1, aura, 180);
            g.finish_turn();
            assert!(!g.seats[1].legacy_used);
            assert_eq!(g.seats[1].field.len(), 1);
            assert_eq!(g.seats[0].prizes.len(), 4);
        }
    }

    #[test]
    fn simultaneous_ko_uses_one_snapshot_independent_of_bench_order() {
        for swap in [false, true] {
            let mut g = fixture();
            g.seats[0].field[0] = mon("sv9-30");
            g.seats[1].field = vec![mon("sv5-44"), mon("me2-56"), mon("me2-62")];
            if swap {
                g.seats[1].field.swap(1, 2);
            }
            for i in 1..=2 {
                g.hit_bench(1, i, 400);
            }
            g.finish_turn();
            // Both Darkness Pokémon benefit even when Mega Gengar ex itself
            // leaves in the same wave. The effect does not carry to later KOs.
            assert_eq!(g.seats[0].prizes.len(), 4);
            assert_eq!(g.seats[1].knockout_count, 2);
            assert!(!g.has_link(1, Link::ShadowyConcealment));
        }
    }

    #[test]
    fn every_combination_of_simultaneous_prize_and_empty_field_wins() {
        for first in 0..=1 {
            for mask in 0..16u8 {
                let mut g = fixture();
                g.first = first;
                g.actor = first;
                let mut conditions = [0u8; 2];
                for a in 0..2 {
                    let p = &mut g.seats[a];
                    p.field = vec![mon("sv5-44")];
                    p.field[0].damage = 110;
                    if mask & (1 << a) != 0 {
                        p.prizes.truncate(1);
                        conditions[a] += 1;
                    }
                    if mask & (4 << a) != 0 {
                        conditions[1 - a] += 1;
                    } else {
                        p.field.push(mon("sv5-44"));
                    }
                }
                g.settle_main();
                assert_eq!(g.seats.each_ref().map(|s| s.knockout_count), [1, 1]);
                if conditions == [0, 0] {
                    assert_eq!((g.phase, g.actor), (Phase::Promote, 1 - first));
                    g.step(0).unwrap();
                    assert_eq!((g.phase, g.actor), (Phase::Promote, first));
                    g.step(0).unwrap();
                    assert_eq!((g.phase, g.actor), (Phase::Main, first));
                    assert!(g.outcome.is_none());
                } else {
                    let end = g.outcome.unwrap();
                    if conditions[0] == conditions[1] {
                        assert_eq!(end.reason, Reason::Simultaneous);
                        assert!(end.winner.is_none());
                    } else {
                        assert_eq!(end.winner, Some(usize::from(conditions[1] > conditions[0])));
                    }
                }
            }
        }
    }

    #[test]
    fn plentiful_pollen_expires_before_checkup() {
        for checkup in [true, false] {
            let mut g = fixture();
            g.seats[1].field = vec![mon("sv5-44"), mon("sv5-44")];
            let v = &mut g.seats[1].field[0];
            v.status.bonus_prize_turn = 3;
            v.damage = if checkup { 100 } else { 110 };
            v.status.poisoned = checkup;
            g.finish_turn();
            assert_eq!(g.seats[0].prizes.len(), if checkup { 5 } else { 3 });
            assert_eq!(g.seats[1].last_ko, if checkup { 0 } else { 3 });
        }
    }

    #[test]
    fn psyduck_does_not_force_the_other_players_knockout_coin() {
        let mut both = [false; 2];
        for seed in 0..24 {
            let mut g = zh_fixture();
            g.seats[0].locks.tails = g.turn;
            g.seats[0]
                .field
                .push(Unit::new(zh("cn-0233f7aacbd89757"), 0));
            g.seats[1].field[0] = Unit::new(zh("cn-dd5b6973f6966040"), 0);
            g.seats[1].field[0].damage = 500;
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            g.coins.forced = true;
            g.settle_main();
            assert_eq!(g.audit_coins().len(), 2);
            let mirage = g.audit_coins()[0];
            both[usize::from(mirage)] = true;
            assert!(!g.audit_coins()[1]);
            assert_eq!(g.seats[0].prizes.len(), 4 + usize::from(mirage));
        }
        assert_eq!(both, [true, true]);
    }
}
