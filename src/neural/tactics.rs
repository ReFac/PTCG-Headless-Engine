//! Deck-conditioned playout adjustments. The rival's registered list and
//! hidden zones are deliberately unavailable to these rules.
use super::{playout, DeckPlan};
use crate::{
    cards::{Card, Effect, Element, Kind, Trainer as T},
    game::{
        items::{Item, Selection},
        Observation, Pending,
    },
    mechanics::{Power as P, Tool},
    Action,
};

pub(super) fn scores(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan) -> Vec<f32> {
    let mut out = playout::scores(cards, o);
    if out.len() < 2 {
        return out;
    }
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    let hp = |slot: usize| o.max_hp[1 - o.actor][slot].saturating_sub(q.field[slot].damage);
    let late = p.deck_count < 6;
    let priority = |slot: usize| plan.priority(p.field[slot].top());
    let in_play = |id: usize| p.field.iter().any(|u| u.top() == id);
    let fuel = p.active_powers.contains(&Some(P::Coin));
    let has_candy = o
        .hand
        .iter()
        .any(|&id| matches!(cards[id].kind, Kind::Trainer(T::Candy)));
    let wants_candy = || {
        o.hand
            .iter()
            .any(|&id| matches!(&cards[id].kind,Kind::Pokemon(s) if s.stage2))
    };
    let evolution =
        |from: Option<&String>| p.field.iter().any(|u| Some(&cards[u.top()].name) == from);
    // Prefer a live evolution, then the first copy of a starter.
    // An evolution in hand also raises the cost of discarding its enablers.
    let choice = |id: usize| -> f32 {
        let c = &cards[id];
        match &c.kind {
            Kind::Pokemon(s) => {
                let value = plan.priority(id);
                let live = evolution(s.evolves_from.as_ref()) || s.stage2 && has_candy;
                let bonus = match s.power {
                    Some(P::Marnie | P::Infernal | P::Frost) if live => 10.,
                    Some(P::Jewels)
                        if live && p.field.iter().any(|u| cards[u.top()].stats().tera) =>
                    {
                        10.
                    }
                    Some(P::MoveDamage) if !in_play(id) => 6.,
                    Some(P::Coin | P::Recon) if live => 6.,
                    Some(P::DrawKo | P::Restart) if !in_play(id) && !late => 4.,
                    _ => 0.,
                };
                bonus
                    + value
                        * if live {
                            8.
                        } else if c.basic() && !in_play(id) {
                            11.
                        } else {
                            3.
                        }
            }
            Kind::Trainer(t) => match t {
                T::Candy if !has_candy && wants_candy() => 12.,
                T::Lillie | T::Research | T::Iono if !o.supported && !late && o.hand.len() < 5 => {
                    8.
                }
                T::Extra(Item::Retrieval) | T::Vessel if fuel => 6.,
                _ => 0.,
            },
            Kind::Energy(_) if fuel => 4.,
            _ => 0.,
        }
    };
    let keep = |id: usize| match &cards[id].kind {
        Kind::Pokemon(s) if evolution(s.evolves_from.as_ref()) || s.stage2 && has_candy => 6.,
        Kind::Trainer(T::Candy) if wants_candy() => 5.,
        Kind::Trainer(T::Extra(Item::Retrieval)) if fuel => 5.,
        Kind::Energy(_) if fuel => 3.,
        _ => 0.,
    };
    let mut best = f32::NEG_INFINITY;
    for (act, x) in o.actions.iter().zip(&mut out) {
        use Action::*;
        let adjust = match *act {
            Place { hand } => {
                let id = o.hand[hand];
                let s = cards[id].stats();
                if p.field.is_empty() && s.attacks.iter().any(|m| m.effect == Effect::ItemLock) {
                    14.
                } else if p.field.is_empty()
                    && s.attacks.iter().any(|m| {
                        matches!(
                            m.effect,
                            Effect::BenchSearch(_) | Effect::Recruit | Effect::EnergyPair
                        )
                    })
                {
                    6.
                } else {
                    5. * plan.priority(id)
                }
            }
            Promote { slot } => 5. * priority(slot),
            Evolve { hand, slot } => {
                let id = o.hand[hand];
                let s = cards[id].stats();
                // Waiting allows a Tera to enter or Recon to resolve first.
                if s.power == Some(P::Jewels)
                    && !p.field.iter().any(|u| cards[u.top()].stats().tera)
                {
                    -12.
                } else if p.active_powers[slot] == Some(P::Recon) && !p.field[slot].used && !late {
                    -10.
                } else {
                    3. * plan.priority(id)
                }
            }
            Pick { card } => choice(card),
            Ultra {
                discard: [i, j], ..
            } => -keep(o.hand[i]) - keep(o.hand[j]),
            Attach { hand, slot } => {
                let u = &p.field[slot];
                let s = cards[u.top()].stats();
                let focus = priority(slot);
                let id = o.hand[hand];
                // Seed the next attacker, preferring missing typed costs.
                // The original forecast handles wildcards and immediate damage.
                let mut v = focus * if u.energy.is_empty() { 7. } else { 3. };
                if let Kind::Energy(e) = cards[id].kind {
                    let paid = u
                        .energy
                        .iter()
                        .filter(|&&k| matches!(cards[k].kind, Kind::Energy(t) if t==e))
                        .count();
                    if s.attacks
                        .iter()
                        .any(|m| m.cost.iter().filter(|&&t| t == e).count() > paid)
                    {
                        v += 4. * focus;
                    }
                    if e == Element::Darkness && s.power == Some(P::MoveDamage) && paid == 0 {
                        v += 9.
                    }
                }
                v
            }
            Power { slot, .. } => match p.active_powers[slot] {
                Some(P::Recon | P::Coin) if p.deck_count > 7 => 6.,
                _ => 0.,
            },
            Resolve { slot, index } => match o.pending {
                Some(Pending::Recon | Pending::Attract | Pending::Item(Selection::Pokegear)) => {
                    o.visible_top.get(index).map_or(0., |&id| choice(id))
                }
                Some(
                    Pending::MachineEvo(_)
                    | Pending::Item(
                        Selection::Trolley(_) | Selection::Codebreaking { .. } | Selection::Orb,
                    ),
                ) => choice(index),
                Some(
                    Pending::Pump(..)
                    | Pending::FirePump(..)
                    | Pending::Turbo(_)
                    | Pending::Generator(_),
                ) => priority(slot) * 5.,
                Some(Pending::Spread(n)) => {
                    let left = hp(slot);
                    if left == 0 {
                        -14.
                    } else if left <= n as u16 * 10 {
                        12.
                    } else if q.field[slot].damage > 0 {
                        3.
                    } else {
                        0.
                    }
                }
                _ => 0.,
            },
            Machine
                if matches!(
                    p.active_tools.first(),
                    Some(Some(Tool::Evolution | Tool::Turbo))
                ) =>
            {
                7.
            }
            _ => 0.,
        };
        *x += adjust;
        best = best.max(*x);
    }
    // Preserve the original logit range for the learned policy.
    for x in &mut out {
        *x = (*x - best + 8.).max(-8.);
    }
    out
}
