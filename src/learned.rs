//! A policy over observations only. Search and deployment share exactly the same scorer.
use crate::{
    cards::{Card, Effect, Kind, Trainer},
    game::{extra::Follow, items::Selection, Observation, Pending, Unit},
    links::Link,
    mechanics::Power as Ability,
    special::{self, Special},
    Action,
};
use rand::Rng;
use serde::{Deserialize, Serialize};
// Integer coordinates make model serialization and replay exact. Smooth the
// elite mean and variance separately to avoid premature collapse.
macro_rules! parameters {
    ($($key:ident: $init:expr, $scale:expr;)*) => {
        #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
        pub struct Weights { $($key: i32,)* }
        pub const PRIOR: Weights = Weights { $($key: $init,)* };
        pub const WIDTH: Weights = Weights { $($key: $scale,)* };
        impl Weights {
            pub fn load(path:impl AsRef<std::path::Path>)->Result<Self,String>{
                #[derive(Deserialize)] struct File {weights:Weights}
                let file:File=serde_json::from_slice(&std::fs::read(path.as_ref()).map_err(|e|format!("{}: {e}",path.as_ref().display()))?).map_err(|e|e.to_string())?;
                if false $(||file.weights.$key.unsigned_abs()>10000)* {return Err("invalid policy weight".into())}
                Ok(file.weights)
            }
            pub fn sample(self, sd: Self, rng: &mut impl Rng) -> Self {
                Self { $($key: self.$key + (normal(rng) * sd.$key as f64).round() as i32,)* }
            }
            pub fn fit(&mut self, sd: &mut Self, elites: &[Self]) {
                $(let (mean, width) = update(self.$key, sd.$key,
                    &elites.iter().map(|x| x.$key).collect::<Vec<_>>());
                self.$key = mean;
                sd.$key = width.max($scale/5);)*
            }
        }
    }
}
fn normal(rng: &mut impl Rng) -> f64 {
    (-2.0 * (1.0 - rng.gen::<f64>()).ln()).sqrt() * (rng.gen::<f64>() * std::f64::consts::TAU).cos()
}
fn update(old: i32, width: i32, elite: &[i32]) -> (i32, i32) {
    let n = elite.len() as f64;
    let mean = elite.iter().sum::<i32>() as f64 / n;
    let var = elite
        .iter()
        .map(|&x| (x as f64 - mean).powi(2))
        .sum::<f64>()
        / n;
    (
        (old as f64 * 0.25 + mean * 0.75).round() as i32,
        (width as f64 * 0.55 + var.sqrt() * 0.45).round() as i32,
    )
}
parameters! {
    go_first: 0, 18; opening_hp: 5, 10; cheap_attack: 70, 60;
    bench: 430, 150; draw_engine: 95, 100; duplicate: -45, 65; high_hp: 4, 6;
    evolve: 650, 160; seek_evolution: 230, 130; ball: 270, 140;
    hand_energy: 160, 85; active_energy: 55, 75; charge: 260, 125;
    retreat: -125, 95; ready_damage: 12, 8; gust: -130, 105;
    redraw: 95, 100; draw_card: 62, 35; disrupt: 25, 40; conserve: 8, 4;
    recon: 530, 200; sacrifice: -180, 150; knockout: 270, 130;
    attack: 55, 45; spread: 90, 70; special_energy: 70, 60;
}

// A one-step estimate for already public attackers, never a simulated future
// state. Game::observe() supplies the actual legal attacks and payments.
fn ready(
    cards: &[Card],
    u: &Unit,
    energy: &[usize],
    prizes: usize,
    holder: special::Holder,
) -> i32 {
    let s = cards[u.top()].stats();
    s.attacks
        .iter()
        .filter_map(|m| {
            let reduction = if s.power == Some(Ability::Blood) {
                6 - prizes
            } else {
                0
            };
            let cost = &m.cost[..m.cost.len().saturating_sub(reduction)];
            let need = if m.effect == Effect::StatusDiscount
                && (u.status.poisoned || u.status.burned || u.status.special.is_some())
            {
                0
            } else {
                special::missing_for(cards, energy, cost, holder)
            };
            (need == 0).then_some(match m.effect {
                Effect::HandFuel(n) | Effect::BoardFuel(n) => 2 * i32::from(n),
                Effect::EnergySnipe(n) => {
                    i32::from(n) * special::total_units(cards, energy, holder) as i32
                }
                Effect::BenchScale(n) => 3 * i32::from(n),
                Effect::Snipe => 100,
                Effect::Copy => 120,
                Effect::Spread => 60 + m.damage as i32,
                Effect::ItemLock => 60,
                Effect::Storm => (6 - prizes) as i32 * 50 + m.damage as i32,
                _ => m.damage as i32,
            })
        })
        .max()
        .unwrap_or(0)
}

