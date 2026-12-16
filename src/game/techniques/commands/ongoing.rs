//! Conditions checked when announcing an attack, and modifiers that must
//! survive until a specific future turn. Player effects live on the seat,
//! effects on a Pokémon live in Status and expire on switching or evolution.
use super::*;

#[derive(Default, Clone, Copy, Serialize, Debug, PartialEq, Eq)]
pub struct Restrictions {
    pub tails: u32,
    pub trainer_toss: u32,
    pub attacks: u32,
    pub small_attacks: u32,
    pub evolve: u32,
    pub venue_special: u32,
    pub venue: u32,
    pub chaos: u32,
    pub supporter: u32,
    pub angelite: u32,
    pub promote_first: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ongoing {
    TeamFreeze,
    SmallFreeze,
    NoEvolution,
    NoEvolutionActive,
    NoSpecial,
    NoAttachment,
    SecondSupporter,
    SecondShuffle,
    Combo,
    Angelite,
    Prizes,
    ChargeSame(u16),
    ChargeNext(u16),
    OverwriteNext(u16),
    ChargeAll(u16),
    Lullaby,
    DamageCost,
    EmptyCost,
    FutureCost,
    ExBarrier,
    AbilityWall,
    PsyProtection,
    TrainerBlock,
    Swift,
    IgnoreBoth,
    Strip(bool),
    ScrapeOff,
    DarkDamageCost,
    ScorchingEarth,
    ChaosCrawler,
}
use Ongoing::*;

impl Status {
    pub(in crate::game) fn boosted(self, index: usize, turn: u32, base: u16) -> u16 {
        match self.next_power {
            Some((end, slot, n, replace))
                if end == turn && (base > 0 || replace) && slot.is_none_or(|s| s == index) =>
            {
                if replace {
                    n
                } else {
                    base.saturating_add(n)
                }
            }
            _ => base,
        }
    }
}
impl Game<'_> {
    pub(in crate::game) fn announced(&self, a: usize, effect: Effect) -> bool {
        let p = &self.seats[a];
        match effect {
            Effect::Process(Execute(OngoingRule(SecondSupporter | SecondShuffle))) => {
                self.turn == 2
            }
            Effect::Process(Execute(OngoingRule(Combo))) => {
                p.field[0].previous_move == Some((self.turn.saturating_sub(2), 0, p.field[0].top()))
            }
            Effect::Process(Execute(OngoingRule(ChaosCrawler))) => p.locks.chaos != self.turn,
            Effect::Process(Execute(OngoingRule(Angelite))) => p.locks.angelite != self.turn,
            _ => true,
        }
    }
    pub(in crate::game) fn attack_frozen(&self, a: usize, slot: usize) -> bool {
        let p = &self.seats[a];
        p.locks.attacks == self.turn
            || (p.locks.small_attacks == self.turn
                && special::total_units(
                    &self.catalog.cards,
                    &p.field[slot].energy,
                    self.holder(a, &p.field[slot]),
                ) <= 2)
    }
    pub(in crate::game) fn override_cost(&self, a: usize, effect: Effect, cost: &mut Vec<Element>) {
        match effect {
            Effect::Process(Execute(OngoingRule(DarkDamageCost)))
                if self.seats[a].field[0].damage > 0 =>
            {
                *cost = vec![Element::Darkness]
            }
            Effect::Process(Execute(OngoingRule(DamageCost)))
                if self.seats[a].field[0].damage > 0 =>
            {
                *cost = vec![Element::Fighting]
            }
            Effect::Process(Execute(OngoingRule(EmptyCost))) if self.seats[a].hand.is_empty() => {
                *cost = vec![Element::Water]
            }
            Effect::Process(Execute(OngoingRule(FutureCost)))
                if self.seats[a].field[0]
                    .tools()
                    .any(|id| matches!(self.catalog.cards[id].kind, Kind::Tool(Tool::Future))) =>
            {
                *cost = vec![Element::Colorless; 3]
            }
            _ => {}
        }
    }
    pub(in crate::game) fn future_barrier(&self, owner: usize, i: usize) -> bool {
        let p = &self.seats[owner];
        let q = &self.seats[1 - owner];
        !p.promote
            && p.field[0].status.future_wall_until == self.turn
            && self.catalog.cards[p.field[i].top()].stats().future
            && self.catalog.cards[q.field[self.attacker_slot()].top()]
                .name
                .ends_with("ex")
    }
    pub(in crate::game) fn before_attack_damage(&mut self, effect: Effect) {
        let b = 1 - self.current();
        if let Effect::Process(Execute(OngoingRule(rule @ (Strip(_) | ScrapeOff)))) = effect {
            if self.stopped(b, 0) {
                return;
            }
            let q = &mut self.seats[b];
            let v = &mut q.field[0];
            if v.tool.is_some() {
                q.discard.extend(v.take_tools());
                if rule == Strip(false) {
                    v.status.apply(Condition::Paralyzed)
                }
            }
            if rule == Strip(true) {
                v.energy.retain(|&id| {
                    if matches!(self.catalog.cards[id].kind, Kind::Special(_)) {
                        q.discard.push(id);
                        false
                    } else {
                        true
                    }
                })
            }
            self.cleanse();
        }
    }
    pub(super) fn ongoing_effect(&mut self, e: Ongoing, index: usize, copy: bool) {
        let a = self.current();
        let b = 1 - a;
        let turn = self.turn;
        let blocked = self.stopped(b, 0);
        match e {
            ScorchingEarth => {
                if self.stadium.is_some_and(|(owner, _)| owner == b) {
                    self.remove_stadium();
                    self.seats[b].locks.venue = turn + 1;
                }
            }
            ChaosCrawler => {
                self.seats[a].locks.chaos = turn + 2;
                self.seats[a].field[0].status.damage_shield_until = turn + 1;
            }
            TeamFreeze => self.seats[a].locks.attacks = turn + 2,
            SmallFreeze => self.seats[b].locks.small_attacks = turn + 1,
            NoEvolution => self.seats[b].locks.evolve = turn + 1,
            NoEvolutionActive => {
                if !blocked {
                    self.seats[b].field[0].status.no_evolve_until = turn + 1
                }
            }
            NoSpecial => self.seats[b].locks.venue_special = turn + 1,
            NoAttachment => {
                if !blocked {
                    let s = &mut self.seats[b].field[0].status;
                    s.apply(Condition::Poisoned);
                    s.no_attach_until = turn + 1;
                }
            }
            SecondSupporter => self.seats[b].locks.supporter = turn + 1,
            SecondShuffle => self.choose_command(Exchange(Zone::RemoveBench(1, 0))),
            Angelite => {
                self.seats[a].locks.angelite = turn + 2;
                self.choose_command(Exchange(Zone::RemoveBench(2, 0)));
            }
            Prizes => {
                if !blocked {
                    self.seats[b].field[0].status.bonus_prize_turn = turn + 2
                }
            }
            ChargeSame(n) | ChargeNext(n) | OverwriteNext(n) => {
                let cards = &self.catalog.cards;
                let own = &cards[self.seats[a].field[0].top()].stats().attacks;
                let slot = if copy {
                    let source = &cards[self.source_for(true)].stats().attacks;
                    let name = source
                        .get(index + usize::from(!matches!(e, ChargeSame(_))))
                        .map(|m| &m.name);
                    own.iter().position(|m| Some(&m.name) == name)
                } else {
                    Some(index + usize::from(!matches!(e, ChargeSame(_))))
                };
                if let Some(i) = slot {
                    self.seats[a].field[0].status.next_power =
                        Some((turn + 2, Some(i), n, matches!(e, OverwriteNext(_))))
                }
            }
            ChargeAll(n) => {
                self.seats[a].field[0].status.next_power = Some((turn + 2, None, n, false))
            }
            Lullaby => {
                self.seats[a].field[0].status.next_power = Some((turn + 2, None, 100, false));
                self.seats[a].field[0].status.apply(Condition::Asleep);
                if !blocked {
                    self.seats[b].field[0].status.apply(Condition::Asleep)
                }
            }
            ExBarrier => self.seats[a].field[0].status.future_wall_until = turn + 1,
            AbilityWall => self.seats[a].field[0].status.ability_wall_until = turn + 1,
            PsyProtection => self.seats[a].field[0].status.psy_protection_until = turn + 1,
            TrainerBlock => self.choose_command(ChooseLock),
            // Already applied in the legal action, cost or damage pass.
            Combo | DamageCost | DarkDamageCost | EmptyCost | FutureCost | Swift | IgnoreBoth
            | Strip(_) | ScrapeOff => {}
        }
    }
}
pub(in crate::game) fn swift(effect: Effect) -> bool {
    matches!(effect, Effect::Process(Execute(OngoingRule(Swift))))
}
pub(in crate::game) fn no_type_modifier(effect: Effect) -> bool {
    matches!(effect, Effect::Process(Execute(OngoingRule(IgnoreBoth))))
}
