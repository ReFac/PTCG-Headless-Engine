//! A one-decision greedy policy. Only the actor's redacted observation and
//! legal actions enter the scorer. There is no rollout or hidden deck access.
mod combat;
mod resources;
use crate::{
    cards::{Card, Effect, Kind},
    game::{
        borrow,
        extra::Follow,
        items::{program::Stage, Selection},
        Action, Board, Observation, Pending,
    },
    links::Link,
    mechanics::{Power, Tool},
    special::{self, Special},
};
use combat::KO;
use rand::Rng;

pub(super) fn choose(cards: &[Card], obs: &Observation<'_>, rng: &mut impl Rng) -> usize {
    let scorer = Scorer {
        cards,
        obs,
        us: &obs.boards[obs.actor],
        foe: &obs.boards[1 - obs.actor],
        current: std::cell::OnceCell::new(),
    };
    obs.actions
        .iter()
        .enumerate()
        .max_by_key(|(_, a)| (scorer.score(a), rng.gen::<u32>()))
        .expect("policy requires a legal action")
        .0
}

struct Scorer<'a> {
    cards: &'a [Card],
    obs: &'a Observation<'a>,
    us: &'a Board<'a>,
    foe: &'a Board<'a>,
    current: std::cell::OnceCell<i32>,
}

