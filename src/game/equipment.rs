//! A fossil is an Item in every zone except a Pokémon slot. Storing the
//! original physical ID on the stack preserves deck legality and zone audits.
use super::*;
use crate::cards::Stats;
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Relic {
    Dome,
    Doll,
    Amber,
    Cover,
    Root,
    Plume,
    Helix,
    Jaw,
    Sail,
    Armor,
    Skull,
}
impl Relic {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        use Relic::*;
        Some(match name {
            "Antique Jaw Fossil" => Jaw,
            "Antique Sail Fossil" => Sail,
            "Antique Armor Fossil" => Armor,
            "Antique Skull Fossil" => Skull,
            "古老的甲壳化石" => Dome,
            "卡比兽娃娃" => Doll,
            "古老的秘密琥珀" => Amber,
            "古老的背盖化石" | "Antique Cover Fossil" => Cover,
            "古老的根状化石" | "Antique Root Fossil" => Root,
            "古老的羽毛化石" | "Antique Plume Fossil" => Plume,
            "古老的贝壳化石" => Helix,
            _ => return None,
        })
    }
    pub(crate) fn stats(self) -> &'static Stats {
        use Relic::*;
        static TABLE: std::sync::OnceLock<[Stats; 11]> = std::sync::OnceLock::new();
        &TABLE.get_or_init(|| {
            [
                Dome, Doll, Amber, Cover, Root, Plume, Helix, Jaw, Sail, Armor, Skull,
            ]
            .map(|k| Stats {
                printed_basic: false,
                stage2: false,
                ancient: false,
                future: false,
                has_rule_box: false,
                tera: false,
                power: match k {
                    Jaw => Some(Power::JawFossil),
                    Sail => Some(Power::SailFossil),
                    Armor => Some(Power::ArmorFossil),
                    Skull => Some(Power::Reflect(3)),
                    Dome => Some(Power::Armor(30)),
                    Amber => Some(Power::AmberFossil),
                    Root => Some(Power::RootFossil),
                    Helix => Some(Power::HelixFossil),
                    Cover => Some(Power::Veil),
                    _ => None,
                },
                hp: if k == Doll { 120 } else { 60 },
                element: Element::Colorless,
                weakness: None,
                resistance: None,
                resistance_amount: 0,
                retreat: 0,
                evolves_from: None,
                prizes: usize::from(k != Doll),
                attacks: vec![],
            })
        })[self as usize]
    }
}
impl Card {
    pub fn relic(&self) -> Option<Relic> {
        if let Kind::Trainer(Trainer::Relic(k)) = self.kind {
            Some(k)
        } else {
            None
        }
    }
    pub fn field_basic(&self) -> bool {
        self.basic() || self.relic().is_some()
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Event {
    Fan(usize),
    /// 0 for the survival Ability first, 1 for Survival Brace first.
    SurvivalOrder(usize),
    Baton(usize, u8),
    Hope(usize, u8),
    /// Resolve 0 for Amarys first, 1 for Powerglass first.
    EndOrder(usize),
    Glass(usize),
    Ambush,
}
pub(super) struct Protection {
    rule: abilities::DamageRule,
    berries: u8,
    threshold: Option<u16>,
    survive: Option<(usize, u16)>,
}
impl Protection {
    /// Apply the counters to the target, returning actual damage for reactions.
    /// Surviving a knockout with 10 HP changes the counters, not the damage dealt.
    pub(super) fn apply(
        self,
        p: &mut Seat,
        i: usize,
        mut d: u16,
        bypass: bool,
        rng: &mut ChaCha8Rng,
        coins: &mut Coins,
    ) -> u16 {
        let unit = &mut p.field[i];
        if d == 0 {
            return 0;
        }
        let mut consume = if bypass { 0 } else { self.berries };
        d = d.saturating_sub(60 * consume.count_ones() as u16);
        // Damage reductions precede the final damage threshold and KO effects.
        // Shred bypasses damage modifiers, but not a replacement for a KO.
        if !bypass && self.threshold.is_some_and(|limit| d <= limit)
            || self.rule.prevents(d, bypass, rng, coins)
        {
            d = 0;
        }
        let dealt = d;
        let brace = self.survive.filter(|&(_, hp)| unit.damage == 0 && d >= hp);
        if let (Some((_, hp)), Some(link @ (Link::Sturdy | Link::Guts))) = (brace, self.rule.link) {
            // Either order leaves exactly 10 HP. Defer only the decision
            // about which effect to apply first (and whether to use the Tool).
            unit.survival_order = Some(link);
            d = hp.saturating_sub(10);
        } else {
            d = self.rule.after_survival(d, rng, coins);
            if let Some((index, hp)) = brace {
                if d >= hp {
                    consume |= 1 << index;
                    d = hp.saturating_sub(10);
                }
            }
        }
        for index in (0..4).rev() {
            if consume & (1 << index) != 0 {
                p.discard.push(unit.remove_tool(index))
            }
        }
        unit.survived_hit = d < dealt;
        unit.damage = unit.damage.saturating_add(d);
        dealt
    }
}
impl Game<'_> {
    pub(super) fn protection(&self, owner: usize, i: usize) -> Protection {
        use Tool::*;
        let mut result = Protection {
            rule: self.damage_rule(owner, i),
            berries: 0,
            threshold: self.seats[owner].field[i]
                .status
                .harden
                .filter(|&(_, end)| end >= self.turn)
                .map(|(limit, _)| limit),
            survive: None,
        };
        for (index, tool) in self.active_tools(owner, i).enumerate() {
            let element = match tool {
                Survival => {
                    result.survive = Some((index, self.hp(owner, i)));
                    continue;
                }
                Payapa => Element::Psychic,
                Babiri => Element::Metal,
                Passho => Element::Water,
                Haban => Element::Dragon,
                Colbur => Element::Darkness,
                Occa => Element::Fire,
                _ => continue,
            };
            if self.of_type(1 - owner, self.attacker_slot(), element) {
                result.berries |= 1 << index
            }
        }
        result
    }
    pub(super) fn gear_choices(&self, event: Event) -> Vec<Action> {
        use Event::*;
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        match event {
            SurvivalOrder(slot) => {
                add(slot, 0);
                add(slot, 1);
                return out;
            }
            Fan(_) | Baton(..) => {
                let owner = if matches!(event, Fan(_)) { 1 - a } else { a };
                let source = if matches!(event, Fan(_)) {
                    self.attacker_slot()
                } else {
                    0
                };
                let side = &self.seats[owner];
                for slot in 1..side.field.len() {
                    if slot == source || side.field[slot].damage >= self.hp(owner, slot) {
                        continue;
                    }
                    for (j, &id) in side.field[source].energy.iter().enumerate() {
                        if (matches!(event, Fan(_)) || matches!(cards[id].kind, Kind::Energy(_)))
                            && self.holder(owner, &side.field[slot]).allows(&cards[id])
                        {
                            add(slot, j)
                        }
                    }
                }
            }
            Hope(..) => {
                for &id in &p
                    .deck
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    add(0, id)
                }
            }
            EndOrder(_) => {
                add(0, 0);
                add(0, 1);
                return out;
            }
            Glass(_) => {
                for (i, &id) in p.discard.iter().enumerate() {
                    if matches!(cards[id].kind, Kind::Energy(_)) && !p.discard[..i].contains(&id) {
                        add(0, i)
                    }
                }
            }
            Ambush => {
                for (i, u) in q.field.iter().enumerate() {
                    if u.damage > 0 {
                        add(i, 0)
                    }
                }
            }
        }
        // Amulet of Hope searches for unrestricted cards. The first
        // selection is mandatory if the deck is nonempty.
        if out.is_empty() || !matches!(event, Fan(_) | Ambush | Hope(_, 3)) {
            out.push(Action::Skip)
        }
        out
    }
    pub(super) fn gear_resolve(&mut self, event: Event, choice: Option<(usize, usize)>) {
        use Event::*;
        let a = self.actor;
        if let Some((slot, i)) = choice {
            match event {
                SurvivalOrder(attached) => {
                    let link = self.seats[a].field[attached].survival_order.take().unwrap();
                    if i == 1 || (link == Link::Guts && !self.ko_coin(a)) {
                        let p = &mut self.seats[a];
                        let u = &mut p.field[attached];
                        let pos = u.tools().position(|id| {
                            matches!(self.catalog.cards[id].kind, Kind::Tool(Tool::Survival))
                        });
                        if let Some(j) = pos {
                            p.discard.push(u.remove_tool(j));
                        }
                    }
                }
                Fan(_) | Baton(..) => {
                    let (owner, source) = if matches!(event, Fan(_)) {
                        (1 - a, self.attacker_slot())
                    } else {
                        (a, 0)
                    };
                    let side = &mut self.seats[owner];
                    let id = side.field[source].energy.remove(i);
                    side.field[slot].energy.push(id);
                    if let Baton(next, n @ 2..) = event {
                        return self.defer(Pending::Equipment(Baton(next, n - 1)));
                    }
                }
                Hope(start, n) => {
                    let p = &mut self.seats[a];
                    let j = p.deck.iter().position(|&id| id == i).unwrap();
                    p.hand.push(p.deck.remove(j));
                    if n > 1 && !p.deck.is_empty() {
                        return self.defer(Pending::Equipment(Hope(start, n - 1)));
                    }
                }
                EndOrder(_) if i == 0 => self.resolve_amarys(),
                EndOrder(_) => {}
                Glass(_) => {
                    let p = &mut self.seats[a];
                    p.field[0].energy.push(p.discard.remove(i))
                }
                Ambush => self.strike_damage(slot, 100, false),
            }
        }
        match event {
            SurvivalOrder(_) => {
                self.actor = self.current();
                self.finish_turn()
            }
            EndOrder(n) => self.offer_glass(n),
            Glass(n) if n > 1 => self.offer_glass(n - 1),
            Glass(_) => self.end_cleanup(),
            Ambush => self.finish_turn(),
            Hope(start, _) => {
                self.seats[a].deck.shuffle(&mut self.rng);
                self.reactive_tools(start)
            }
            Fan(next) | Baton(next, _) => self.reactive_tools(next),
        }
    }
    pub(super) fn reactive_tools(&mut self, start: usize) {
        let a = 1 - self.current();
        for cursor in start..4 * self.seats[a].field.len() {
            let i = cursor / 4;
            let next = cursor + 1;
            if self.bench_hits & (1 << i) == 0
                && !self
                    .hit
                    .is_some_and(|(side, slot, _)| (side, slot) == (a, i))
            {
                continue;
            }
            let knocked = self.lethal_damage(a, i);
            let tool = self.active_tools(a, i).nth(cursor % 4);
            let event = match tool {
                Some(Tool::Duster) if knocked => {
                    let p = &mut self.seats[1 - a];
                    if !p.hand.is_empty() {
                        p.discard
                            .push(p.hand.remove(self.rng.gen_range(0..p.hand.len())))
                    }
                    continue;
                }
                Some(Tool::Punch) if knocked => {
                    let attacker = self.attacker_slot();
                    self.seats[1 - a].field[attacker].damage += 40;
                    continue;
                }
                Some(Tool::Baton) if knocked && i == 0 && self.retreat(a) == 4 => {
                    Event::Baton(next, 3)
                }
                Some(Tool::Fan) if i == 0 => Event::Fan(next),
                Some(Tool::Hope) if knocked && !self.seats[a].deck.is_empty() => {
                    Event::Hope(next, 3)
                }
                _ => continue,
            };
            self.actor = a;
            if self.gear_choices(event) != [Action::Skip] {
                return self.defer(Pending::Equipment(event));
            }
        }
        self.actor = self.current();
        self.after_reactions()
    }
    pub(super) fn use_machine(&mut self, tool: Tool) {
        let a = self.actor;
        match tool {
            Tool::Fluorite => {
                for i in (0..self.seats[a].field[0].energy.len()).rev() {
                    self.discard_for_attack(0, i)
                }
                for i in 0..self.seats[a].field.len() {
                    if self.catalog.cards[self.seats[a].field[i].top()]
                        .stats()
                        .tera
                        && self.can_heal(a, i)
                    {
                        self.seats[a].field[i].heal(u16::MAX, self.turn)
                    }
                }
            }
            Tool::Crisis => self.strike_damage(0, 280, false),
            Tool::Ambush => return self.defer(Pending::Equipment(Event::Ambush)),
            _ => unreachable!(),
        }
        self.finish_turn()
    }
}
