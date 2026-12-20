//! Public-information rollout priorities. The scale is relative to the best
//! legal move, with small gaps for interchangeable setup moves and large gaps
//! for immediate wins or self-defeating choices.
use crate::{
    cards::{Card, Condition, Effect, Kind, Trainer},
    game::{
        extra::Follow as F,
        items::{Item, Selection},
        Observation, Pending, Unit,
    },
    links::Link as L,
    mechanics::{Power as P, Stadium as V, Tool},
    special::{self, Holder, Special},
    Action,
};

fn energy(c: &Card) -> bool {
    matches!(c.kind, Kind::Energy(_) | Kind::Special(_))
}
fn basic_count(cards: &[Card], zone: &[usize]) -> i32 {
    zone.iter()
        .filter(|&&id| matches!(cards[id].kind, Kind::Energy(_)))
        .count() as i32
}

pub(super) fn scores(cards: &[Card], o: &Observation<'_>) -> Vec<f32> {
    let a = o.actor;
    let p = &o.boards[a];
    let q = &o.boards[1 - a];
    let held = |i: usize| &cards[o.hand[i]];
    let hand = o.hand.len() as i32;
    let deck = p.deck_count as i32;
    let fuel = basic_count(cards, o.hand);
    let has_energy = o.hand.iter().any(|&id| energy(&cards[id]));
    let has_candy = o
        .hand
        .iter()
        .any(|&id| matches!(cards[id].kind, Kind::Trainer(Trainer::Candy)));
    let field_fuel: i32 = p.field.iter().map(|u| basic_count(cards, &u.energy)).sum();
    let held_fuel = p.field.iter().any(|u| {
        cards[u.top()]
            .stats()
            .attacks
            .iter()
            .any(|m| matches!(m.effect, Effect::HandFuel(_)))
    });
    let hp = |side: usize, i: usize| {
        o.max_hp[side][i].saturating_sub(o.boards[side].field[i].damage) as i32
    };
    let holder = |u: &Unit| {
        Holder::new(&cards[u.top()], p.prize_count > q.prize_count)
            .with_growth(p.active_powers.contains(&Some(P::Link(L::WildGrowth))))
    };
    let prizes = |i: usize| cards[q.field[i].top()].stats().prizes as i32;
    let payoff = |i: usize, d: i32| -> i32 {
        let left = hp(1 - a, i);
        if left <= 0 {
            return -100;
        }
        let ko = left <= d;
        if ko && (prizes(i) >= p.prize_count as i32 || q.field.len() == 1) {
            return 160;
        }
        let invested = q.field[i].energy.len() as i32;
        7 * invested + if ko { 35 * prizes(i) } else { -(left - d) / 12 }
    };
    let forecast = |slot: usize, energies: &[usize], target: usize| -> i32 {
        let u = &p.field[slot];
        let c = &cards[u.top()];
        let s = c.stats();
        let Some(v) = q.field.get(target) else {
            return 0;
        };
        let def = cards[v.top()].stats();
        if slot == 0
            && o.turn > 0
            && (u.status.no_attack_until >= o.turn
                || matches!(
                    u.status.special,
                    Some(Condition::Asleep | Condition::Paralyzed)
                ))
        {
            return 0;
        }
        let h = holder(u);
        s.attacks
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let quote = o.attack_info.get(i).filter(|_| slot == 0);
                let missing = if let Some(t) = quote {
                    special::missing_for(cards, energies, &t.cost, h).saturating_sub(t.any_discount)
                } else {
                    special::missing_for(cards, energies, &m.cost, h).saturating_sub(
                        if s.power == Some(P::Blood) {
                            6 - q.prize_count
                        } else {
                            0
                        },
                    )
                };
                if missing > 0 {
                    return 0;
                }
                use Effect::*;
                let base = quote.and_then(|t| t.scaled_damage).unwrap_or(m.damage) as i32;
                let d = match m.effect {
                    BenchScale(n) => (p.field.len() as i32 - 1) * n as i32,
                    HandFuel(n) => fuel * n as i32,
                    BoardFuel(n) => field_fuel * n as i32,
                    EnergySnipe(n) => energies.len() as i32 * n as i32,
                    HandPower => 10 * hand,
                    EnergyBoth => base + 30 * (energies.len() + v.energy.len()) as i32,
                    EnergyFoe => base + 20 * v.energy.len() as i32,
                    EnergyField => {
                        60 * (field_fuel
                            + q.field.iter().map(|u| u.energy.len() as i32).sum::<i32>())
                    }
                    Storm => base + 50 * (6 - q.prize_count as i32),
                    Tail => 2 * u.damage as i32,
                    ItemLock => 60,
                    Snipe => 100,
                    NeedsStadium if o.stadium.is_none() => 0,
                    _ => base,
                };
                if matches!(
                    m.effect,
                    HandFuel(_) | BoardFuel(_) | Tail | Snipe | EnergySnipe(_)
                ) {
                    d
                } else {
                    (d * (1 + i32::from(def.weakness == Some(s.element)))
                        - i32::from(def.resistance == Some(s.element))
                            * def.resistance_amount as i32)
                        .max(0)
                }
            })
            .max()
            .unwrap_or(0)
    };
    let dmg = |i: usize, t: usize| forecast(i, &p.field[i].energy, t);
    let current = if p.field.is_empty() || q.field.is_empty() {
        0
    } else {
        dmg(0, 0)
    };
    let pivot = |i: usize| {
        let d = dmg(i, 0);
        (d.min(320) / 6)
            + hp(a, i) / 22
            + 15 * p.field[i].energy.len() as i32
            + if d > 0 && d >= hp(1 - a, 0) { 22 } else { 0 }
    };
    let attach = |slot: usize, id: usize| {
        let Some(u) = p.field.get(slot) else {
            return -40;
        };
        let s = cards[u.top()].stats();
        let before = dmg(slot, 0);
        let mut next = [0; 61];
        let n = u.energy.len();
        next[..n].copy_from_slice(&u.energy);
        next[n] = id;
        let after = forecast(slot, &next[..=n], 0);
        let h = holder(u);
        let improves = s.attacks.iter().any(|m| {
            special::missing_for(cards, &next[..=n], &m.cost, h)
                < special::missing_for(cards, &u.energy, &m.cost, h)
        });
        let useful = improves || after > before;
        let base = if useful { -1 } else { -5 };
        let active = if slot == 0 && useful { 25 } else { 0 };
        let rising = (after - before).clamp(0, 280) / 9;
        let special = if matches!(cards[id].kind, Kind::Special(Special::NeoUpper)) && !s.stage2 {
            -14
        } else {
            0
        };
        let placement = match s.power {
            Some(P::Recon | P::Infernal | P::Quick | P::Marnie) => 12,
            Some(P::Coin) => 19,
            Some(P::Bomb | P::Jewels | P::Fan | P::Skyline | P::DrawKo | P::Restart) => -13,
            _ if s.attacks.iter().any(|m| {
                matches!(
                    m.effect,
                    Effect::Spread | Effect::BoardFuel(_) | Effect::Shadow
                )
            }) =>
            {
                14
            }
            _ => 0,
        };
        let synergy = if s.power == Some(P::MoveDamage)
            && n == 0
            && matches!(
                cards[id].kind,
                Kind::Energy(crate::cards::Element::Darkness)
            ) {
            19
        } else {
            0
        };
        base + active
            + rising
            + special
            + synergy
            + if useful { placement } else { 0 }
            + s.hp as i32 / 36
            - 3 * n as i32
    };
    let card = |id: usize| {
        let c = &cards[id];
        let copies = o.hand.iter().filter(|&&i| i == id).count();
        match &c.kind {
            Kind::Pokemon(s) => {
                let duplicate = p.field.iter().any(|u| u.top() == id);
                let evolves = p
                    .field
                    .iter()
                    .any(|u| s.evolves_from.as_ref() == Some(&cards[u.top()].name));
                let line=o.hand.iter().any(|&i| {matches!(&cards[i].kind,Kind::Pokemon(t) if t.evolves_from.as_ref()==Some(&c.name))});
                let potential = s
                    .attacks
                    .iter()
                    .map(|m| {
                        if matches!(
                            m.effect,
                            Effect::HandFuel(_) | Effect::BoardFuel(_) | Effect::EnergyBoth
                        ) {
                            210
                        } else {
                            m.damage as i32
                        }
                    })
                    .max()
                    .unwrap_or(0);
                // A visible search may expose the rest of the evolution chain.
                let next = if c.basic() {
                    o.searchable
                        .iter()
                        .filter_map(|&j| match &cards[j].kind {
                            Kind::Pokemon(t) if t.evolves_from.as_ref() == Some(&c.name) => {
                                Some(match t.power {
                                    Some(
                                        P::Recon | P::Coin | P::Infernal | P::Embrace | P::Quick,
                                    ) => 36,
                                    Some(P::Jewels | P::Bomb) => 16,
                                    _ if t.prizes > 1 => 24,
                                    _ => 18,
                                })
                            }
                            _ => None,
                        })
                        .max()
                        .unwrap_or_default()
                } else {
                    0
                };
                let ability = match s.power {
                    Some(P::Recon | P::Quick | P::Infernal | P::Marnie | P::Embrace | P::Coin) => {
                        14
                    }
                    Some(
                        P::Jewels
                        | P::Tandem
                        | P::Fan
                        | P::Metal
                        | P::Skyline
                        | P::Restart
                        | P::DrawKo,
                    ) if !duplicate => 10,
                    Some(P::Blood) if q.prize_count <= 3 => 14,
                    Some(P::Bomb | P::Motor | P::MoveDamage | P::Teal) => 6,
                    _ => 0,
                };
                let stage = if evolves {
                    32
                } else if c.basic() {
                    12
                } else if has_candy && s.stage2 {
                    36
                } else {
                    -17
                };
                stage
                    + ability * (27) / 10
                    + next * (13) / 10
                    + potential * (3) / 240
                    + if line { 9 } else { 0 }
                    - if duplicate || copies > 1 { 21 } else { 0 }
            }
            Kind::Energy(_) | Kind::Special(_) => {
                let benefit = p
                    .field
                    .iter()
                    .enumerate()
                    .map(|(i, _)| attach(i, id))
                    .max()
                    .unwrap_or(0);
                if !o.attached && !has_energy {
                    50 + benefit / 2
                } else if held_fuel {
                    18
                } else if !o.attached {
                    9 + benefit / 4
                } else {
                    6
                }
            }
            Kind::Trainer(t) => match t {
                Trainer::Candy
                    if o.hand
                        .iter()
                        .any(|&i| matches!(&cards[i].kind,Kind::Pokemon(s) if s.stage2)) =>
                {
                    44
                }
                Trainer::Poffin | Trainer::NestBall if p.field.len() < 3 => 32,
                Trainer::Boss | Trainer::CounterCatcher if current > 0 && q.field.len() > 1 => 24,
                Trainer::Iono | Trainer::Research | Trainer::Lillie if !o.supported && hand < 5 => {
                    34
                }
                Trainer::Vessel if !has_energy && !o.attached => 34,
                Trainer::Extra(Item::Retrieval) if held_fuel => 39,
                _ if t.supporter() && o.supported => 4,
                Trainer::PokePad | Trainer::UltraBall if p.field.len() >= 2 => 28,
                _ if t.searches() => 16,
                _ => 10,
            },
            Kind::Tool(Tool::Balloon) if current == 0 => 19,
            _ => 7,
        }
    };
    let cost = |id: usize| {
        let v = card(id).clamp(0, 40);
        if o.hand.iter().filter(|&&x| x == id).count() > 1 {
            v / 3
        } else {
            v
        }
    };
    let score = |act: &Action| -> i32 {
        use Action::*;
        match *act {
            First { go_first } => {
                if go_first {
                    15
                } else {
                    0
                }
            }
            Ready | Skip | StopSearch | End => 0,
            Place { hand: i } => {
                let s = held(i).stats();
                if p.field.is_empty() {
                    let cheap = s.attacks.iter().any(|m| m.cost.len() <= 1);
                    let lock = s.attacks.iter().any(|m| m.effect == Effect::ItemLock);
                    30 * i32::from(cheap) + 8 * i32::from(lock) + s.hp as i32 / 30
                        - 6 * s.retreat as i32
                } else {
                    75 + card(o.hand[i]) / 2 - 2 * p.field.len() as i32
                }
            }
            Bonus { draw } => draw as i32 * 10,
            Evolve { slot, .. } => {
                100 + if slot == 0 { 7 } else { 0 } + p.field[slot].energy.len() as i32 * 3
            }
            Promote { slot } => pivot(slot),
            Retreat { slot, ref pay } => {
                let gain = pivot(slot) - pivot(0) - 4 - pay.len() as i32 * 3;
                if dmg(slot, 0) > current && gain > 0 {
                    52 + gain / 3
                } else {
                    -33
                }
            }
            Attach { hand: i, slot } => {
                let benefit = attach(slot, o.hand[i]);
                if benefit < 7 && held_fuel && matches!(held(i).kind, Kind::Energy(_)) {
                    -30
                } else {
                    40 + benefit
                }
            }
            Pick { card: id } => 15 + card(id),
            Ultra {
                discard: [i, j], ..
            } => {
                if deck < 3 {
                    -24
                } else {
                    76 - (cost(o.hand[i]) + cost(o.hand[j])) / 2
                }
            }
            Stadium { hand: i } => {
                if matches!(held(i).kind, Kind::Stadium(V::Watch | V::Tower)) && o.stadium.is_none()
                {
                    20
                } else {
                    60
                }
            }
            PairStadium { .. } => 65,
            UseStadium => {
                if deck < 5
                    || o.stadium
                        .is_some_and(|(_, i)| matches!(cards[i].kind, Kind::Stadium(V::Academy)))
                {
                    -35
                } else {
                    49
                }
            }
            Equip { slot, hand: i } => match held(i).kind {
                Kind::Tool(Tool::Evolution | Tool::Devolution | Tool::Turbo) => {
                    if slot == 0 && current < 90 {
                        55
                    } else {
                        -14
                    }
                }
                Kind::Tool(Tool::Balloon) => {
                    if slot == 0 && current == 0 {
                        70
                    } else {
                        23
                    }
                }
                Kind::Tool(Tool::Crystal) if !cards[p.field[slot].top()].stats().tera => -30,
                _ => 50 + pivot(slot) / 3,
            },
            Dismiss { .. } => -40,
            Play {
                hand: i,
                target: t,
                source: s,
                ..
            } => {
                let Kind::Trainer(tr) = held(i).kind else {
                    return 0;
                };
                let residual = |k: usize| o.hand[k + usize::from(k >= i)];
                let redraw = |n: i32| {
                    if deck <= n + 1 {
                        -30
                    } else {
                        49 + (n - hand) * 7
                    }
                };
                use Trainer::*;
                match tr {
                    Candy => 102 + if t == 0 { 7 } else { 0 },
                    Poffin | NestBall => {
                        if p.field.len() < 4 {
                            82
                        } else {
                            61
                        }
                    }
                    Arven | Hilda if deck > 7 => {
                        if has_energy || o.attached {
                            44
                        } else {
                            64
                        }
                    }
                    Iono => {
                        redraw(p.prize_count as i32)
                            + 7 * (q.hand_count as i32 - q.prize_count as i32)
                    }
                    Research => redraw(7),
                    Carmine => redraw(5),
                    Lillie => redraw(if p.prize_count == 6 { 8 } else { 6 }),
                    Judge => redraw(4) + 3 * (q.hand_count as i32 - 4),
                    Draw3 => {
                        if deck > 7 {
                            51
                        } else {
                            -20
                        }
                    }
                    Boss | Catcher | Prime | CounterCatcher => {
                        let d = dmg(s, t);
                        let gain = payoff(t, d) - payoff(0, current) + (d - current) / 8;
                        if d > 0 && d >= hp(1 - a, t) && gain > 4 {
                            6 + gain.min(90)
                        } else {
                            -40
                        }
                    }
                    Switch => {
                        if dmg(t, 0) > current {
                            41 + (pivot(t) - pivot(0)) / 2
                        } else {
                            -40
                        }
                    }
                    Potion | Nurse => {
                        if p.field[t].damage > 0 {
                            39 + p.field[t].damage as i32 / 12
                        } else {
                            -40
                        }
                    }
                    Turo => {
                        if p.field.len() > 1 && p.field[t].damage > 80 && dmg(t, 0) < 50 {
                            48
                        } else {
                            -40
                        }
                    }
                    Stretcher => 32 + card(p.discard[t]),
                    Rod => {
                        if deck <= 8 {
                            84
                        } else {
                            16
                        }
                    }
                    EnergySwitch => {
                        if dmg(s, 0) == 0 && t == 0 && current == 0 {
                            41
                        } else {
                            -38
                        }
                    }
                    Vessel => {
                        if !has_energy && !o.attached || held_fuel {
                            82 - cost(residual(t))
                        } else {
                            29 - cost(residual(t))
                        }
                    }
                    BoxSearch => 68 - (cost(residual(t)) + cost(residual(s))) / 2,
                    Extra(Item::Retrieval) => {
                        if held_fuel {
                            87 - (cost(residual(t)) + cost(residual(s))) / 2
                        } else {
                            38
                        }
                    }
                    Generator => 77,
                    _ if deck <= 2 => -32,
                    _ if tr.searches() => 104,
                    _ => 51,
                }
            }
            Power {
                slot,
                source,
                target: t,
                index: i,
                count,
            } => {
                let power = p.active_powers.get(slot).copied().flatten();
                match power {
                    Some(P::Tandem | P::Fan | P::Metal | P::Quick) => {
                        if deck > 3 {
                            93
                        } else {
                            -30
                        }
                    }
                    Some(P::Recon | P::Coin | P::DrawKo | P::Restart) => {
                        if deck > 7 {
                            92
                        } else {
                            -28
                        }
                    }
                    Some(P::MoveDamage) => 74 + payoff(t, count as i32 * 10) + 5 * count as i32,
                    Some(P::Bomb) => {
                        let d = if cards[p.field[slot].top()].stats().stage2 {
                            130
                        } else {
                            50
                        };
                        if q.prize_count <= 1 || p.field.len() == 1 {
                            -99
                        } else if hp(1 - a, t) <= d {
                            46 + payoff(t, d)
                        } else if t == 0
                            && current > 0
                            && current < hp(1 - a, 0)
                            && current + d >= hp(1 - a, t)
                        {
                            66
                        } else {
                            -40
                        }
                    }
                    Some(P::Motor) => {
                        if deck > 7 {
                            69 - cost(o.hand[i])
                        } else {
                            -28
                        }
                    }
                    Some(P::Squawk) => {
                        if hand < 4 && deck > 7 {
                            32
                        } else {
                            -29
                        }
                    }
                    Some(P::Teal) => {
                        if deck > 3 {
                            78
                        } else {
                            -19
                        }
                    }
                    Some(P::Magnet) => {
                        if p.field.len() > 1
                            && q.prize_count >= 3
                            && basic_count(cards, p.discard) >= 2
                        {
                            69
                        } else {
                            -45
                        }
                    }
                    Some(P::Embrace) => {
                        if dmg(t, 0) > 0 {
                            -25
                        } else {
                            64 + attach(t, p.discard[i])
                        }
                    }
                    Some(P::Poison) => {
                        if cards[p.field[0].top()]
                            .stats()
                            .attacks
                            .iter()
                            .any(|m| m.effect == Effect::StatusDiscount)
                            && !p.field[0].status.poisoned
                        {
                            78
                        } else {
                            -44
                        }
                    }
                    Some(P::Recycle) => {
                        if p.field.len() > 1 && deck > 6 && slot != 0 {
                            37
                        } else {
                            -44
                        }
                    }
                    Some(P::Transfer | P::Link(L::SolarTransfer)) => {
                        if source > t && t == 0 && current == 0 {
                            42
                        } else {
                            -55
                        }
                    }
                    Some(P::Link(L::BubbleGathering | L::FireOff | L::WashOut)) => -55,
                    Some(P::Blower | P::Replace) => -40,
                    _ => 53,
                }
            }
            Resolve { slot: t, index: i } => {
                use Pending::*;
                match o.pending {
                    Some(Spread(n)) => {
                        70 + payoff(t, 10)
                            + if hp(1 - a, t) <= 10 * n as i32 && hp(1 - a, t) > 0 {
                                34
                            } else {
                                0
                            }
                    }
                    Some(Snipe(n) | Arc(n)) => 70 + payoff(t, n as i32),
                    Some(Shadow) => 70 + payoff(t, 30),
                    Some(Hawk) => 60 + payoff(t, 10) + payoff(i, 10),
                    Some(Follow(F::HandFuel(_, d) | F::BoardFuel(_, d))) => {
                        if d as i32 >= hp(1 - a, 0) {
                            -60
                        } else {
                            47 + if t == 0 { -12 } else { 0 }
                        }
                    }
                    Some(Follow(F::Wave)) => 60 + payoff(t, 120),
                    Some(
                        Follow(F::Replace | F::Diverse(..))
                        | Item(
                            Selection::Codebreaking { .. }
                            | Selection::Orb
                            | Selection::Trolley(_)
                            | Selection::CrispinHand,
                        ),
                    ) => 22 + card(i),
                    Some(Jewels) => 48,
                    Some(MachineEvo(_)) => 21 + card(i) + 3 * p.field[t].energy.len() as i32,
                    Some(
                        Rod(_) | Ash(_) | Restore(_) | City(_) | Item(Selection::Retrieval { .. }),
                    ) => 22 + card(p.discard[i]),
                    Some(
                        Charge(..)
                        | Magnet(_)
                        | Item(Selection::Sada(_) | Selection::Trumpet(_))
                        | Follow(F::FireRecycle(_)),
                    ) => 40 + attach(t, p.discard[i]),
                    Some(Generator(_)) => o.visible_top.get(i).map_or(20, |&id| 41 + attach(t, id)),
                    Some(Recon | Attract | Item(Selection::Pokegear)) => {
                        o.visible_top.get(i).map_or(20, |&id| 20 + card(id))
                    }
                    Some(
                        Turbo(_) | FirePump(..) | Pump(..) | Item(Selection::CrispinAttach(_)),
                    ) => 44 + attach(t, i),
                    Some(Blower) => pivot(t),
                    Some(Claim { .. }) => 0,
                    _ if o.searchable.contains(&i) => 20 + card(i),
                    _ => 23,
                }
            }
            Attack { attack: i, .. } | Copy { attack: i, .. } | Borrow { attack: i, .. } => {
                let id = match act {
                    Action::Copy { .. } => q.field[0].top(),
                    Borrow { source, .. } => *source,
                    _ => p.field[0].top(),
                };
                let Some(m) = cards[id].stats().attacks.get(i) else {
                    return 0;
                };
                let s = cards[p.field[0].top()].stats();
                let vs = cards[q.field[0].top()].stats();
                let base = if matches!(act, Attack { .. }) {
                    o.attack_info
                        .get(i)
                        .and_then(|t| t.scaled_damage)
                        .unwrap_or(m.damage)
                } else {
                    m.damage
                } as i32;
                use Effect::*;
                let d = match m.effect {
                    HandFuel(n) => fuel * n as i32,
                    BoardFuel(n) => field_fuel * n as i32,
                    BenchScale(n) => (p.field.len() as i32 - 1) * n as i32,
                    HandPower => hand * 10,
                    Storm => base + 50 * (6 - q.prize_count as i32),
                    NeedsStadium if o.stadium.is_none() => 0,
                    Tail => p.field[0].damage as i32 * 2,
                    Snipe => 100,
                    EnergySnipe(n) => p.field[0].energy.len() as i32 * n as i32,
                    EnergyField => {
                        60 * (field_fuel
                            + q.field.iter().map(|v| v.energy.len() as i32).sum::<i32>())
                    }
                    EnergyBoth => {
                        base + 30 * (p.field[0].energy.len() + q.field[0].energy.len()) as i32
                    }
                    _ => base,
                };
                let hit = if matches!(
                    m.effect,
                    HandFuel(_) | BoardFuel(_) | Snipe | EnergySnipe(_) | Tail
                ) {
                    d
                } else {
                    d * (1 + i32::from(vs.weakness == Some(s.element)))
                };
                if hit >= hp(1 - a, 0) && (prizes(0) >= p.prize_count as i32 || q.field.len() == 1)
                {
                    return 160;
                }
                let utility = match m.effect {
                    Redraw(_) if hand >= 6 || deck <= 7 => -40,
                    Redraw(_) | Recruit | BenchSearch(_) | EnergyPair | HandCharge => 10,
                    Spread | ItemLock | Wave | Shadow => 9,
                    Draw(_) if deck <= 2 => -40,
                    Draw(_) => 4,
                    _ => 0,
                };
                28 + hit.min(320) / 19 + utility + if hit >= hp(1 - a, 0) { 7 } else { 0 }
            }
            Machine => match p.active_tools.first().copied().flatten() {
                Some(Tool::CoreMemory) => 44,
                Some(Tool::Evolution | Tool::Turbo) => 27,
                Some(Tool::Devolution) => {
                    if q.field.iter().any(|u| {
                        u.stack.len() > 1
                            && cards[u.stack[u.stack.len() - 2]].stats().hp <= u.damage
                    }) {
                        40
                    } else {
                        8
                    }
                }
                _ => 16,
            },
        }
    };
    let mut out: Vec<f32> = o.actions.iter().map(|act| score(act) as f32).collect();
    let best = out.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    for x in &mut out {
        *x = (8. + (*x - best) / 3.).max(-8.);
    }
    out
}
