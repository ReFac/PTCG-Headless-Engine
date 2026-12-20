//! Open-list card tokens. A distinct card has one inventory row with counts
//! in both decks and visible zones. Each combatant also gets a separate row:
//! two identical cards in play can have different HP, attachments and locks.
use crate::{
    cards::{Card, Condition, Element, Kind, Trainer},
    game::{Observation, Unit},
    neural::{features, mentor, tokens::roles, DeckPlan},
    special,
};
use std::collections::BTreeMap;

pub const TOKEN: usize = 96;
const TYPES: [Element; 10] = [
    Element::Grass,
    Element::Fire,
    Element::Water,
    Element::Lightning,
    Element::Psychic,
    Element::Fighting,
    Element::Darkness,
    Element::Metal,
    Element::Dragon,
    Element::Colorless,
];

// The low 16 signs match the action features. Magnitudes carry the upper
// bits. Exact action-to-card links use identity equality, never this hash.
fn describe(x: &mut [f32], cards: &[Card], id: usize, field: &[Unit]) {
    let card = &cards[id];
    let key = mentor::signature(card);
    for (i, v) in x[..16].iter_mut().enumerate() {
        let amplitude = if key & (1 << (16 + i)) == 0 {
            0.25
        } else {
            0.5
        };
        *v = if key & (1 << i) == 0 {
            amplitude
        } else {
            -amplitude
        };
    }
    let role = roles(cards, id, field);
    for (i, v) in x[16..48].iter_mut().enumerate() {
        *v = f32::from(role & (1 << i) != 0);
    }
    if !matches!(
        card.kind,
        Kind::Pokemon(_) | Kind::Trainer(Trainer::Relic(_))
    ) {
        return;
    }
    let s = card.stats();
    if let Some(e) = s.weakness {
        x[48 + e as usize] = 1.;
    }
    if let Some(e) = s.resistance {
        x[48 + e as usize] = -1.;
    }
    // Largest printed requirement per type across attacks. The actual cost
    // and whether a payment is legal are still determined by the engine.
    for attack in &s.attacks {
        let mut cost = [0u8; 10];
        for &e in &attack.cost {
            cost[e as usize] += 1;
        }
        for (v, n) in x[58..68].iter_mut().zip(cost) {
            *v = v.max(f32::from(n) / 3.);
        }
    }
}

fn combatant(cards: &[Card], o: &Observation<'_>, side: usize, slot: usize) -> Vec<f32> {
    let b = &o.boards[side];
    let u = &b.field[slot];
    let active = slot == 0 && !b.needs_promotion;
    let s = cards[u.top()].stats();
    let mut x = vec![0.; TOKEN];
    describe(&mut x, cards, u.top(), b.field);
    let holder = features::holder(cards, o, side, u);
    for element in TYPES {
        // Colorless measures total units. Flexible Energy can contribute to
        // several type channels without being spent more than once below.
        x[68 + element as usize] =
            special::typed_units(cards, &u.energy, holder, element) as f32 / 4.;
    }
    x[78] = if side == o.actor { 1. } else { -1. };
    x[79] = f32::from(active);
    x[80] = f32::from(o.max_hp[side][slot].saturating_sub(u.damage)) / 300.;
    x[81] = f32::from(u.damage) / 300.;
    x[82] = f32::from(u.status.poisoned);
    x[83] = f32::from(u.status.burned);
    x[84] = f32::from(u.status.special == Some(Condition::Asleep));
    x[85] = f32::from(u.status.special == Some(Condition::Paralyzed));
    x[86] = f32::from(u.status.special == Some(Condition::Confused));
    x[87] = f32::from(o.turn > 0 && u.status.no_retreat_until >= o.turn);
    x[88] = f32::from(o.turn > 0 && u.status.no_attack_until >= o.turn);
    x[89] = f32::from(!u.used && b.active_powers.get(slot).is_some_and(Option::is_some));
    x[90] = (u.tool.iter().count() + u.extra_tools.len()) as f32;
    x[91] = u.stack.len() as f32 / 3.;
    x[92] = s
        .attacks
        .iter()
        .enumerate()
        .map(|(i, a)| {
            if active && side == o.actor {
                if let Some(info) = o.attack_info.get(i) {
                    return info.missing;
                }
            }
            special::missing_for(cards, &u.energy, &a.cost, holder)
        })
        .min()
        .unwrap_or(5)
        .min(5) as f32
        / 5.;
    x[93] = f32::from(u.entered == o.turn);
    x[94] = s.prizes as f32 / 3.;
    x[95] = 1.;
    x
}

