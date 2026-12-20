//! Energy, search, discard and trainer priorities for a single decision.
use super::*;
use crate::{cards::Trainer, game::items::Item, special::Holder};

impl Scorer<'_> {
    pub(super) fn holder(&self, side: usize, slot: usize) -> Holder {
        let board = &self.obs.boards[side];
        Holder::new(
            &self.cards[board.field[slot].top()],
            board.prize_count > self.obs.boards[1 - side].prize_count,
        )
        .with_growth(
            board
                .active_powers
                .contains(&Some(Power::Link(Link::WildGrowth))),
        )
    }

    pub(super) fn units(&self, side: usize, slot: usize) -> i32 {
        special::total_units(
            self.cards,
            &self.obs.boards[side].field[slot].energy,
            self.holder(side, slot),
        ) as i32
    }

    // Prefer a newly payable attack, then progress toward a useful move.
    // The active quote includes cost changes, including any-type discounts.
    pub(super) fn gain(&self, slot: usize, energy: usize) -> i32 {
        let u = &self.us.field[slot];
        let holder = self.holder(self.obs.actor, slot);
        let mut after = Vec::with_capacity(u.energy.len() + 1);
        after.extend_from_slice(&u.energy);
        after.push(energy);
        let mut best = 0;
        for (i, m) in self.cards[u.top()].stats().attacks.iter().enumerate() {
            let quote = self.obs.attack_info.get(i).filter(|_| slot == 0);
            let (cost, discount) = quote.map_or((&m.cost, 0), |q| (&q.cost, q.any_discount));
            let missing = |ids: &[usize]| {
                special::missing_for(self.cards, ids, cost, holder).saturating_sub(discount)
            };
            let before = quote.map_or_else(|| missing(&u.energy), |q| q.missing);
            let left = missing(&after);
            if left > before {
                // A second Special Energy can turn off Luminous Energy.
                return -1;
            }
            if left < before {
                let scaled = quote.and_then(|q| q.scaled_damage);
                let impact = if left == 0 && !self.foe.field.is_empty() && !self.foe.needs_promotion
                {
                    self.value(slot, 0, m, scaled)
                } else {
                    i32::from(scaled.unwrap_or(m.damage))
                };
                let value = 100
                    + impact.clamp(0, 480) / 2
                    + 130 * i32::from(left == 0)
                    + 100 * i32::from(slot == 0)
                    - 20 * left as i32;
                best = best.max(value);
            }
        }
        best
    }

    fn evolves(&self, id: usize) -> bool {
        matches!(&self.cards[id].kind, Kind::Pokemon(s) if s.evolves_from.as_ref()
            .is_some_and(|base|self.us.field.iter().any(|u| &self.cards[u.top()].name == base)))
    }

    pub(super) fn pick(&self, id: usize) -> i32 {
        let c = &self.cards[id];
        let has_energy = self
            .obs
            .hand
            .iter()
            .any(|&i| matches!(self.cards[i].kind, Kind::Energy(_) | Kind::Special(_)));
        let duplicate = self.obs.hand.contains(&id);
        let score = match &c.kind {
            Kind::Pokemon(s) => {
                let follows = self.obs.hand.iter().any(|&i| {
                    matches!(&self.cards[i].kind,Kind::Pokemon(next)
                    if next.evolves_from.as_ref() == Some(&c.name))
                });
                let matches = if self.evolves(id) {
                    500
                } else if follows {
                    350
                } else if c.basic() {
                    140
                } else {
                    0
                };
                matches + i32::from(s.hp) / 2 + 40 * i32::from(s.power.is_some())
            }
            Kind::Energy(_) | Kind::Special(_) => {
                let gain = (0..self.us.field.len())
                    .map(|slot| self.gain(slot, id))
                    .max()
                    .unwrap_or(0);
                90 + gain + 150 * i32::from(!has_energy && !self.obs.attached)
            }
            Kind::Trainer(Trainer::Lillie | Trainer::Research | Trainer::Iono)
                if !self.obs.supported =>
            {
                520
            }
            Kind::Trainer(Trainer::Vessel | Trainer::EnergySearch)
                if !has_energy && !self.obs.attached =>
            {
                470
            }
            Kind::Trainer(Trainer::NestBall | Trainer::Poffin) if self.us.field.len() <= 2 => 440,
            Kind::Trainer(Trainer::PokePad | Trainer::UltraBall | Trainer::Hilda) => 320,
            Kind::Trainer(Trainer::Boss | Trainer::CounterCatcher) => 250,
            Kind::Tool(Tool::Balloon) => 210,
            _ => 150,
        };
        (score - 110 * i32::from(duplicate)).max(1)
    }

    pub(super) fn discard_cost(&self, id: usize) -> i32 {
        if self.obs.hand.iter().filter(|&&x| x == id).count() > 1 {
            return 15;
        }
        match self.cards[id].kind {
            Kind::Energy(_) | Kind::Special(_) => {
                if self.obs.attached {
                    60
                } else {
                    160
                }
            }
            Kind::Pokemon(_) if self.evolves(id) => 180,
            Kind::Trainer(Trainer::Lillie | Trainer::Iono | Trainer::Research) => 135,
            Kind::Trainer(Trainer::Boss | Trainer::Candy | Trainer::Hilda) => 90,
            _ => 30,
        }
    }

    pub(super) fn play(&self, hand: usize, target: usize, source: usize, energy: usize) -> i32 {
        use Trainer::*;
        let Kind::Trainer(t) = self.cards[self.obs.hand[hand]].kind else {
            unreachable!()
        };
        let n = self.obs.hand.len();
        let deck = self.us.deck_count;
        // These costs are encoded after the trainer is removed.
        let cost = |i: usize| self.discard_cost(self.obs.hand[i + usize::from(i >= hand)]);
        match t {
            Switch => self.switch(target, 0),
            Boss | Catcher | CounterCatcher => self.gust(0, target),
            Prime => self.gust(source, target),
            EnergySwitch => self.transfer(source, target, energy),
            Hammer => {
                1300 + 50 * i32::from(target == 0) + 10 * self.foe.field[target].energy.len() as i32
            }
            Candy => 1750 + 40 * i32::from(target == 0),
            Turo => -1,
            Nurse | Potion => 1100 + i32::from(self.us.field[target].damage),
            Stretcher => 550 + self.pick(self.us.discard[target]),
            Extra(Item::Retrieval) => {
                let available = self
                    .us
                    .discard
                    .iter()
                    .filter(|&&id| matches!(self.cards[id].kind, Kind::Energy(_)))
                    .count();
                if available < 3 {
                    -1
                } else {
                    1300 - cost(target) - cost(source)
                }
            }
            Vessel => 1170 - cost(target),
            BoxSearch => 1120 - cost(target) - cost(source) - cost(energy),
            Lillie | Iono | Judge => {
                if self.current() >= combat::WIN {
                    return -1;
                }
                let draw = match t {
                    Lillie if self.us.prize_count == 6 => 8,
                    Lillie => 6,
                    Judge => 4,
                    _ => self.us.prize_count,
                };
                let disrupt = match t {
                    Iono => self.foe.hand_count.saturating_sub(self.foe.prize_count),
                    Judge => self.foe.hand_count.saturating_sub(4),
                    _ => 0,
                };
                if deck + n <= draw + 2 || (draw < n && disrupt < 3 && deck > 2) {
                    return -1;
                }
                760 + 25 * draw as i32 + 20 * disrupt as i32
            }
            Research | Carmine if n > 5 || deck <= 9 || self.current() >= combat::WIN => -1,
            Draw3 if deck <= 5 => -1,
            Research | Carmine | Draw3 | Ariana => 870,
            Poffin | NestBall | EnergySearch | PokePad => 1250,
            Arven | Hilda | Jacq | FindEx => 840,
            _ if t.supporter() => 810,
            _ => 1020,
        }
    }

    pub(super) fn transfer(&self, source: usize, target: usize, index: usize) -> i32 {
        let gain = self.gain(target, self.us.field[source].energy[index]);
        if target == 0 && gain > 0 {
            1050 + gain
        } else {
            -1
        }
    }
}
