//! Attack-damage triggers use the original hit masks. Counter placement,
//! checkup damage and health changes do not count as damage from an attack.
use crate::game::*;
use Link::*;

impl Game<'_> {
    pub(in crate::game) fn mill_top(&mut self, a: usize, amount: usize) {
        if a != self.current() && !self.seats[a].promote && self.has_tool(a, 0, Tool::Patrol) {
            return;
        }
        let p = &mut self.seats[a];
        let start = p.discard.len();
        for _ in 0..amount.min(p.deck.len()) {
            p.discard.push(p.deck.pop().unwrap())
        }
        self.after_mill(a, start);
    }
    /// Only the cards just discarded from the opponent's deck can trigger.
    /// The resulting mill is on the current player's own turn and cannot loop.
    pub(in crate::game) fn after_mill(&mut self, a: usize, start: usize) {
        if a == self.current() {
            return;
        }
        let dropped = self.seats[a].discard[start..].iter().filter(|&&id|
            matches!(&self.catalog.cards[id].kind, Kind::Pokemon(s) if s.power==Some(Power::Link(StartlingDrop)))
        ).count();
        if dropped != 0 {
            self.mill_top(1 - a, 8 * dropped);
        }
    }
    pub(in crate::game) fn react_to_damage(&mut self, a: usize) {
        let mut counters = 0;
        let mut discard = 0;
        let mut destiny = 0;
        let cards = &self.catalog.cards;
        for (i, u) in self.seats[a].field.iter().enumerate() {
            if self.bench_hits & (1 << i) == 0
                && !self.hit.is_some_and(|(b, j, _)| (b, j) == (a, i))
            {
                continue;
            }
            if i == 0
                && matches!(
                    cards[u.top()].name.as_str(),
                    "弱丁鱼" | "弱丁鱼ex" | "Wishiwashi" | "Wishiwashi ex"
                )
            {
                counters += 3 * self.link_count(a, Schooling) as u16
            }
            if i == 0 && self.of_type(a, i, Element::Darkness) {
                counters += self.link_count(a, SpitefulSwirl) as u16;
            }
            match self.link(a, i) {
                Some(NeedlyArmor) if i == 0 => {
                    counters += 3 * self.power_units(a, i, Some(Element::Grass)) as u16
                }
                Some(CustomTrap) if i == 0 && u.tool.is_some() => counters += 5,
                Some(StrikeBack) if i == 0 => counters += 3,
                Some(Solidarity) if i == 0 => {
                    counters += 3 * self.seats[a]
                        .field
                        .iter()
                        .filter(|v| {
                            matches!(
                                cards[v.top()].name.as_str(),
                                "一对鼠"
                                    | "一家鼠"
                                    | "一家鼠ex"
                                    | "Tandemaus"
                                    | "Maushold"
                                    | "Maushold ex"
                            )
                        })
                        .count() as u16
                }
                Some(Counterattack) => {
                    counters += 2 * self.power_units(a, i, Some(Element::Metal)) as u16
                }
                Some(Halloween) if self.lethal_damage(a, i) => discard += 2,
                Some(LastWord | DestinyBurst)
                    if (i == 0 || self.link(a, i) == Some(LastWord))
                        && self.lethal_damage(a, i) =>
                {
                    destiny += 1
                }
                _ => {}
            }
        }
        let attacker = self.attacker_slot();
        if !self.ability_counter_target(1 - a, attacker) {
            counters = 0;
        }
        if !self.ability_target(1 - a, attacker) {
            destiny = 0;
        }
        if destiny > 0 {
            let hp = self.hp(1 - a, attacker);
            for _ in 0..destiny {
                if self.ko_coin(a) {
                    self.seats[1 - a].field[attacker].damage = hp;
                }
            }
        }
        let p = &mut self.seats[1 - a];
        p.field[attacker].damage += counters * 10;
        for _ in 0..discard.min(p.hand.len()) {
            p.discard
                .push(p.hand.remove(self.rng.gen_range(0..p.hand.len())))
        }
    }
}