impl Scorer<'_> {
    fn promotion(&self, slot: usize) -> i32 {
        let u = &self.us.field[slot];
        let hp = self.obs.max_hp[self.obs.actor][slot].saturating_sub(u.damage);
        let ready = if self.foe.field.is_empty() || self.foe.needs_promotion {
            0
        } else {
            self.ready(slot, 0)
        };
        if ready >= combat::WIN {
            return 5000 + ready;
        }
        ready * 4 + i32::from(hp) / 2 + 35 * self.units(self.obs.actor, slot)
            - 15 * self.cards[u.top()].stats().retreat as i32
    }

    // Many discard combinations can be legal in the same position.
    // Compare against the best current attack only once per observation.
    fn current(&self) -> i32 {
        *self.current.get_or_init(|| self.ready(0, 0))
    }

    fn switch(&self, slot: usize, cost: usize) -> i32 {
        if self.obs.turn == 1 {
            return -1;
        }
        let current = self.current();
        let next = self.ready(slot, 0);
        let price = 20 * cost as i32;
        if next > current + price + 10 || (current <= 0 && next > 0) {
            650 + next.min(850) - price
        } else if self.active_threatened()
            && self.cards[self.us.field[0].top()].stats().prizes > 1
            && self.cards[self.us.field[slot].top()].stats().prizes == 1
            && cost <= 1
            && next >= current
        {
            // Pivot out of a threatened multi-prize Active into a cheaper 1-prize body.
            720 - price
        } else {
            -1
        }
    }

    fn gust(&self, source: usize, target: usize) -> i32 {
        let next = self.ready(source, target);
        if next >= KO && self.current() < combat::WIN && next > self.current() {
            1100 + next
        } else if self.current() < KO && target > 0 && self.foe.field.len() > target {
            // Deny a charged bench threat only when we have no KO on the Active.
            let v = &self.foe.field[target];
            let s = self.cards[v.top()].stats();
            if self.obs.turn >= 3 && self.active_threatened() && s.retreat >= 2 && v.energy.is_empty() {
                1090 + 30 * s.retreat.min(4) as i32
            } else {
                -1
            }
        } else {
            -1
        }
    }

    fn power(&self, slot: usize, source: usize, target: usize, index: usize, count: usize) -> i32 {
        let deck = self.us.deck_count;
        match self.us.active_powers[slot].expect("legal power") {
            Power::MoveDamage => 1500 + self.hit(target, 10 * count as i32) + count as i32,
            Power::Embrace => {
                let gain = self.gain(target, self.us.discard[index]);
                if gain > 0 {
                    1100 + gain
                } else {
                    -1
                }
            }
            // Reusable transfers must be monotone. Move Energy to the Active
            // only, and damage away from it without knocking out a teammate.
            Power::Transfer | Power::Link(Link::SolarTransfer) => {
                self.transfer(source, target, index)
            }
            Power::Link(Link::BubbleGathering) => self.transfer(target, slot, index),
            Power::Link(Link::WashOut | Link::FireOff) => self.transfer(target, 0, index),
            Power::Link(Link::StrangeBehavior | Link::RocketBrain) => {
                if index == 0
                    && self.us.field[target].damage + 10 < self.obs.max_hp[self.obs.actor][target]
                {
                    1100
                } else {
                    -1
                }
            }
            Power::Link(Link::Chains | Link::Freedom | Link::NightGate) => self.switch(target, 0),
            Power::Link(Link::Trade | Link::Materials) if deck > 4 => {
                1100 - self.discard_cost(self.obs.hand[index])
            }
            Power::Poison
                if self.cards[self.us.field[0].top()]
                    .stats()
                    .attacks
                    .iter()
                    .any(|m| m.effect == Effect::StatusDiscount) =>
            {
                1540
            }
            Power::Poison | Power::Magnet | Power::Blower => -1,
            Power::Bomb => {
                let damage = if self.cards[self.us.field[slot].top()].stats().stage2 {
                    130
                } else {
                    50
                };
                let hit = self.hit(target, damage);
                if self.foe.prize_count > 1
                    && self.us.field.len() > 1
                    && hit >= KO
                    && (self.cards[self.foe.field[target].top()].stats().prizes > 1
                        || hit >= combat::WIN
                        || slot != 0 && self.us.field[slot].damage > 0)
                {
                    if hit >= combat::WIN {
                        4800 + hit
                    } else {
                        900 + hit
                    }
                } else {
                    -1
                }
            }
            Power::Recycle if self.us.field.len() == 1 || deck <= 4 => -1,
            Power::Squawk if self.obs.hand.len() >= 4 || deck <= 7 => -1,
            Power::DrawKo
            | Power::Restart
            | Power::Coin
            | Power::Recon
            | Power::Motor
            | Power::Link(Link::RunErrand | Link::Trade | Link::Materials)
                if deck <= 4 =>
            {
                -1
            }
            Power::Motor if self.hand_attack(0) && self.obs.hand.len() > 3 => -1,
            Power::Teal if deck > 2 => 1570,
            Power::Teal => -1,
            Power::FirstAid(n) => 1200 + i32::from(n.min(self.us.field[target].damage)),
            _ => 1080 + count as i32,
        }
    }

    fn resolve(&self, slot: usize, index: usize) -> i32 {
        use Selection::*;
        match self.obs.pending {
            Some(Pending::Borrow(borrow::Selection::Source(k))) => {
                let m = &self.cards[slot].stats().attacks[index];
                if k == borrow::Invocation::TheirChoice {
                    500 - i32::from(m.damage)
                } else {
                    self.value(0, 0, m, None)
                }
            }
            Some(Pending::Item(CrispinAttach(_))) => 10 + self.gain(slot, index),
            Some(
                Pending::PsychicEnergy(_)
                | Pending::Item(
                    CrispinHand
                    | Orb
                    | Trolley(_)
                    | ColressEnergy
                    | Pro(_)
                    | Codebreaking { .. }
                    | Program(Stage::Find(..)),
                ),
            ) => self.pick(index),
            Some(Pending::Item(Pokegear)) => self.pick(self.obs.visible_top[index]),
            Some(Pending::Snipe(n) | Pending::Arc(n)) => self.ranged(0, slot, n),
            Some(Pending::Shadow) => self.ranged(0, slot, 30),
            Some(Pending::Spread(n)) => self.hit(slot, 10 * n as i32),
            Some(Pending::Pump(..) | Pending::FirePump(..) | Pending::Turbo(_)) => {
                10 + self.gain(slot, index)
            }
            Some(Pending::Generator(_)) => 10 + self.gain(slot, self.obs.visible_top[index]),
            Some(Pending::Charge(..) | Pending::Magnet(_)) => {
                10 + self.gain(slot, self.us.discard[index])
            }
            Some(Pending::Recon | Pending::Attract) => self.pick(self.obs.visible_top[index]),
            Some(Pending::Blower) => self.promotion(slot),
            Some(Pending::Follow(f @ (Follow::HandFuel(n, d) | Follow::BoardFuel(n, d)))) => {
                let now = self.best_ranged(0, 0, d);
                let fuel = self.fuel(matches!(f, Follow::HandFuel(..)));
                let full = d.saturating_add(n.saturating_mul(fuel));
                if now >= combat::WIN || (now >= KO && now >= self.best_ranged(0, 0, full)) {
                    -1
                } else {
                    100 - slot as i32
                }
            }
            Some(Pending::Claim { .. }) => self
                .us
                .face_up_prizes
                .iter()
                .find(|&&(i, _)| i == index)
                .map_or(100, |&(_, id)| self.pick(id)),
            _ => 100 - slot as i32,
        }
    }

    // A win scores above 4000. Most setup scores 1000–1800, draws and
    // ordinary knockouts 600–1000, and chip damage below that. A negative
    // utility favors passing when End or Skip is available.
    fn score(&self, a: &Action) -> i32 {
        use Action::*;
        match *a {
            // Get the first attachment and the first normal evolution turn.
            First { go_first } => i32::from(go_first),
            Place { hand } => {
                let id = self.obs.hand[hand];
                let s = self.cards[id].stats();
                if self.us.field.is_empty() {
                    let speed = s.attacks.iter().map(|m| m.cost.len()).min().unwrap_or(4);
                    return i32::from(s.hp) - 35 * speed as i32 - 15 * s.retreat as i32
                        + 100 * i32::from(speed == 0);
                }
                1500 + i32::from(s.hp) / 3
            }
            Ready | End | StopSearch | Skip => 0,
            Bonus { draw } => draw as i32,
            Promote { slot } => self.promotion(slot),
            Pick { card } => {
                if self.us.deck_count <= 2 {
                    -1
                } else {
                    self.pick(card)
                }
            }
            Ultra { discard, .. } => {
                let cost = discard
                    .iter()
                    .map(|&i| self.discard_cost(self.obs.hand[i]))
                    .sum::<i32>();
                if self.us.deck_count <= 3
                    || (self.hand_attack(0) && self.current() > 0)
                    || cost > 180
                    || (self.us.field.len() >= 4 && self.obs.hand.len() < 5)
                {
                    -1
                } else {
                    1000 - cost
                }
            }
            Evolve { slot, .. } => {
                1700 + 40 * i32::from(slot == 0) + 20 * self.us.field[slot].energy.len() as i32
            }
            Play {
                hand,
                target,
                source,
                energy,
            } => self.play(hand, target, source, energy),
            Retreat { slot, ref pay } => self.switch(slot, pay.len()),
            Attach { hand, slot } => {
                let id = self.obs.hand[hand];
                let gain = self.gain(slot, id);
                if gain < 0 {
                    return -1;
                }
                if matches!(self.cards[id].kind, Kind::Special(Special::Jet))
                    && slot != 0
                    && self.current() >= KO
                {
                    return -1;
                }
                if self.hand_attack(0) && self.current() > 0 && (slot != 0 || gain == 0) {
                    return -1;
                }
                let doomed = slot == 0
                    && self.active_threatened()
                    && self.current() < KO
                    && gain < KO;
                if gain > 0 {
                    if doomed && self.us.field.len() > 1 {
                        // Do not sink a turn's energy into an Active that gets KO'd before attacking again.
                        1100 + gain - 220
                    } else {
                        1100 + gain
                    }
                } else {
                    // Attach spare energy BEFORE playing Research/Iono/Lillie, favoring surviving attackers.
                    let slot_bias = if doomed {
                        -80
                    } else {
                        25 * i32::from(slot == 0)
                    };
                    1030 + slot_bias - 15 * self.us.field[slot].energy.len() as i32
                }
            }
            Attack { .. } | Borrow { .. } | Copy { .. } => {
                let v = self.attack(a, 0).unwrap();
                // A discard or hand reset could take away this knockout.
                if v >= KO && self.hand_attack(0) {
                    v + 1100
                } else {
                    v
                }
            }
            Machine => 80,
            Dismiss { slot } => {
                if slot == 0 && self.us.field.len() > 1 {
                    1
                } else {
                    -1
                }
            }
            UseStadium
                if self.obs.stadium.is_some_and(|(_, id)| {
                    matches!(
                        self.cards[id].kind,
                        Kind::Stadium(crate::mechanics::Stadium::Academy)
                    )
                }) && !self
                    .us
                    .active_powers
                    .contains(&Some(crate::mechanics::Power::Restart)) =>
            {
                -1
            }
            Stadium { .. } | PairStadium { .. } | UseStadium => 1230,
            Equip { hand, slot } => {
                let s = self.cards[self.us.field[slot].top()].stats();
                let (useful, bonus) = match self.cards[self.obs.hand[hand]].kind {
                    Kind::Tool(Tool::Ancient) => (s.ancient, 0),
                    Kind::Tool(Tool::Crystal) => (s.tera, 100),
                    Kind::Tool(Tool::Charm) => (s.printed_basic, 40 * i32::from(s.prizes > 1)),
                    Kind::Tool(Tool::Balloon) => (s.retreat > 0, 50 * s.retreat.min(3) as i32),
                    _ => (true, 0),
                };
                1060 + 200 * i32::from(useful) + bonus + 60 * i32::from(slot == 0)
            }
            Resolve { slot, index } => self.resolve(slot, index),
            Power {
                slot,
                source,
                target,
                index,
                count,
            } => self.power(slot, source, target, index, count),
        }
    }
}