pub(super) fn encode_linked(
    cards: &[Card],
    o: &Observation<'_>,
    plans: &[DeckPlan; 2],
) -> (Vec<Vec<f32>>, Vec<usize>) {
    let mut inventory = BTreeMap::new();
    let mut rows = Vec::with_capacity(72);
    let mut ids = Vec::with_capacity(72);
    let mut add = |id, index, amount: f32| {
        inventory.entry(id).or_insert_with(|| vec![0.; TOKEN])[index] += amount;
    };
    let me = o.actor;
    for (k, side) in [me, 1 - me].into_iter().enumerate() {
        let b = &o.boards[side];
        for &id in plans[side].ids() {
            add(id, 68 + k, 0.25);
        }
        for &id in b.discard {
            add(id, 70 + k, 0.25);
        }
        for &(.., id) in &b.face_up_prizes {
            add(id, 72 + k, 1.);
        }
        for (slot, u) in b.field.iter().enumerate() {
            for &id in &u.stack {
                add(id, 74 + k, 0.5);
            }
            for &id in u.energy.iter().chain(&u.tool).chain(&u.extra_tools) {
                add(id, 76 + k, 0.5);
                if slot == 0 && !b.needs_promotion {
                    add(id, 78 + k, 0.5);
                }
            }
            rows.push(combatant(cards, o, side, slot));
            ids.push(u.top());
        }
    }
    for &id in &o.searchable {
        add(id, 82, 0.25);
    }
    for &id in o.hand {
        add(id, 83, 0.5);
    }
    for &id in &o.inspected_hand {
        add(id, 84, 0.5);
    }
    if let Some((owner, id)) = o.stadium {
        for part in [Some(id), o.stadium_partner].into_iter().flatten() {
            add(part, 85, if owner == me { 1. } else { -1. });
        }
    }
    for (id, mut x) in inventory {
        describe(&mut x, cards, id, o.boards[me].field);
        x[86] = plans[me].priority(id);
        x[87] = plans[1 - me].priority(id);
        if let Kind::Pokemon(s) = &cards[id].kind {
            if let Some(from) = &s.evolves_from {
                let base = |i: usize| cards[i].name == *from;
                for (k, side) in [me, 1 - me].into_iter().enumerate() {
                    x[80 + k] = f32::from(o.boards[side].field.iter().any(|u| base(u.top())));
                }
                x[88] = f32::from(o.hand.iter().any(|&i| base(i)));
            }
            x[89] = f32::from(s.hp) / 300.;
            x[90] = f32::from(s.attacks.iter().map(|a| a.damage).max().unwrap_or(0)) / 300.;
            x[91] = s.retreat as f32 / 4.;
            x[92] = f32::from(s.stage2);
            x[93] = f32::from(s.has_rule_box);
            x[94] = s.prizes as f32 / 3.;
        }
        rows.push(x);
        ids.push(id);
    }
    (rows, ids)
}

