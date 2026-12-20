//! Compare an attack available now with the attacks a pivot or a single
//! energy can unlock. These estimates only guide playouts. The rules engine
//! still pays costs, executes attacks and determines the outcome.
use super::super::{features, DeckPlan};
use crate::{
    cards::{Card, Condition, Effect, Kind, Trainer},
    game::{Observation, Phase},
    links::Link,
    mechanics::Power,
    special, Action,
};

#[derive(Clone, Copy)]
enum Supply {
    Current,
    Attach(usize),
    Bench(usize),
    Move(usize),
}

// Scale ordinary damage to 0..1. A KO gets credit for the prizes it can
// actually take, and for removing a developed attacker.
fn pressure(
    cards: &[Card],
    o: &Observation<'_>,
    slot: usize,
    target: usize,
    supply: Supply,
    dynamic: bool,
) -> f32 {
    let us = &o.boards[o.actor];
    let them = &o.boards[1 - o.actor];
    let u = &us.field[slot];
    let v = &them.field[target];
    let from = cards[u.top()].stats();
    let to = cards[v.top()].stats();
    let hp = o.max_hp[1 - o.actor][target].saturating_sub(v.damage);
    if hp == 0
        || o.turn < 2
        || (slot == 0
            && (u.status.no_attack_until >= o.turn
                || matches!(
                    u.status.special,
                    Some(Condition::Asleep | Condition::Paralyzed)
                )))
    {
        return 0.;
    }
    let blocked = v.status.shield_until >= o.turn
        || v.status.damage_shield_until >= o.turn
        || match them.active_powers[target] {
            Some(Power::Link(Link::PreventEx)) => from.prizes > 1,
            Some(Power::Guard) => us.active_powers[slot].is_some(),
            _ => false,
        };
    let mut added = [0; 61];
    let extra = match supply {
        // Energy attached elsewhere can increase damage, but cannot
        // pay the Active Pokémon's attack cost or unlock a blocked attack.
        Supply::Current | Supply::Bench(_) => None,
        Supply::Move(id) | Supply::Attach(id) => Some(id),
    };
    let paid = match extra {
        None => &u.energy[..],
        Some(id) => {
            let n = u.energy.len();
            added[..n].copy_from_slice(&u.energy);
            added[n] = id;
            &added[..=n]
        }
    };
    let h = features::holder(cards, o, o.actor, u);
    let mut best = 0f32;
    for (i, atk) in from.attacks.iter().enumerate() {
        let q = o.attack_info.get(i).filter(|_| slot == 0);
        let need = q.map_or(atk.cost.as_slice(), |q| q.cost.as_slice());
        if (blocked && atk.effect != Effect::Pierce)
            || special::missing_for(cards, paid, need, h) > q.map_or(0, |q| q.any_discount)
        {
            continue;
        }
        if slot == 0
            && extra.is_none()
            && !o
                .actions
                .iter()
                .any(|a| matches!(a, Action::Attack{attack,..} if *attack == i))
        {
            continue;
        }
        let base = q.and_then(|q| q.scaled_damage).unwrap_or(atk.damage) as f32;
        let estimate = if dynamic {
            match supply {
                Supply::Move(id) => super::damage::estimate_move(cards, o, slot, target, i, id),
                Supply::Bench(id) if super::damage::shared_fuel(atk.effect) => {
                    super::damage::estimate(cards, o, slot, target, i, Some(id))
                }
                _ => super::damage::estimate(cards, o, slot, target, i, extra),
            }
        } else {
            None
        };
        let mut dmg = estimate.map(f32::from).unwrap_or_else(|| match atk.effect {
            Effect::Storm => base + 50. * 6usize.saturating_sub(them.prize_count) as f32,
            Effect::EnergyBoth => base + 30. * (paid.len() + v.energy.len()) as f32,
            Effect::EnergyFoe => base + 20. * v.energy.len() as f32,
            Effect::BenchScale(n) => n as f32 * (us.field.len() - 1) as f32,
            Effect::NeedsStadium if o.stadium.is_none() => 0.,
            Effect::CoinRequired => base / 2.,
            _ => base,
        });
        if to.weakness == Some(from.element) && v.status.no_weakness_until < o.turn {
            dmg *= 2.;
        } else if to.resistance == Some(from.element) && atk.effect != Effect::IgnoreResistance {
            dmg = (dmg - to.resistance_amount as f32).max(0.);
        }
        let mut value = dmg.min(hp as f32) / 230.;
        if dmg >= hp as f32 {
            value += to.prizes.min(us.prize_count) as f32 + 0.2 * v.energy.len().min(3) as f32;
        }
        if atk.effect == Effect::Spread && them.field.len() > 1 {
            value += 0.4;
        }
        if atk.effect == Effect::ItemLock && o.turn < 5 {
            value += 0.5;
        }
        best = best.max(value);
    }
    best
}

