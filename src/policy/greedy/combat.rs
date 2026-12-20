//! Estimates from printed stats, current attack quotes and public modifiers.
//! Scores are utilities, not a second damage calculator for the rules engine.
use super::*;
use crate::{
    cards::{Attack, Element},
    game::{
        borrow::Invocation,
        calculation::{Resource, Rule},
        techniques::{
            commands::{Command, Intl},
            Technique,
        },
    },
};

pub(super) const KO: i32 = 600;
pub(super) const WIN: i32 = 4000;

const HAND_COUNTERS: Effect = Effect::Process(Technique::Execute(Command::International(
    Intl::PowerfulHand,
)));

impl Scorer<'_> {
    /// Estimate the opponent Active Pokémon's highest immediate attack damage
    /// into our Active using only public energy and printed stats.
    pub(super) fn foe_threat(&self) -> i32 {
        if self.foe.field.is_empty() || self.us.field.is_empty() {
            return 0;
        }
        let u = &self.foe.field[0];
        let holder = self.holder(1 - self.obs.actor, 0);
        let me = self.cards[self.us.field[0].top()].stats();
        let atk = self.cards[u.top()].stats();
        atk.attacks
            .iter()
            .filter(|m| special::missing_for(self.cards, &u.energy, &m.cost, holder) == 0)
            .map(|m| {
                let mut d = i32::from(m.damage);
                if me.weakness == Some(atk.element) {
                    d *= 2;
                }
                if me.resistance == Some(atk.element) {
                    d -= i32::from(me.resistance_amount);
                }
                d.max(0)
            })
            .max()
            .unwrap_or(0)
    }

    pub(super) fn active_threatened(&self) -> bool {
        if self.us.field.is_empty() || self.foe.field.is_empty() {
            return false;
        }
        let hp = i32::from(
            self.obs.max_hp[self.obs.actor][0].saturating_sub(self.us.field[0].damage),
        );
        self.foe_threat() >= hp
    }

    pub(super) fn remaining(&self, target: usize) -> i32 {
        let hp = self.obs.max_hp[1 - self.obs.actor][target];
        i32::from(hp.saturating_sub(self.foe.field[target].damage))
    }

    // Reward taking prizes and removing charged attackers. Excess damage
    // has no value, especially when placing individual damage counters.
    pub(super) fn hit(&self, target: usize, damage: i32) -> i32 {
        let hp = self.remaining(target);
        if hp == 0 || damage <= 0 {
            return 0;
        }
        if damage < hp {
            return damage + 30 * damage / hp;
        }
        let victim = &self.foe.field[target];
        let prizes = self.cards[victim.top()].stats().prizes;
        let wins = prizes >= self.us.prize_count || self.foe.field.len() == 1;
        KO + 130 * prizes as i32 + 15 * victim.energy.len() as i32 + WIN * i32::from(wins)
    }

    fn damage(&self, slot: usize, target: usize, mut d: i32, effect: Effect) -> i32 {
        if d <= 0 || effect == Effect::Pierce {
            return d.max(0);
        }
        let attacker = self.cards[self.us.field[slot].top()].stats();
        let v = &self.foe.field[target];
        let defender = self.cards[v.top()].stats();
        let status = v.status;
        if status.shield_until >= self.obs.turn
            || (status.basic_shield_until >= self.obs.turn && attacker.printed_basic)
        {
            return 0;
        }
        if effect != Effect::Lunar {
            let weakness = status
                .weakness_override
                .filter(|&(_, end)| end >= self.obs.turn)
                .map(|(e, _)| e)
                .or(defender.weakness);
            if weakness == Some(attacker.element) && status.no_weakness_until < self.obs.turn {
                d *= 2;
            }
            if defender.resistance == Some(attacker.element) && effect != Effect::IgnoreResistance {
                d -= i32::from(defender.resistance_amount);
            }
        }
        if status.reduce_until >= self.obs.turn {
            d -= i32::from(status.reduction);
        }
        d.max(0)
    }

    pub(super) fn ranged(&self, slot: usize, target: usize, amount: u16) -> i32 {
        let d = if target == 0 {
            self.damage(slot, 0, amount.into(), Effect::Plain)
        } else if self.cards[self.foe.field[target].top()].stats().tera {
            0
        } else {
            i32::from(amount)
        };
        self.hit(target, d)
    }

    pub(super) fn best_ranged(&self, slot: usize, start: usize, amount: u16) -> i32 {
        (start..self.foe.field.len())
            .map(|t| self.ranged(slot, t, amount))
            .max()
            .unwrap_or(0)
    }

    pub(super) fn value(&self, slot: usize, target: usize, m: &Attack, scaled: Option<u16>) -> i32 {
        use Effect::*;
        let u = &self.us.field[slot];
        let victim = &self.foe.field[target];
        let foe = self.cards[victim.top()].stats();
        let mut d = i32::from(scaled.unwrap_or(m.damage));
        let units = || self.units(self.obs.actor, slot);
        let their_units = || self.units(1 - self.obs.actor, target);
        let mut bonus = 0;
        match m.effect {
            HAND_COUNTERS => {
                let hit = self.hit(target, 20 * self.obs.hand.len() as i32);
                return 20 + hit;
            }
            Calculated(Rule::Invoke(Invocation::TeamN)) => {
                d = self
                    .us
                    .field
                    .iter()
                    .skip(1)
                    .map(|u| &self.cards[u.top()])
                    .filter(|c| c.affiliation("N的", "N"))
                    .flat_map(|c| &c.stats().attacks)
                    .map(|m| i32::from(m.damage))
                    .max()
                    .unwrap_or(0);
            }
            Calculated(Rule::Spend(Resource::RocketHand, limit, n)) => {
                let count = self
                    .obs
                    .hand
                    .iter()
                    .map(|&id| &self.cards[id])
                    .filter(|c| {
                        matches!(c.kind,Kind::Trainer(t) if t.supporter())
                            && c.name.contains("Team Rocket")
                    })
                    .count()
                    .min(limit);
                d += count as i32 * i32::from(n);
            }
            NeedsStadium if self.obs.stadium.is_none() => return -1,
            Lunar
                if !self
                    .us
                    .field
                    .iter()
                    .skip(1)
                    .any(|u| self.cards[u.top()].name == "Lunatone") =>
            {
                return -1
            }
            Chain(n) => d += i32::from(n),
            CoinBonus(n) => d += i32::from(n) / 2,
            FlipDamage(k, n) => d += i32::from(k) * i32::from(n) / 2,
            Volley(n) => d = n.into(),
            BenchScale(n) => d = i32::from(n) * (self.us.field.len() as i32 - 1),
            Moon => d += 20 * (self.us.field.len() + self.foe.field.len() - 2) as i32,
            Chill if foe.element == Element::Fighting => d += 30,
            ExWave if foe.prizes > 1 => d = 50,
            EnergyBoth => d += 30 * (units() + their_units()),
            EnergyFoe => d += 20 * their_units(),
            EnergyField => {
                d = 60
                    * (0..self.foe.field.len())
                        .map(|i| self.units(1 - self.obs.actor, i))
                        .sum::<i32>()
            }
            HandPower => d = 10 * self.obs.hand.len() as i32,
            Storm | Ember => {
                d += (if m.effect == Storm { 50 } else { 30 }) * (6 - self.foe.prize_count as i32)
            }
            Revenge | Avenge
                if self.us.last_damage_ko > 0 && self.us.last_damage_ko + 1 == self.obs.turn =>
            {
                d += 90
            }
            Overcharge if units() >= m.cost.len() as i32 + 2 => d += 80,
            _ => {}
        }
        let raw = self.damage(slot, target, d, m.effect);
        let mut score = self.hit(target, raw);
        match m.effect {
            CoinRequired => score = (score / 2).min(KO - 30),
            Arc(n) => bonus = self.best_ranged(slot, 1, n),
            Shadow => bonus = self.best_ranged(slot, 1, 30),
            Aim(n) => bonus = self.best_ranged(slot, 0, n),
            Snipe => bonus = self.best_ranged(slot, 0, 100),
            Tail => bonus = self.best_ranged(slot, 0, u.damage.saturating_mul(2)),
            EnergySnipe(n) => bonus = self.best_ranged(slot, 0, n.saturating_mul(units() as u16)),
            HandFuel(n) | BoardFuel(n) => {
                let fuel = self.fuel(matches!(m.effect, HandFuel(_)));
                bonus = self.best_ranged(slot, 0, n.saturating_mul(fuel));
            }
            Volley(n) | Splash(n) => {
                bonus = (1..self.foe.field.len())
                    .map(|t| self.ranged(slot, t, n))
                    .sum()
            }
            Spread | SpreadTwo => {
                let amount = if m.effect == Spread { 60 } else { 20 };
                bonus = (1..self.foe.field.len())
                    .map(|t| self.hit(t, amount))
                    .max()
                    .unwrap_or(0);
            }
            Inflict(..) | ItemLock | BreakEnergy => bonus = 28,
            FirstCall | BenchSearch(_) | Recruit if self.us.field.len() < self.us.field_limit => {
                bonus = 55
            }
            Draw(n) if self.us.deck_count > n as usize + 1 => bonus = 18 * i32::from(n),
            Heal(n) => bonus = i32::from(u.damage.min(n)) / 2,
            Reduce(n) => bonus = i32::from(n) / 2,
            Recoil(n) | RecoilBurn(n) => {
                let hp = self.obs.max_hp[self.obs.actor][slot].saturating_sub(u.damage);
                bonus = if n >= hp { -KO } else { -i32::from(n) / 2 };
            }
            SelfConfuse | NoAttack => bonus = -25,
            _ => {}
        }
        // A risky hit for expected lethal damage is worse than a sure KO.
        if matches!(m.effect, Chain(_) | CoinBonus(_) | FlipDamage(..))
            && self.damage(slot, target, m.damage.into(), m.effect) < self.remaining(target)
        {
            score = score.min(KO - 30);
        }
        (20 + score + bonus).max(1)
    }

    pub(super) fn fuel(&self, hand: bool) -> u16 {
        let count = |ids: &[usize]| {
            ids.iter()
                .filter(|&&id| matches!(self.cards[id].kind, Kind::Energy(_)))
                .count()
        };
        if hand {
            count(self.obs.hand) as u16
        } else {
            self.us
                .field
                .iter()
                .map(|u| count(&u.energy))
                .sum::<usize>() as u16
        }
    }

    pub(super) fn hand_attack(&self, slot: usize) -> bool {
        self.cards[self.us.field[slot].top()]
            .stats()
            .attacks
            .iter()
            .any(|m| {
                matches!(
                    m.effect,
                    Effect::HandPower
                        | Effect::HandFuel(_)
                        | HAND_COUNTERS
                        | Effect::Calculated(Rule::Spend(Resource::RocketHand, ..))
                )
            })
    }

    // Only quote legal moves for our Active. A benched Pokémon has no
    // engine quote, so use its printed cost and current attached Energy.
    pub(super) fn attack(&self, a: &Action, target: usize) -> Option<i32> {
        let (id, index, scaled, cost) = match *a {
            Action::Attack {
                attack,
                ref discard,
            } => (
                self.us.field[0].top(),
                attack,
                self.obs.attack_info[attack].scaled_damage,
                discard.len(),
            ),
            Action::Copy {
                attack,
                ref discard,
            } => (self.foe.field[0].top(), attack, None, discard.len()),
            Action::Borrow {
                source,
                attack,
                ref discard,
                ..
            } => (source, attack, None, discard.len()),
            _ => return None,
        };
        let m = &self.cards[id].stats().attacks[index];
        let v = self.value(0, target, m, scaled);
        Some(if v < 0 {
            v
        } else {
            (v - cost as i32 * 16).max(1)
        })
    }

    pub(super) fn ready(&self, slot: usize, target: usize) -> i32 {
        if slot == 0 && !self.us.needs_promotion {
            return self
                .obs
                .actions
                .iter()
                .filter_map(|a| self.attack(a, target))
                .max()
                .unwrap_or(0);
        }
        let u = &self.us.field[slot];
        self.cards[u.top()]
            .stats()
            .attacks
            .iter()
            .filter(|m| {
                special::missing_for(
                    self.cards,
                    &u.energy,
                    &m.cost,
                    self.holder(self.obs.actor, slot),
                ) == 0
            })
            .map(|m| self.value(slot, target, m, None))
            .max()
            .unwrap_or(0)
    }
}