/// Field instance for each of features::ids' [card, source, target, payment]
/// roles, in the same actor-then-opponent order as encode_linked. Handles
/// explicit slots, attackers, trainer targets, powers and pending resolutions.
/// A borrowed move's donor, payments, hand/discard cards and ambiguous choices
/// retain their card-type links only. Never guess a slot from a card ID.
pub(super) fn slot_links(
    cards: &[Card],
    o: &Observation<'_>,
    action: &crate::Action,
) -> [Option<usize>; 4] {
    use crate::{
        game::{extra::Follow as F, Pending as R},
        links::Link as L,
        mechanics::Power as P,
        Action::*,
    };
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    let own = |slot: usize| p.field.get(slot).map(|_| slot);
    let foe = |slot: usize| q.field.get(slot).map(|_| p.field.len() + slot);
    let n = None;
    match *action {
        Evolve { slot, .. } | Equip { slot, .. } | Attach { slot, .. } => [n, n, own(slot), n],
        Dismiss { slot } | Promote { slot } => [own(slot), n, n, n],
        Retreat { slot, .. } => [own(0), n, own(slot), n],
        Machine => [n, own(0), foe(0), n],
        Attack { .. } => [own(0), own(0), foe(0), n],
        Copy { .. } => [foe(0), own(0), foe(0), n],
        Borrow { slot, .. } => [n, own(slot), foe(0), n],
        Play {
            hand,
            source,
            target,
            ..
        } => {
            use Trainer::*;
            match o.hand.get(hand).map(|&id| &cards[id].kind) {
                Some(Kind::Trainer(Prime)) if source != 0 => [n, own(source), foe(target), n],
                Some(Kind::Trainer(Boss | Catcher | CounterCatcher | Prime | Hammer)) => {
                    [n, n, foe(target), n]
                }
                Some(Kind::Trainer(EnergySwitch)) => [n, own(source), own(target), n],
                Some(Kind::Trainer(Switch | Potion | Nurse | Candy | Turo)) => {
                    [n, n, own(target), n]
                }
                _ => [n; 4],
            }
        }
        Power {
            slot,
            source,
            target,
            index,
            ..
        } => {
            let (src, dst) = match p.active_powers.get(slot).copied().flatten() {
                Some(P::Transfer | P::Link(L::SolarTransfer)) => (own(source), own(target)),
                Some(P::MoveDamage) => (own(source), foe(target)),
                Some(
                    P::Bomb
                    | P::Link(
                        L::MysteriousComet
                        | L::Bouquet
                        | L::Teaser
                        | L::PrimalWing
                        | L::MortalShuriken,
                    ),
                ) => (n, foe(target)),
                Some(P::Link(L::StrangeBehavior | L::RocketBrain)) => (own(index), own(target)),
                Some(P::Link(L::BubbleGathering)) => (own(target), own(slot)),
                Some(P::Link(L::FireOff | L::WashOut)) => (own(target), own(0)),
                // These two target a card in hand or discard, not a combatant.
                Some(P::Link(L::Reconstruction | L::RecoverSmall)) => (n, n),
                _ if features::ids(cards, o, action)[2].is_some() => (n, own(target)),
                _ => (n, n),
            };
            [own(slot), src, dst, n]
        }
        Resolve { slot, index } => match o.pending {
            Some(R::Hawk) => [foe(index), n, foe(slot), n],
            Some(R::Snipe(_) | R::Arc(_) | R::Spread(_) | R::Shadow | R::Follow(F::Wave)) => {
                [n, n, foe(slot), n]
            }
            Some(R::Trim(side)) if side != o.actor => [n, n, foe(slot), n],
            _ if features::ids(cards, o, action)[2].is_some() => [n, n, own(slot), n],
            _ => [n; 4],
        },
        _ => [n; 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{neural::frontier_value::public_plans, Catalog, Deck, Game};
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn duplicate_names_keep_distinct_identities_and_costs() {
        let catalog = Catalog::standard("zh-CN", Default::default()).unwrap();
        let first = catalog.cards.iter().find(|c| {
            matches!(&c.kind, Kind::Pokemon(s) if s.weakness.is_some() && !s.attacks.is_empty())
        }).unwrap();
        let mut second = first.clone();
        second.id.push_str("-variant");
        let Kind::Pokemon(s) = &mut second.kind else {
            unreachable!()
        };
        s.attacks[0].cost = vec![Element::Fire; 3];
        let cards = [first.clone(), second];
        let mut rows = [[0.; TOKEN]; 2];
        for (i, x) in rows.iter_mut().enumerate() {
            describe(x, &cards, i, &[]);
        }
        assert_ne!(rows[0][..16], rows[1][..16]);
        let stats = cards[1].stats();
        assert_eq!(rows[1][38 + stats.element as usize], 1.);
        assert_eq!(rows[1][48 + stats.weakness.unwrap() as usize], 1.);
        assert!(rows[1][58 + Element::Fire as usize] >= 1.);
    }

    #[test]
    fn hidden_world_and_hand_order_do_not_change_inventory() {
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let d: Deck = serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(&c, [&d, &d], 482, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let plans = public_plans(&g);
        let mut o = g.observe();
        let expected = encode_linked(&c.cards, &o, &plans);
        let mut rng = ChaCha8Rng::seed_from_u64(18);
        let alt = g.sample_world(&mut rng).unwrap();
        assert_eq!(
            expected,
            encode_linked(&c.cards, &alt.observe(), &public_plans(&alt))
        );
        let mut hand = o.hand.to_vec();
        hand.reverse();
        o.hand = &hand;
        assert_eq!(expected, encode_linked(&c.cards, &o, &plans));
        let (rows, ids) = expected;
        let n = o.boards.iter().map(|b| b.field.len()).sum::<usize>();
        assert_eq!(rows.len(), n + d.len());
        assert_eq!(rows.len(), ids.len());
        assert!(rows.iter().flatten().all(|v| v.is_finite()));
        for (row, &id) in rows[n..].iter().zip(&ids[n..]) {
            assert_eq!(row[68], row[69]);
            assert_eq!(
                row[68] * 4.,
                plans[0].ids().iter().filter(|&&x| x == id).count() as f32
            );
            assert_eq!(
                row[83] * 2.,
                hand.iter().filter(|&&x| x == id).count() as f32
            );
            assert_eq!(row[84], 0.);
        }
    }

    #[test]
    fn identical_pokemon_keep_individual_attachments_and_conditions() {
        let c = Catalog::standard("en", Default::default()).unwrap();
        let d: Deck = serde_json::from_str(include_str!("../../../decks/en-fire.json")).unwrap();
        let mut g = Game::new(&c, [&d, &d], 482, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let mut o = g.observe();
        let a = o.actor;
        let mut units = vec![o.boards[a].field[0].clone(); 2];
        let fire = c
            .cards
            .iter()
            .position(|c| matches!(c.kind, Kind::Energy(Element::Fire)))
            .unwrap();
        let tool = c
            .cards
            .iter()
            .position(|c| matches!(c.kind, Kind::Tool(_)))
            .unwrap();
        units[1].tool = Some(tool);
        units[1].energy.push(fire);
        units[1].damage = 30;
        units[1].status.poisoned = true;
        o.boards[a].field = &units;
        o.max_hp[a] = vec![120; 2];
        let (rows, ids) = encode_linked(&c.cards, &o, &public_plans(&g));
        assert_eq!(ids[0], ids[1]);
        assert_eq!(&rows[0][..68], &rows[1][..68]);
        assert_eq!(rows[0][79], 1.);
        assert_eq!(rows[1][79], 0.);
        assert_eq!(rows[1][80], 90. / 300.);
        assert_eq!(rows[1][81], 30. / 300.);
        assert_eq!(rows[1][82], 1.);
        assert_eq!(rows[1][90], 1.);
        assert_eq!(rows[1][68 + Element::Fire as usize], 0.25);
        assert_eq!(rows[1][68 + Element::Colorless as usize], 0.25);
        assert_eq!(rows[1][68 + Element::Water as usize], 0.);
        let index = ids.iter().position(|&id| id == tool).unwrap();
        assert_eq!(rows[index][76], 0.5);
        assert_eq!(rows[index][78], 0.);
    }

    #[test]
    fn same_id_bench_targets_link_only_the_selected_instance_in_each_role() {
        use crate::{game::Pending, mechanics::Power, Action};
        let c = Catalog::standard("zh-CN", Default::default()).unwrap();
        let d: Deck = serde_json::from_str(include_str!("../../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(&c, [&d, &d], 482, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let mut o = g.observe();
        let a = o.actor;
        let mut units = vec![o.boards[a].field[0].clone(); 3];
        let find = |f: fn(&Kind) -> bool| c.cards.iter().position(|c| f(&c.kind)).unwrap();
        let hand = [
            find(|k| matches!(k, Kind::Trainer(Trainer::Boss))),
            find(|k| matches!(k, Kind::Energy(Element::Fire))),
            find(|k| matches!(k, Kind::Energy(Element::Water))),
        ];
        units[1].energy.push(hand[1]);
        units[2].energy.push(hand[2]);
        o.hand = &hand;
        o.boards[a].field = &units;
        o.boards[1 - a].field = &units;
        o.boards[a].active_powers = vec![Some(Power::MoveDamage); 3];
        o.max_hp = [vec![120; 3], vec![120; 3]];
        o.pending = Some(Pending::Hawk);
        let (rows, ids) = encode_linked(&c.cards, &o, &public_plans(&g));
        assert!(ids[..6].iter().all(|&id| id == units[0].top()));
        assert_ne!(rows[1], rows[2]);
        let n = None;
        for slot in [1, 2] {
            let own = Some(slot);
            let foe = Some(3 + slot);
            for (action, expected) in [
                (Action::Attach { hand: 1, slot }, [n, n, own, n]),
                (Action::Promote { slot }, [own, n, n, n]),
                (
                    Action::Play {
                        hand: 0,
                        target: slot,
                        source: 0,
                        energy: 0,
                    },
                    [n, n, foe, n],
                ),
                (
                    Action::Power {
                        slot: 0,
                        source: 1,
                        target: slot,
                        index: 0,
                        count: 1,
                    },
                    [Some(0), Some(1), foe, n],
                ),
                (Action::Resolve { slot, index: 1 }, [Some(4), n, foe, n]),
            ] {
                let links = slot_links(&c.cards, &o, &action);
                assert_eq!(links, expected);
                for (link, id) in links.into_iter().zip(features::ids(&c.cards, &o, &action)) {
                    if let Some(row) = link {
                        assert_eq!(Some(ids[row]), id);
                    }
                }
            }
        }
    }
}
