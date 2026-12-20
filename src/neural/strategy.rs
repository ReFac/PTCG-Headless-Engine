//! Extra sequencing for open-list rollouts. Only use the acting seat's
//! observation and registered deck. Never guess a card from an action index.
use super::{features, tactics, DeckPlan};
use crate::{
    cards::{Card, Effect, Element, Kind, Trainer as T},
    game::{
        items::{
            program::{Instruction as I, Stage},
            Item, Selection,
        },
        Observation, Pending, Phase,
    },
    links::Link as L,
    mechanics::Power as P,
    special, Action,
};

pub(super) fn scores(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan) -> Vec<f32> {
    let mut out = tactics::scores(cards, o, plan);
    tune(cards, o, plan, &mut out, false);
    out
}

pub(super) fn adjust(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan, out: &mut [f32]) {
    tune(cards, o, plan, out, true);
}

fn tune(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan, out: &mut [f32], root: bool) {
    if out.len() < 2 {
        return;
    }
    let a = o.actor;
    let p = &o.boards[a];
    let q = &o.boards[1 - a];
    let held = |id| o.hand.contains(&id);
    let kind = |i: usize| &cards[o.hand[i]].kind;
    let on_field = |id| p.field.iter().any(|u| u.top() == id);
    let lives = |name: &String| p.field.iter().any(|u| cards[u.top()].name == *name);
    let hand_shadow = |id| o.hand.iter().filter(|&&x| x == id).count() > 1;
    let has_candy = o
        .hand
        .iter()
        .any(|&k| matches!(cards[k].kind, Kind::Trainer(T::Candy)));
    let next = |id: usize| {
        plan.ids()
            .iter()
            .copied()
            .filter(|&k| {
                matches!(&cards[k].kind, Kind::Pokemon(s)
                    if s.evolves_from.as_ref() == Some(&cards[id].name))
            })
            .max_by(|&x, &y| plan.priority(x).total_cmp(&plan.priority(y)))
    };
    let draw = |t: T| matches!(t, T::Lillie | T::Iono | T::Judge | T::Research | T::Carmine);
    let has_draw = o
        .hand
        .iter()
        .any(|&id| matches!(cards[id].kind,Kind::Trainer(t) if draw(t)));
    let late = p.deck_count < 7;
    let value = |id: usize| -> f32 {
        let c = &cards[id];
        match &c.kind {
            Kind::Pokemon(s) => {
                let live = s.evolves_from.as_ref().is_some_and(lives);
                let copy = on_field(id) || held(id);
                if live {
                    return if held(id) {
                        -6.
                    } else if s.prizes > 1 || s.power == Some(P::Link(L::PreventEx)) {
                        9.
                    } else {
                        4.
                    };
                }
                if !c.basic() {
                    return if s.stage2 && has_candy && !held(id) {
                        4.
                    } else {
                        -4.
                    };
                }
                if copy {
                    return -4.;
                }
                if let Some(k) = next(id) {
                    return 4. + if held(k) { 5. } else { 2. * plan.priority(k) };
                }
                match s.power {
                    Some(P::Link(L::LastDitchCatch)) if !o.supported && !has_draw => 8.,
                    Some(P::Restart | P::DrawKo) if late || p.field.len() < 2 => -8.,
                    Some(P::Link(L::RunErrand)) if p.field.len() < 3 => 6.,
                    _ if s.attacks.iter().any(|m| m.effect == Effect::ItemLock) && o.turn <= 2 => {
                        6.
                    }
                    _ => 0.,
                }
            }
            Kind::Trainer(t) if t.supporter() && (o.supported || held(id)) => -4.,
            Kind::Trainer(t) if draw(*t) && !late && !has_draw && o.hand.len() < 6 => 7.,
            Kind::Trainer(T::Extra(Item::Crispin)) if !o.attached && !o.supported => 7.,
            Kind::Trainer(T::Boss | T::CounterCatcher)
                if q.field.len() > 1 && p.prize_count <= 2 =>
            {
                7.
            }
            Kind::Trainer(T::Poffin) if p.field.len() <= 2 && o.turn < 4 => 6.,
            Kind::Trainer(T::PokePad | T::UltraBall) if p.field.len() < p.field_limit => 3.,
            Kind::Energy(e) => {
                if let Some(u) = p.field.first() {
                    let paid = u
                        .energy
                        .iter()
                        .chain(o.hand)
                        .filter(|&&i| matches!(cards[i].kind,Kind::Energy(t) if t==*e))
                        .count();
                    if cards[u.top()]
                        .stats()
                        .attacks
                        .iter()
                        .any(|m| m.cost.iter().filter(|&&t| t == *e).count() > paid)
                    {
                        return 6.;
                    }
                }
                if *e == Element::Darkness && p.active_powers.contains(&Some(P::MoveDamage)) {
                    4.
                } else {
                    0.
                }
            }
            _ => 0.,
        }
    };
    let expense = |id: usize| -> f32 {
        if hand_shadow(id) {
            return -1.;
        }
        match &cards[id].kind {
            Kind::Pokemon(s) if s.evolves_from.as_ref().is_some_and(lives) => 4.,
            Kind::Energy(_) if !o.attached => 3.,
            Kind::Trainer(t) if draw(*t) && !o.supported && !late => 4.,
            Kind::Trainer(T::Candy)
                if o.hand
                    .iter()
                    .any(|&id| matches!(&cards[id].kind,Kind::Pokemon(s) if s.stage2)) =>
            {
                4.
            }
            Kind::Trainer(T::Boss) if p.prize_count <= 2 => 3.,
            _ => 0.,
        }
    };
    let attach = |slot: usize, id: usize| {
        let u = &p.field[slot];
        let c = &cards[u.top()];
        let holder = features::holder(cards, o, a, u);
        let useful = c.stats().attacks.iter().enumerate().any(|(j, m)| {
            let cost = if slot == 0 {
                o.attack_info.get(j).map_or(&m.cost, |q| &q.cost)
            } else {
                &m.cost
            };
            let n = special::missing_for(cards, &u.energy, cost, holder);
            if n == 0 {
                return false;
            }
            let mut energy = [0; 61];
            let k = u.energy.len();
            energy[..k].copy_from_slice(&u.energy);
            energy[k] = id;
            special::missing_for(cards, &energy[..=k], cost, holder) < n
        });
        if c.stats().power == Some(P::MoveDamage)
            && u.energy.is_empty()
            && matches!(cards[id].kind, Kind::Energy(Element::Darkness))
        {
            return 6.;
        }
        if useful {
            match c.stats().power {
                Some(P::DrawKo | P::Skyline | P::Restart | P::Link(L::LastDitchCatch)) => -4.,
                Some(P::Recon | P::Coin | P::Link(L::Trade | L::PreventEx)) => 5.,
                _ if c.stats().prizes > 1 => 3.,
                _ => 0.,
            }
        } else if !u.energy.is_empty() {
            -4.
        } else {
            0.
        }
    };
    for (act, x) in o.actions.iter().zip(out) {
        if *x < -90. {
            continue;
        }
        use Action::*;
        let delta = match *act {
            Place { hand } => {
                let id = o.hand[hand];
                let s = cards[id].stats();
                let can_wait = !p.field.is_empty() && o.phase == Phase::Setup;
                match s.power {
                    Some(P::Link(L::LastDitchCatch) | P::Fan | P::Squawk | P::Hawk) if can_wait => {
                        -22.
                    }
                    Some(P::DrawKo | P::Restart) if can_wait && p.field.len() >= 2 => -20.,
                    Some(P::Link(L::LastDitchCatch)) if o.supported || has_draw => -7.,
                    Some(P::DrawKo) if p.field.len() >= 2 && p.last_ko == 0 => -5.,
                    Some(P::Link(L::RunErrand)) if p.field.is_empty() => 9.,
                    _ if s.attacks.iter().any(|m| m.effect == Effect::ItemLock)
                        && p.field.is_empty() =>
                    {
                        8.
                    }
                    _ if s.printed_basic
                        && p.field.len() >= 2
                        && on_field(id)
                        && s.has_rule_box =>
                    {
                        -4.
                    }
                    _ => 0.,
                }
            }
            Pick { card } => value(card),
            Resolve { slot, index } => match o.pending {
                Some(Pending::Recon | Pending::Attract | Pending::Item(Selection::Pokegear)) => {
                    o.visible_top.get(index).map_or(0., |&id| value(id))
                }
                Some(Pending::Item(
                    Selection::CrispinHand
                    | Selection::Codebreaking { .. }
                    | Selection::Orb
                    | Selection::Trolley(_)
                    | Selection::Program(Stage::Find(..)),
                )) if o.searchable.contains(&index) => value(index),
                Some(
                    Pending::Item(Selection::CrispinAttach(_))
                    | Pending::Turbo(_)
                    | Pending::Pump(..)
                    | Pending::FirePump(..),
                ) => attach(slot, index),
                _ => 0.,
            },
            Power {
                slot,
                index,
                target,
                ..
            } => match p.active_powers[slot] {
                Some(P::Link(L::Trade | L::Materials)) => {
                    if late {
                        -16.
                    } else {
                        4. - expense(o.hand[index])
                    }
                }
                Some(P::Link(L::RunErrand)) => {
                    if late {
                        -13.
                    } else {
                        7.
                    }
                }
                Some(P::Link(L::RipeningCharge)) => attach(target, o.hand[index]) + 3.,
                Some(P::Recon | P::DrawKo | P::Coin) if !late => 3.,
                _ => 0.,
            },
            Ultra {
                discard: [i, j], ..
            } => -expense(o.hand[i]) - expense(o.hand[j]),
            Attach { hand, slot } => attach(slot, o.hand[hand]),
            Play { hand, .. } => match kind(hand) {
                Kind::Trainer(T::Extra(Item::Crispin)) if !o.attached => 5.,
                Kind::Trainer(T::Extra(Item::Program(I::RedCard))) if q.hand_count < 4 => -14.,
                Kind::Trainer(T::Extra(Item::Program(I::Stamp)))
                    if q.hand_count < 3 && o.hand.len() >= 5 =>
                {
                    -12.
                }
                Kind::Trainer(T::Judge | T::Iono) if o.hand.len() >= 6 && q.hand_count <= 3 => -7.,
                Kind::Trainer(T::Lillie | T::Research) if !late && o.hand.len() <= 3 => 5.,
                _ => 0.,
            },
            End if o
                .actions
                .iter()
                .any(|a| matches!(a, Attack { .. } | Borrow { .. } | Copy { .. })) =>
            {
                -5.
            }
            _ => 0.,
        };
        *x += delta * if root { 0.58 } else { 1. };
    }
}
