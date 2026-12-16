//! Optional triggers must be accepted before inspecting any part of a deck.
//! A deck search uses sorted catalog IDs. A top window uses offsets from the top.
use super::*;
use Link::*;

impl Game<'_> {
    pub(super) fn trigger_link(&mut self, a: usize, slot: usize, evolved: bool) -> bool {
        let Some(l) = self.link(a, slot) else {
            return false;
        };
        if evolved && l == RescueBoat {
            return self.offer_lifeboat();
        }
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let ok = match (evolved, l) {
            (true, SandyFlapping) => return self.offer_flapping(a),
            (true, CastOffShell | MultiplyingCocoon) => {
                p.field.len() < self.capacity(a) && !p.deck.is_empty()
            }
            (true, PsychicDrawTwo | PsychicDrawThree) => !p.deck.is_empty(),
            (true, HaphazardHammer) => {
                self.ability_target(1 - a, 0) && !q.field[0].energy.is_empty()
            }
            (false, LastDitchCatch) => {
                !p.deck.is_empty() && !self.used_powers.contains(&Power::Link(l))
            }
            (false, RulersRoar) if !p.deck.is_empty() => {
                self.defer(Pending::Ability(l, slot));
                return true;
            }
            (false, Dig) | (true, EvolveAttach | FullBloom | EnergizedSteps) => !p.deck.is_empty(),
            (false, DiscardSpecial) => {
                self.ability_target(1 - a, 0)
                    && q.field[0]
                        .energy
                        .iter()
                        .any(|&id| matches!(self.catalog.cards[id].kind, Kind::Special(_)))
            }
            (true, EvolveSwitch) => self.can_force_switch(1 - a),
            (true, EvolveMove) => self.can_force_switch(1 - a) && !q.field[0].energy.is_empty(),
            (true, EvolveHeal) => self.healable(a),
            (true, EvolveSleep) => {
                self.ability_target(1 - a, 0)
                    && q.field[0].status.special != Some(Condition::Asleep)
            }
            (true, EvolveConfuse) => {
                self.ability_target(1 - a, 0)
                    && q.field[0].status.special != Some(Condition::Confused)
            }
            (true, EvolveScatter) => !q.hand.is_empty(),
            _ => return self.extra_trigger(l, slot, evolved),
        };
        if ok {
            self.defer(Pending::Ability(l, 0))
        }
        ok
    }
    pub(super) fn link_choices(&self, link: Link, n: usize) -> Vec<Action> {
        if link == ToolRack {
            return self.rack_choices(n);
        }
        if link.reaction() {
            return self.reaction_choices(link, n);
        }
        let a = self.actor;
        let p = &self.seats[a];
        let q = &self.seats[1 - a];
        let cards = &self.catalog.cards;
        let mut out = vec![];
        let mut add = |slot, index| out.push(Action::Resolve { slot, index });
        match link {
            Dig | EvolveAttach | FullBloom | EnergizedSteps if n == 0 => add(0, 0),
            EvolveSleep | EvolveScatter | EvolveConfuse => add(0, 0),
            EvolveSwitch => {
                for j in 1..q.field.len() {
                    if self.ability_switch(1 - a, j) {
                        add(j, 0)
                    }
                }
            }
            EvolveMove | DiscardSpecial => {
                for (i, &id) in q.field[0].energy.iter().enumerate() {
                    if q.field[0].energy[..i].contains(&id) {
                        continue;
                    }
                    if link == EvolveMove {
                        for j in 1..q.field.len() {
                            if self.ability_switch(1 - a, j) {
                                add(j, i)
                            }
                        }
                    } else if matches!(cards[id].kind, Kind::Special(_)) {
                        add(0, i)
                    }
                }
            }
            EvolveHeal => {
                for (j, u) in p.field.iter().enumerate() {
                    if u.damage > 0 && self.can_heal(a, j) {
                        add(j, 0)
                    }
                }
            }
            Dig | DualEngine => {
                let mut ids = p.deck.clone();
                ids.sort_unstable();
                ids.dedup();
                for id in ids {
                    let Kind::Energy(e) = cards[id].kind else {
                        continue;
                    };
                    if link == Dig {
                        if e == Element::Fighting {
                            add(0, id)
                        }
                        continue;
                    }
                    if !matches!(e, Element::Metal | Element::Psychic) || n & (1 << e as usize) != 0
                    {
                        continue;
                    }
                    for j in 0..p.field.len() {
                        if self.of_type(a, j, Element::Metal)
                            || self.of_type(a, j, Element::Psychic)
                        {
                            add(j, id)
                        }
                    }
                }
            }
            MetalMaker | TopThree | TopDragon | EvolveAttach | FullBloom | EnergizedSteps => {
                for (i, &id) in p.deck.iter().rev().take(n).enumerate() {
                    let ok = match link {
                        MetalMaker => matches!(cards[id].kind, Kind::Energy(Element::Metal)),
                        TopThree => matches!(cards[id].kind, Kind::Energy(_) | Kind::Special(_)),
                        _ => matches!(cards[id].kind, Kind::Energy(_)),
                    };
                    if ok {
                        for (j, u) in p.field.iter().enumerate() {
                            if link != TopDragon
                                || cards[u.top()].stats().element == Element::Dragon
                            {
                                add(j, i)
                            }
                        }
                    }
                }
            }
            _ if link.has_english_choice() => return self.english_choices(link, n),
            _ => return self.extra_link_choices(link, n),
        }
        out.push(Action::Skip);
        out
    }
    pub(super) fn resolve_link(&mut self, link: Link, n: usize, choice: Option<(usize, usize)>) {
        if link == ToolRack {
            let (s, i) = choice.unwrap();
            return self.resolve_rack(n, s, i);
        }
        if link.has_english_choice() {
            return self.resolve_english_power(link, n, choice);
        }
        if link.reaction() {
            return self.resolve_reaction(link, n, choice);
        }
        let a = self.actor;
        if !matches!(
            link,
            Dig | DualEngine
                | EvolveAttach
                | FullBloom
                | EnergizedSteps
                | EvolveSleep
                | EvolveConfuse
                | EvolveSwitch
                | EvolveHeal
                | EvolveMove
                | DiscardSpecial
                | EvolveScatter
                | MetalMaker
                | TopDragon
                | TopThree
        ) {
            return self.resolve_extra_link(link, n, choice);
        }
        if n == 0 && matches!(link, Dig | EvolveAttach | FullBloom | EnergizedSteps) {
            if choice.is_some() {
                self.defer(Pending::Ability(
                    link,
                    match link {
                        FullBloom => 8,
                        EnergizedSteps => 4,
                        _ => 3,
                    },
                ))
            } else {
                self.settle_main()
            }
            return;
        }
        let cards = &self.catalog.cards;
        if let Some((slot, index)) = choice {
            let p = &mut self.seats[a];
            let next = match link {
                EvolveSleep | EvolveConfuse => {
                    self.seats[1 - a].field[0]
                        .status
                        .apply(if link == EvolveSleep {
                            Condition::Asleep
                        } else {
                            Condition::Confused
                        });
                    None
                }
                EvolveSwitch => {
                    self.seats[1 - a].switch(slot);
                    None
                }
                EvolveHeal => {
                    p.field[slot].heal(u16::MAX, self.turn);
                    None
                }
                EvolveMove => {
                    let q = &mut self.seats[1 - a];
                    let energy = q.field[0].energy.remove(index);
                    q.field[slot].energy.push(energy);
                    None
                }
                DiscardSpecial => {
                    self.seats[1 - a].discard_energy(0, &[index]);
                    None
                }
                EvolveScatter => {
                    let q = &mut self.seats[1 - a];
                    let heads = (0..2)
                        .filter(|_| flip_coin(&mut self.rng, &mut self.coins, false))
                        .count();
                    if heads > 0 {
                        for _ in 0..heads.min(q.hand.len()) {
                            let id = q.hand.remove(self.rng.gen_range(0..q.hand.len()));
                            q.revealed_returns.push(id);
                            q.deck.push(id)
                        }
                        q.deck.shuffle(&mut self.rng)
                    }
                    None
                }
                DualEngine | Dig => {
                    let pos = p.deck.iter().position(|&id| id == index).unwrap();
                    let id = p.deck.remove(pos);
                    if link == Dig {
                        p.discard.push(id);
                        (n > 1 && !p.deck.is_empty()).then_some(n - 1)
                    } else {
                        p.field[slot].energy.push(id);
                        (n == 0 && !p.deck.is_empty()).then_some(1 << cards[id].energy() as usize)
                    }
                }
                MetalMaker | TopDragon | TopThree | EvolveAttach | FullBloom | EnergizedSteps => {
                    let id = p.deck.remove(p.deck.len() - 1 - index);
                    p.field[slot].energy.push(id);
                    // Only the unchosen part of the original window stays visible.
                    if n > 1 && !p.deck.is_empty() {
                        self.defer(Pending::Ability(link, n - 1));
                        return;
                    }
                    self.finish_window(link, 0);
                    return;
                }
                _ => unreachable!(),
            };
            if let Some(v) = next {
                self.defer(Pending::Ability(link, v));
                return;
            }
        }
        self.finish_window(link, n)
    }

    fn finish_window(&mut self, l: Link, n: usize) {
        let p = &mut self.seats[self.actor];
        match l {
            MetalMaker | TopThree => {
                let mut remaining = p.deck.split_off(p.deck.len().saturating_sub(n));
                if l == MetalMaker {
                    remaining.shuffle(&mut self.rng);
                    p.deck.splice(..0, remaining);
                } else {
                    p.discard.extend(remaining.into_iter().rev())
                }
            }
            TopDragon | EvolveAttach | FullBloom | EnergizedSteps | Dig | DualEngine => {
                p.deck.shuffle(&mut self.rng)
            }
            _ => {}
        }
        self.settle_main()
    }
}