impl Weights {
    pub fn choose(&self, cards: &[Card], o: &Observation<'_>, rng: &mut impl Rng) -> usize {
        if o.actions.len() == 1 {
            return 0;
        }
        let a = o.actor;
        let p = &o.boards[a];
        let q = &o.boards[1 - a];
        let hand = o.hand.len() as i32;
        let deck = p.deck_count as i32;
        let scarce = deck <= self.conserve;
        let held = |i: usize| &cards[o.hand[i]];
        let energy = |i: usize| matches!(cards[i].kind, Kind::Energy(_) | Kind::Special(_));
        let has_energy = o.hand.iter().any(|&i| energy(i));
        let foe_hp = |j: usize| o.max_hp[1 - a][j].saturating_sub(q.field[j].damage) as i32;
        let growth = p
            .active_powers
            .contains(&Some(Ability::Link(Link::WildGrowth)));
        let holder = |u: &Unit| {
            special::Holder::new(&cards[u.top()], p.prize_count > q.prize_count).with_growth(growth)
        };
        let threat = |j: usize| {
            let u = &p.field[j];
            if j == 0 && u.status.no_attack_until >= o.turn {
                return 0;
            }
            ready(cards, u, &u.energy, q.prize_count, holder(u))
        };
        let card_value = |i: usize, in_hand: bool| -> i32 {
            let card = &cards[i];
            match &card.kind {
                Kind::Pokemon(s) => {
                    let evolves = s
                        .evolves_from
                        .as_ref()
                        .is_some_and(|name| p.field.iter().any(|u| cards[u.top()].name == *name));
                    let engine = matches!(
                        s.power,
                        Some(
                            Ability::Recon | Ability::Tandem | Ability::Restart | Ability::Skyline
                        )
                    ) || o.hand.iter().any(|&j| {
                        matches!(&cards[j].kind, Kind::Pokemon(t)
                            if t.evolves_from.as_ref() == Some(&card.name))
                    });
                    let duplicate = p.field.iter().any(|u| cards[u.top()].id == card.id)
                        || o.hand.iter().filter(|&&id| cards[id].id == card.id).count()
                            > usize::from(in_hand);
                    self.high_hp * s.hp as i32 / 10
                        + self.draw_engine * engine as i32
                        + self.duplicate * duplicate as i32
                        + if evolves {
                            self.seek_evolution
                        } else if card.basic() {
                            35
                        } else {
                            -40
                        }
                }
                Kind::Energy(_) | Kind::Special(_) => {
                    35 + self.hand_energy * (!o.attached && !has_energy) as i32
                }
                Kind::Trainer(t) if t.supporter() && !o.supported => 80,
                _ => 40,
            }
        };
        let pivot = |slot: usize| {
            let hp = o.max_hp[a][slot].saturating_sub(p.field[slot].damage);
            self.ready_damage * threat(slot) / 10
                + hp as i32 / 4
                + p.field[slot].energy.len() as i32 * 22
        };
        let target = |slot: usize, damage: i32| {
            let hp = foe_hp(slot);
            let prizes = cards[q.field[slot].top()].stats().prizes;
            let bonus = if hp <= damage {
                self.knockout * prizes as i32
            } else {
                0
            };
            bonus - hp + q.field[slot].energy.len() as i32 * 15
        };
        let charge = |slot: usize, id: usize| {
            let unit = &p.field[slot];
            let stats = cards[unit.top()].stats();
            let context = holder(unit);
            let after = [&unit.energy[..], &[id]].concat();
            let damage = ready(cards, unit, &after, q.prize_count, context);
            let useful = unit.improves_cost(cards, &after, context);
            self.active_energy * (slot == 0) as i32
                + self.ready_damage * (damage - threat(slot)) / 10
                + 65 * useful as i32
                + (stats.hp as i32 / 4)
                + if matches!(cards[id].kind, Kind::Special(Special::NeoUpper)) {
                    if stats.stage2 {
                        self.special_energy
                    } else {
                        -self.special_energy
                    }
                } else {
                    0
                }
        };
        let redraw = |n: i32| self.redraw + self.draw_card * (n - hand + 1);
        let score = |action: &Action| -> i32 {
            use Action::*;
            match *action {
                First { go_first } => self.go_first * go_first as i32,
                Place { hand } if p.field.is_empty() => {
                    let s = held(hand).stats();
                    self.opening_hp * s.hp as i32 / 10
                        + self.cheap_attack * s.attacks.iter().any(|m| m.cost.len() <= 1) as i32
                }
                Place { hand } => {
                    self.bench + card_value(o.hand[hand], true) - p.field.len() as i32 * 18
                }
                Bonus { draw } => draw as i32,
                Ready | StopSearch | Skip | End => 0,
                Promote { slot } => pivot(slot),
                Retreat { slot, ref pay } => {
                    self.retreat + pivot(slot) - pivot(0) - pay.len() as i32 * 35
                }
                Evolve { slot, .. } => self.evolve + 25 * (slot == 0) as i32,
                Attach { hand, slot } => self.charge + charge(slot, o.hand[hand]),
                Pick { card } => 100 + card_value(card, false),
                Ultra { discard, .. } => {
                    self.ball + 80
                        - discard
                            .iter()
                            .map(|&i| card_value(o.hand[i], true))
                            .sum::<i32>()
                }
                Play {
                    hand,
                    target: j,
                    source,
                    ..
                } => {
                    let Kind::Trainer(t) = held(hand).kind else {
                        return 0;
                    };
                    match t {
                        Trainer::Turo if p.field.len() <= 1 || p.field[j].damage == 0 => -1,
                        Trainer::Candy => self.evolve + 10,
                        Trainer::Boss
                        | Trainer::Catcher
                        | Trainer::CounterCatcher
                        | Trainer::Prime => {
                            let dmg = threat(source);
                            self.gust + target(j, dmg) - target(0, threat(0))
                                + (dmg - threat(0)) / 2
                        }
                        Trainer::Switch => self.retreat + pivot(j) - pivot(0),
                        Trainer::Lillie => redraw(if p.prize_count == 6 { 8 } else { 6 }),
                        Trainer::Iono => {
                            redraw(p.prize_count as i32)
                                + self.disrupt * (q.hand_count as i32 - q.prize_count as i32)
                        }
                        Trainer::Research | Trainer::Carmine if scarce => -1,
                        Trainer::Research => redraw(7),
                        Trainer::Carmine => redraw(5),
                        Trainer::Stretcher => self.ball / 2 + card_value(p.discard[j], false),
                        Trainer::Rod => {
                            if scarce {
                                500
                            } else {
                                40
                            }
                        }
                        Trainer::Generator => self.charge,
                        Trainer::Hilda => self.ball + self.hand_energy * (!has_energy) as i32,
                        Trainer::Poffin | Trainer::NestBall => self.bench + 100,
                        _ => self.ball,
                    }
                }
                Stadium { .. } | PairStadium { .. } | UseStadium => 330,
                Equip { slot, .. } => 370 + pivot(slot) / 5,
                Power {
                    slot,
                    source,
                    target,
                    index,
                    ..
                } if crate::policy::reverse_transfer(
                    cards[p.field[slot].top()].stats().power,
                    slot,
                    source,
                    target,
                    index,
                ) =>
                {
                    -1000
                }
                Power {
                    slot,
                    target: j,
                    index,
                    count,
                    ..
                } => {
                    let s = cards[p.field[slot].top()].stats();
                    match s.power {
                        Some(Ability::Link(
                            Link::DrawOne | Link::DrawDiscard | Link::DrawToFive | Link::Cycle,
                        )) if scarce => -1,
                        Some(Ability::Link(
                            Link::WaterFlow
                            | Link::FireFlow
                            | Link::ElectricFlow
                            | Link::StoneArms
                            | Link::Trio
                            | Link::PsyDraw
                            | Link::HandCharge
                            | Link::TherapyAttach,
                        )) if j < p.field.len() => {
                            o.hand.get(index).map_or(0, |&id| 300 + charge(j, id))
                        }
                        Some(Ability::Link(Link::Dynamo | Link::Generator | Link::RockHeal))
                            if j < p.field.len() =>
                        {
                            p.discard.get(index).map_or(0, |&id| 300 + charge(j, id))
                        }
                        Some(Ability::Bomb | Ability::Magnet)
                            if q.prize_count <= 1 || p.field.len() == 1 =>
                        {
                            -1000
                        }
                        Some(Ability::Bomb) => {
                            self.sacrifice + target(j, if s.stage2 { 130 } else { 50 }) + 70
                        }
                        Some(Ability::Magnet) => {
                            self.sacrifice
                                + 130
                                    * p.discard.iter().filter(|&&id| energy(id)).count().min(3)
                                        as i32
                        }
                        Some(Ability::MoveDamage) => {
                            500 + count as i32 * 50 + target(j, 10 * count as i32)
                        }
                        Some(Ability::Recycle)
                            if p.field.len() == 1 || deck <= 3 || slot == 0 && threat(0) > 0 =>
                        {
                            -1
                        }
                        Some(Ability::Transfer) if j != 0 || threat(0) > 0 => -1,
                        Some(Ability::Poison)
                            if !p.field[0].status.poisoned
                                && cards[p.field[0].top()]
                                    .stats()
                                    .attacks
                                    .iter()
                                    .any(|m| m.effect == Effect::StatusDiscount) =>
                        {
                            600
                        }
                        Some(Ability::Embrace) => p
                            .discard
                            .iter()
                            .find(|&&id| {
                                matches!(
                                    cards[id].kind,
                                    Kind::Energy(crate::cards::Element::Psychic)
                                )
                            })
                            .map_or(-1, |&id| if threat(j) > 0 { -1 } else { charge(j, id) }),
                        Some(Ability::Blower | Ability::Poison) => -1,
                        Some(Ability::Squawk) => redraw(6),
                        Some(
                            Ability::Recon | Ability::Restart | Ability::DrawKo | Ability::Coin,
                        ) if scarce => -1,
                        Some(Ability::Recon) => self.recon,
                        Some(Ability::Tandem) => self.bench + 120,
                        _ => 420,
                    }
                }
                // Slots and indices have different meanings for each effect.
                // Unknown effects must not index either field or a hidden zone.
                Resolve { slot, index } => match o.pending {
                    Some(Pending::Follow(Follow::HandFuel(_, d) | Follow::BoardFuel(_, d))) => {
                        // Stop paying when base damage already covers the active.
                        if i32::from(d) >= foe_hp(0) {
                            -1
                        } else {
                            300 + slot as i32
                        }
                    }
                    Some(Pending::Follow(Follow::Refill(_))) if scarce => -1,
                    Some(Pending::Follow(Follow::Wave)) => {
                        if slot == 0 {
                            -1
                        } else {
                            400 + target(slot, 120)
                        }
                    }
                    Some(Pending::Follow(Follow::Replace | Follow::Diverse(..))) => {
                        100 + card_value(index, false)
                    }
                    Some(Pending::Follow(Follow::Gather)) if threat(0) > 0 => -1,
                    Some(Pending::Item(Selection::Scrapper(_))) if index == a => -1,
                    Some(Pending::Item(
                        Selection::Codebreaking { .. } | Selection::Orb | Selection::Trolley(_),
                    )) => 100 + card_value(index, false),
                    Some(
                        Pending::Item(Selection::CrispinAttach(_))
                        | Pending::Pump(..)
                        | Pending::FirePump(..)
                        | Pending::Turbo(_),
                    ) => 300 + charge(slot, index),
                    Some(
                        Pending::Item(Selection::Trumpet(_) | Selection::Sada(_))
                        | Pending::Follow(Follow::FireRecycle(_)),
                    ) => 300 + charge(slot, p.discard[index]),
                    Some(Pending::Generator(_)) if slot < p.field.len() => o
                        .visible_top
                        .get(index)
                        .map_or(200, |&id| 300 + charge(slot, id)),
                    Some(Pending::Magnet(_) | Pending::Charge(..)) if slot < p.field.len() => p
                        .discard
                        .get(index)
                        .map_or(200, |&id| 300 + charge(slot, id)),
                    Some(Pending::Rod(_)) => p
                        .discard
                        .get(index)
                        .map_or(200, |&id| 100 + card_value(id, false)),
                    Some(Pending::Recon) => o
                        .visible_top
                        .get(index)
                        .map_or(200, |&id| card_value(id, false)),
                    Some(Pending::Ability(Link::DualEngine, _))
                        if slot < p.field.len() && o.searchable.contains(&index) =>
                    {
                        300 + charge(slot, index)
                    }
                    Some(Pending::Ability(
                        Link::MetalMaker | Link::TopDragon | Link::TopThree | Link::EvolveAttach,
                        _,
                    )) if slot < p.field.len() => o
                        .visible_top
                        .get(index)
                        .map_or(200, |&id| 300 + charge(slot, id)),
                    Some(Pending::Ability(Link::EvolveHeal, _)) if slot < p.field.len() => {
                        200 + i32::from(p.field[slot].damage)
                    }
                    Some(Pending::Snipe(n) | Pending::Arc(n)) if slot < q.field.len() => {
                        target(slot, n as i32)
                    }
                    Some(Pending::Spread(_)) if slot < q.field.len() => target(slot, 10),
                    Some(Pending::Blower) if slot < p.field.len() => pivot(slot),
                    _ => 200,
                },
                Attack { attack, .. } | Copy { attack, .. } => {
                    let u = if matches!(action, Copy { .. }) {
                        &q.field[0]
                    } else {
                        &p.field[0]
                    };
                    let m = &cards[u.top()].stats().attacks[attack];
                    let basics = |e: &[usize]| {
                        e.iter()
                            .filter(|&&id| matches!(cards[id].kind, Kind::Energy(_)))
                            .count() as i32
                    };
                    let d = match m.effect {
                        Effect::Scale(..) if matches!(action, Attack { .. }) => {
                            i32::from(o.attack_info[attack].scaled_damage.unwrap_or(m.damage))
                        }
                        Effect::Aim(n) => i32::from(n),
                        Effect::Volley(n) => i32::from(n) * q.field.len() as i32,
                        Effect::Arc(n) => {
                            i32::from(m.damage) + i32::from(n) * i32::from(q.field.len() > 1)
                        }
                        Effect::Splash(n) => {
                            i32::from(m.damage) + i32::from(n) * (q.field.len() - 1) as i32
                        }
                        Effect::Chain(n) => i32::from(m.damage) + i32::from(n),
                        Effect::Lunar
                            if !p
                                .field
                                .iter()
                                .skip(1)
                                .any(|u| cards[u.top()].name == "Lunatone") =>
                        {
                            return -1
                        }
                        Effect::HandFuel(n) => basics(o.hand) * i32::from(n),
                        Effect::BoardFuel(n) => {
                            p.field.iter().map(|u| basics(&u.energy)).sum::<i32>() * i32::from(n)
                        }
                        Effect::BenchScale(n) => (p.field.len() - 1) as i32 * i32::from(n),
                        Effect::EnergySnipe(n) => p.field[0].energy.len() as i32 * i32::from(n),
                        Effect::EnergyBoth => {
                            m.damage as i32
                                + 30 * (p.field[0].energy.len() + q.field[0].energy.len()) as i32
                        }
                        Effect::Tail => 2 * p.field[0].damage as i32,
                        Effect::Redraw(_) if scarce || hand > 5 => return -1,
                        _ => m.damage as i32,
                    };
                    self.attack
                        + d / 2
                        + match m.effect {
                            Effect::ExtraPrize if d >= foe_hp(0) => self.knockout,
                            Effect::Spread => self.spread,
                            Effect::Storm => (6 - q.prize_count) as i32 * 25,
                            Effect::Snipe => 50,
                            _ => 0,
                        }
                }
                _ => 100, // New engine actions get a neutral prior.
            }
        };
        o.actions
            .iter()
            .enumerate()
            .max_by_key(|(_, x)| (score(x), rng.gen::<u32>()))
            .unwrap()
            .0
    }
}
