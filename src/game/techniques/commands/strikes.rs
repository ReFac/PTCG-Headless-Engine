use super::*;
use Area::*;
use Hit::*;

impl Game<'_> {
    /// One target of an attack without a printed Active damage number. Apply
    /// offense, weakness, resistance, defense and finally damage prevention.
    /// The same function is used for a single target or a simultaneous volley.
    pub(in crate::game) fn strike_damage(&mut self, slot: usize, amount: u16, ignore: bool) {
        let a = self.current();
        let b = 1 - a;
        if slot > 0 {
            return self.hit_bench(b, slot, amount);
        }
        if amount == 0 {
            return;
        }
        let cards = &self.catalog.cards;
        let attacker = self.attacker_slot();
        let us = cards[self.seats[a].field[attacker].top()].stats();
        let u = &self.seats[b].field[0];
        let vs = cards[u.top()].stats();
        let s = u.status;
        let bypass = self.link(a, attacker) == Some(Link::ClearWave);
        if !bypass && (self.blocks_damage(a) || s.shield_until >= self.turn) {
            return;
        }
        let amount =
            if let Some((end, None, n, false)) = self.seats[a].field[attacker].status.next_power {
                if end == self.turn {
                    amount.saturating_add(n)
                } else {
                    amount
                }
            } else {
                amount
            };
        let mut d = amount
            .saturating_add(self.bonus_damage(a))
            .saturating_sub(self.link_penalty(a));
        if d == 0 {
            return;
        }
        let weakness = if vs.element == Element::Dragon && self.has_power(a, Power::Fairy) {
            Some(Element::Psychic)
        } else {
            vs.weakness
        };
        if !ignore {
            if !(self.has_tool(b, 0, Tool::Goggles) && cards[u.top()].field_basic())
                && !self.has_link(b, Link::Garden)
                && s.attack_weakness(weakness, self.turn)
                    .is_some_and(|e| self.of_type(a, attacker, e))
            {
                d = d.saturating_mul(self.weakness_factor());
            }
            if vs.resistance.is_some_and(|e| self.of_type(a, attacker, e)) {
                d = d.saturating_sub(vs.resistance_amount)
            }
        }
        if !bypass {
            d = d.saturating_add(s.after_resistance_bonus(self.turn));
            if vs.evolves_from.is_some() && !vs.stage2 {
                d = d.saturating_sub(30 * self.tool_count(b, 0, Tool::Band) as u16)
            }
            d = d.saturating_sub(
                self.modifier(b, Operation::Defense) + self.armor(b, 0) + self.field_defense(b, 0),
            );
            if s.reduce_until >= self.turn {
                d = d.saturating_sub(s.reduction)
            }
            if s.evolved_wall_until >= self.turn && us.evolves_from.is_some() {
                d = d.saturating_sub(100)
            }
        }
        let d = self.protection(b, 0).apply(
            &mut self.seats[b],
            0,
            d,
            bypass,
            &mut self.rng,
            &mut self.coins,
        );
        if d > 0 {
            self.seats[b].field[0].record_hit(d, self.turn);
            self.mark_attack_damage(b, 0);
            self.hit = Some((b, 0, false))
        }
    }
    fn in_area(&self, b: usize, i: usize, area: Area) -> bool {
        let u = &self.seats[b].field[i];
        let c = &self.catalog.cards[u.top()];
        match area {
            Any => true,
            Active => i == 0,
            Bench => i > 0,
            Damaged => u.damage > 0,
            DamagedBench => i > 0 && u.damage > 0,
            AnyEx => c.name.ends_with("ex"),
            BenchEx => i > 0 && c.name.ends_with("ex"),
            ExOrV | BenchExOrV => {
                (area == ExOrV || i > 0)
                    && ["ex", "V", "VMAX", "VSTAR", "V-UNION"]
                        .iter()
                        .any(|s| c.name.ends_with(s))
            }
            Ability => self.power(b, i).is_some(),
            Six => u.damage == 60,
            BasicBench => i > 0 && c.basic(),
            BasicActive => i == 0 && c.basic(),
            LowHp => self.hp(b, i).saturating_sub(u.damage) <= 50,
            SpecialAttached => u
                .energy
                .iter()
                .any(|&id| Filter::Special.accepts(&self.catalog.cards[id])),
        }
    }
    fn inflict(&mut self, i: usize, hit: Hit) {
        let b = 1 - self.current();
        let damage = self.seats[b].field[i].damage;
        match hit {
            Pierce(n) => {
                let a = 1 - b;
                let bonus = if i == 0 { self.bonus_damage(a) } else { 0 };
                let d = n.saturating_add(bonus).saturating_sub(self.link_penalty(a));
                let d = self.protection(b, i).apply(
                    &mut self.seats[b],
                    i,
                    d,
                    true,
                    &mut self.rng,
                    &mut self.coins,
                );
                if d > 0 {
                    self.seats[b].field[i].record_hit(d, self.turn);
                    self.mark_attack_damage(b, i);
                    if i == 0 {
                        self.hit = Some((b, i, false))
                    } else {
                        self.bench_hits |= 1 << i
                    }
                }
            }
            Damage(n) => self.strike_damage(i, n, false),
            Scale(n) => self.strike_damage(i, n.saturating_mul(damage / 10), false),
            NoWeakness(n) => self.strike_damage(i, n, true),
            Tauros => {
                let n = self.seats[1 - b]
                    .field
                    .iter()
                    .filter(|u| {
                        let name = &self.catalog.cards[u.top()].name;
                        name.contains("Tauros") || name.contains("肯泰罗")
                    })
                    .count();
                let amount = self.heads(n) as u16 * 50;
                if n > 0 && self.badge_ready() {
                    self.seats[1 - b].badge_turn = self.turn;
                    return self.defer(Pending::Arena(arena::Decision::TargetRetry {
                        slot: i,
                        flips: n,
                        damage: amount,
                    }));
                }
                self.strike_damage(i, amount, false)
            }
            _ if self.stopped(b, i) => {}
            Multiply(n) => {
                if !self.counter_protected(b, i) {
                    self.seats[b].field[i].damage = damage.saturating_mul(n);
                }
            }
            Defeat => self.seats[b].field[i].damage = self.hp(b, i).max(damage),
            Leave(n) => {
                if !self.counter_protected(b, i) {
                    self.seats[b].field[i].damage = damage.max(self.hp(b, i).saturating_sub(n))
                }
            }
            Counters(n) if !self.counter_protected(b, i) => self.seats[b].field[i].damage += 10 * n,
            Counters(_) => {}
        }
    }
    fn volley(&mut self, area: Area, hit: Hit) {
        let b = 1 - self.current();
        for i in 0..self.seats[b].field.len() {
            if self.in_area(b, i, area) {
                self.inflict(i, hit)
            }
        }
    }
    pub(super) fn strike_start(&mut self, cmd: Command) {
        let a = self.current();
        let b = 1 - a;
        let cards = &self.catalog.cards;
        let u = &self.seats[a].field[0];
        let prizes = (6 - self.seats[b].prizes.len()) as u16;
        match cmd {
            Command::All(area, hit) => self.volley(area, hit),
            When(trigger, area, hit, n) => {
                if self.check_trigger(trigger) {
                    self.choose_command(Strike(area, hit, n, 0))
                }
            }
            HurtSelf(n, t) => {
                if self.check_trigger(t) {
                    self.friendly_damage(a, 0, n)
                }
            }
            Knockout(t, recoil) => {
                if self.check_trigger(t) {
                    self.inflict(0, Defeat)
                }
                if recoil > 0 {
                    self.friendly_damage(a, 0, recoil)
                }
            }
            BothKnockedOut => {
                self.inflict(0, Defeat);
                self.seats[a].field[0].damage = self.hp(a, 0)
            }
            LastTen => {
                self.inflict(0, Leave(10));
                self.friendly_damage(a, 0, 120)
            }
            Split => {
                self.seats[a].field[0].status.no_attack_until = self.turn + 2;
                self.choose_command(Strike(Any, Counters(9), 1, 0));
            }
            HealAllBasic => {
                for i in 0..self.seats[a].field.len() {
                    if cards[self.seats[a].field[i].top()].basic() {
                        self.recover(a, i, 100)
                    }
                }
            }
            CoinHeal => {
                if self.heads(1) > 0 {
                    self.recover(a, 0, 30)
                }
            }
            BothBench(n, wounded) => {
                let area = if wounded { DamagedBench } else { Bench };
                self.volley(area, Damage(n));
                for i in 1..self.seats[a].field.len() {
                    if self.in_area(a, i, area) {
                        self.friendly_damage(a, i, n)
                    }
                }
            }
            PrizeSplash => self.volley(Bench, Damage(prizes * 10)),
            PrizeArc => self.choose_command(Strike(Bench, Damage(prizes * 60), 1, 0)),
            FieldScale => self.choose_command(Strike(
                Any,
                Damage(20 * special::total_units(cards, &u.energy, self.holder(a, u)) as u16),
                1,
                0,
            )),
            PowerMill => {
                let n =
                    special::typed_units(cards, &u.energy, self.holder(a, u), Element::Fighting);
                self.technique(Technique::Mill(false, n), 0, 0, false);
            }
            EnergyMill => {
                let p = &mut self.seats[a];
                let mut n = 0;
                let top = p.deck.split_off(p.deck.len().saturating_sub(6));
                for id in top {
                    p.revealed_returns.push(id);
                    if Filter::Energy.accepts(&cards[id]) {
                        p.discard.push(id);
                        n += 1
                    } else {
                        p.deck.push(id)
                    }
                }
                p.deck.shuffle(&mut self.rng);
                self.choose_command(Strike(Any, Damage(n * 60), 1, 0))
            }
            StadiumSplash => {
                if self.stadium.is_some() {
                    self.volley(Bench, Damage(30));
                    self.remove_stadium()
                }
            }
            GrassCounters => {
                let p = &mut self.seats[a];
                let mut n = 0;
                p.discard.retain(|&id| {
                    if Filter::Printed(Element::Grass).accepts(&cards[id]) {
                        p.deck.push(id);
                        p.revealed_returns.push(id);
                        n += 1;
                        false
                    } else {
                        true
                    }
                });
                p.deck.shuffle(&mut self.rng);
                self.choose_command(Strike(Any, Counters(2 * n), 1, 0))
            }
            HeadsOrTails => {
                if self.heads(1) > 0 {
                    self.volley(BasicActive, Defeat)
                } else {
                    self.choose_command(Strike(BasicBench, Defeat, 1, 0))
                }
            }
            FieldCounters => {
                let count = self.seats[a]
                    .field
                    .iter()
                    .filter(|u| matches!(cards[u.top()].name.as_str(), "一家鼠" | "Maushold"))
                    .count();
                self.volley(Any, Counters(count as u16))
            }
            Recoil => self.friendly_damage(a, 0, u.damage),
            RecoilAll => {
                self.volley(Any, Damage(50));
                self.friendly_damage(a, 0, 130)
            }
            PivotAll => {
                self.volley(Any, Damage(10));
                self.technique(Pivot(false), 0, 0, false)
            }
            WoundedAll => {
                self.volley(Damaged, Damage(50));
                for i in 1..self.seats[a].field.len() {
                    if self.in_area(a, i, Damaged) {
                        self.friendly_damage(a, i, 50)
                    }
                }
            }
            _ => self.choose_command(cmd),
        }
    }
    pub(super) fn strike_choices(&self, cmd: Command, add: &mut impl FnMut(usize, usize)) -> bool {
        let a = self.current();
        let b = 1 - a;
        match cmd {
            Strike(area, _, _, mask) => {
                for i in 0..self.seats[b].field.len() {
                    if mask & (1 << i) == 0 && self.in_area(b, i, area) {
                        add(i, 0)
                    }
                }
            }
            Transfer(ancient, rocket, any) => {
                for (i, u) in self.seats[a].field.iter().enumerate().skip(1) {
                    let c = &self.catalog.cards[u.top()];
                    if u.damage > 0
                        && (!ancient || c.stats().ancient)
                        && (!rocket || c.affiliation("火箭队的", "Team Rocket"))
                    {
                        for j in 0..if any { self.seats[b].field.len() } else { 1 } {
                            if !self.stopped(b, j) && !self.counter_protected(b, j) {
                                add(i, j)
                            }
                        }
                    }
                }
            }
            TransferEnemy => {
                if !self.stopped(b, 0) {
                    for (i, u) in self.seats[b].field.iter().enumerate().skip(1) {
                        if !self.stopped(b, i) && u.damage > 0 {
                            add(i, 0)
                        }
                    }
                }
                return true;
            }
            HealAncient => {
                for (i, u) in self.seats[a].field.iter().enumerate().skip(1) {
                    if u.damage > 0
                        && self.catalog.cards[u.top()].stats().ancient
                        && self.can_heal(a, i)
                    {
                        add(i, 0)
                    }
                }
            }
            _ => unreachable!(),
        }
        false
    }
    pub(super) fn strike_finish(&mut self, cmd: Command, choice: Option<(usize, usize)>) {
        let a = self.current();
        let b = 1 - a;
        if let Strike(area, hit, n, mut mask) = cmd {
            if let Some((slot, _)) = choice {
                mask |= 1 << slot;
                if n > 1 {
                    return self.choose_command(Strike(area, hit, n - 1, mask));
                }
            }
            for i in 0..self.seats[b].field.len() {
                if mask & (1 << i) != 0 {
                    self.inflict(i, hit)
                }
            }
        } else if let Some((slot, index)) = choice {
            match cmd {
                Transfer(..) => {
                    let damage = std::mem::take(&mut self.seats[a].field[slot].damage);
                    self.seats[b].field[index].damage += damage;
                }
                TransferEnemy => {
                    self.seats[b].field[slot].damage -= 10;
                    self.seats[b].field[0].damage += 10;
                    self.choose_command(cmd)
                }
                HealAncient => self.recover(a, slot, 100),
                _ => unreachable!(),
            }
        }
    }
}