pub(super) fn choose(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    scores: &mut [f32],
    dynamic: bool,
    field_aware: bool,
) {
    if o.phase != Phase::Main || o.actions.len() < 2 || o.boards.iter().any(|p| p.field.is_empty())
    {
        return;
    }
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    let assess = |slot, target, supply| pressure(cards, o, slot, target, supply, dynamic);
    let current = assess(0, 0, Supply::Current);
    let shared = field_aware
        && dynamic
        && cards[p.field[0].top()]
            .stats()
            .attacks
            .iter()
            .any(|m| super::damage::shared_fuel(m.effect));
    let now = current.min(2.);
    let peak = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let hand = o.hand.len();
    let mut attach = false;
    let get_trainer = |h: usize| match cards[o.hand[h]].kind {
        Kind::Trainer(t) => Some(t),
        _ => None,
    };
    for (a, s) in o.actions.iter().zip(scores.iter_mut()) {
        let change = match *a {
            Action::Attach { hand, slot } => {
                let future = assess(slot, 0, Supply::Attach(o.hand[hand]));
                let before = if slot == 0 {
                    current
                } else {
                    assess(slot, 0, Supply::Current)
                };
                let active_gain = if shared && slot != 0 {
                    assess(0, 0, Supply::Bench(o.hand[hand])) - current
                } else {
                    0.
                };
                let gain = (future - before).max(0.).max(active_gain);
                if active_gain <= -0.4 {
                    // Preserve a knockout that needs the Energy in hand.
                    -3. * (-active_gain).min(2.)
                } else if gain >= 0.4 {
                    attach = true;
                    if slot == 0 || active_gain >= 0.4 || p.retreat_cost == Some(0) {
                        *s = s.max(peak - 3.);
                    }
                    3. * gain.min(2.) + 2. * plan.priority(p.field[slot].top())
                } else if slot == 0 && current > 0.65 && gain == 0. {
                    -6.
                } else {
                    0.
                }
            }
            Action::Play {
                hand,
                source,
                target,
                energy,
            } if get_trainer(hand) == Some(Trainer::EnergySwitch) => {
                let supplied = p.field[source].energy[energy];
                let gain = assess(target, 0, Supply::Move(supplied)) - current;
                if target == 0 && gain >= 0.4 {
                    *s = s.max(peak - 2.);
                    3. * gain.min(2.)
                } else {
                    -8.
                }
            }
            Action::Play {
                hand,
                source,
                target,
                ..
            } if matches!(
                get_trainer(hand),
                Some(Trainer::Boss | Trainer::CounterCatcher | Trainer::Prime)
            ) =>
            {
                let gain = assess(source, target, Supply::Current) - current;
                if gain > 0.8 {
                    *s = s.max(peak - 4.);
                    3. * gain.min(2.)
                } else if gain <= 0. {
                    -8.
                } else {
                    0.
                }
            }
            Action::Retreat { slot, .. } => {
                let gain = assess(slot, 0, Supply::Current) - current;
                if gain > 0.7 {
                    *s = s.max(peak - 4.);
                    3. * gain.min(2.)
                } else if gain <= 0. {
                    -6.
                } else {
                    0.
                }
            }
            Action::Ultra { .. } if current > 0.6 && hand <= 4 && p.field.len() > 1 => -9.,
            Action::End if current > 0. => -10.,
            _ => 0.,
        };
        *s += change;
    }
    for (a, s) in o.actions.iter().zip(scores) {
        let Action::Play { hand: i, .. } = *a else {
            continue;
        };
        let (draw, opponent) = match get_trainer(i) {
            Some(Trainer::Lillie) => (if p.prize_count == 6 { 8 } else { 6 }, q.hand_count),
            Some(Trainer::Iono) => (p.prize_count, q.prize_count),
            Some(Trainer::Judge) => (4, 4),
            Some(Trainer::Research) => (7, q.hand_count),
            Some(Trainer::Carmine) => (5, q.hand_count),
            _ => continue,
        };
        // Make the guaranteed attachment before shuffling it away. A
        // disruptive draw is worth more when it denies several enemy cards.
        let net = draw as f32 + 1. - hand as f32 + 0.7 * (q.hand_count as f32 - opponent as f32);
        if attach || net <= 0. && (now >= 0.6 || hand >= 6) {
            *s -= 10.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::tests::catalog, Deck, Game};

    fn id(card: &str) -> usize {
        catalog().cards.iter().position(|c| c.id == card).unwrap()
    }

    fn setup() -> Game<'static> {
        let deck: Deck = [("sv6-128".to_owned(), 4), ("sve-5".to_owned(), 56)].into();
        let mut g = Game::new(catalog(), [&deck; 2], 9133, 1024).unwrap();
        while g.turn() == 0 {
            let i = g
                .legal()
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(i).unwrap();
        }
        g
    }

    #[test]
    fn attach_for_phantom_dive_before_reshuffling_the_held_fire_energy() {
        let g = setup();
        let mut o = g.observe();
        o.phase = Phase::Main;
        o.turn = 3;
        o.attack_info.clear();
        let mut units = o.boards[o.actor].field.to_vec();
        units[0].stack.extend([id("sv6-129"), id("sv6-130")]);
        units[0].energy = vec![id("sve-5")];
        o.boards[o.actor].field = &units;
        let mut opponent = o.boards[1 - o.actor].field.to_vec();
        opponent[0].stack.push(id("sv6-129"));
        o.max_hp[1 - o.actor][0] = catalog().cards[id("sv6-129")].stats().hp;
        o.boards[1 - o.actor].field = &opponent;
        let hand = [id("sve-2"), id("sve-5"), id("me1-119")];
        o.hand = &hand;
        o.actions = vec![
            Action::Attach { hand: 0, slot: 0 },
            Action::Attach { hand: 1, slot: 0 },
            Action::Play {
                hand: 2,
                source: 0,
                target: 0,
                energy: 0,
            },
            Action::Attack {
                attack: 0,
                discard: vec![],
            },
        ];
        let mut scores = [-8., -8., 8., 4.];
        choose(
            &catalog().cards,
            &o,
            &DeckPlan::for_actor(&g),
            &mut scores,
            true,
            false,
        );
        assert!(scores[1..].iter().all(|&s| scores[0] > s));
        let mut opponent = o.boards[1 - o.actor].field.to_vec();
        opponent[0].status.shield_until = o.turn;
        o.boards[1 - o.actor].field = &opponent;
        assert_eq!(
            pressure(&catalog().cards, &o, 0, 0, Supply::Attach(hand[0]), true),
            0.
        );
    }

    #[test]
    fn bench_attachment_can_make_or_break_an_active_knockout_but_never_pay_its_cost() {
        let catalog = crate::game::tests::zh_catalog();
        let cards = &catalog.cards;
        let id = |key: &str| {
            cards
                .iter()
                .position(|c| c.id == key || c.name == key)
                .unwrap()
        };
        let deck: Deck =
            serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(catalog, [&deck; 2], 57, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let plan = DeckPlan::for_actor(&g);
        let (gold, bolt) = (id("cn-f6e2ca2ea245db46"), id("cn-69d944837089b91f"));
        let grass = id("基本草能量");
        let lightning = id("基本雷能量");
        let fighting = id("基本斗能量");
        let steel = id("基本钢能量");
        let hand = [fighting, grass, grass, id("薄雾能量")];
        for (attacker, attack, energy, hp, expected) in [
            // 210 -> 280 from the fourth Basic Energy on the field.
            (bolt, 1, vec![lightning, fighting], 240, 1.),
            // 150 -> 100 when one of three Basic Energy leaves the hand.
            (gold, 0, vec![steel], 140, -1.),
            // A Bench attachment cannot pay a missing Fighting cost.
            (bolt, 1, vec![lightning], 180, 0.),
        ] {
            let mut o = g.observe();
            o.turn = 3;
            o.phase = Phase::Main;
            o.hand = &hand;
            o.attack_info.clear();
            let a = o.actor;
            let mut ours = vec![o.boards[a].field[0].clone(); 2];
            ours[0].stack = vec![attacker];
            ours[0].energy = energy;
            ours[1].stack = vec![bolt];
            ours[1].energy = vec![grass];
            o.boards[a].field = &ours;
            o.boards[a].active_powers = vec![None; 2];
            o.boards[a].retreat_cost = Some(2);
            let mut foe = o.boards[1 - a].field.to_vec();
            foe[0].stack = vec![bolt];
            o.boards[1 - a].field = &foe;
            o.boards[1 - a].active_powers[0] = None;
            o.max_hp[1 - a][0] = hp;
            o.actions = vec![
                Action::Attach { hand: 0, slot: 1 },
                Action::Attach { hand: 3, slot: 1 },
            ];
            if expected != 0. {
                o.actions.push(Action::Attack {
                    attack,
                    discard: vec![],
                });
            }
            let mut scores = vec![0.; o.actions.len()];
            choose(cards, &o, &plan, &mut scores, true, false);
            assert_eq!(scores[0], 0.);
            choose(cards, &o, &plan, &mut scores, true, true);
            assert_eq!(scores[1], 0., "Special Energy is not Basic fuel");
            if expected == 0. {
                assert_eq!(scores[0], 0.);
            } else {
                assert!(scores[0] * expected > 0., "{scores:?}");
            }
        }
    }

    #[test]
    fn judge_can_disrupt_a_large_opposing_hand_even_without_personal_draw_gain() {
        let g = setup();
        let mut o = g.observe();
        o.phase = Phase::Main;
        o.turn = 3;
        let hand = [id("me3-76"); 6];
        o.hand = &hand;
        o.actions = vec![
            Action::Play {
                hand: 0,
                source: 0,
                target: 0,
                energy: 0,
            },
            Action::End,
        ];
        let plan = DeckPlan::for_actor(&g);
        for (count, expected) in [(2, -10.), (9, 0.)] {
            o.boards[1 - o.actor].hand_count = count;
            let mut scores = [0.; 2];
            choose(&catalog().cards, &o, &plan, &mut scores, true, false);
            assert_eq!(scores[0], expected);
        }
    }
}
