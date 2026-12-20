//! Short endgame continuations involving searches and discard recovery.
//! These are priors only. A search can fail even if the registered list
//! has the right card. Only Game::proven_win can certify a win.
use super::DeckPlan;
use crate::{
    cards::{Card, Effect, Element, Kind, Trainer},
    game::{Observation, Pending, Phase},
    links::Link,
    mechanics::{Power, Tool},
    special::{self, Special},
    Action,
};

fn psychic(card: &Card) -> bool {
    matches!(card.kind, Kind::Energy(Element::Psychic))
}

fn tail(card: &Card) -> bool {
    matches!(&card.kind, Kind::Pokemon(s) if s.attacks.iter().any(|m| m.effect == Effect::Tail))
}

// The retreat cost can supply Psychic Energy for the new active. Outside a
// search use the legal payments, including their distinct discard choices.
fn retreat(
    cards: &[Card],
    o: &Observation<'_>,
    to: Option<usize>,
) -> Option<(usize, Option<usize>)> {
    let p = &o.boards[o.actor];
    let u = p.field.first()?;
    if to == Some(0) {
        return Some((0, None));
    }
    if o.retreated || u.status.no_retreat_until >= o.turn || u.status.special.is_some() {
        return None;
    }
    if o.phase == Phase::Search || to.is_none() && p.field.len() == 1 {
        let cost = p.retreat_cost?;
        let basic = u.energy.iter().filter(|&&id| psychic(&cards[id])).count();
        return (cost <= u.energy.len()).then_some((basic.min(cost), None));
    }
    o.actions
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let Action::Retreat { slot, pay } = a else {
                return None;
            };
            let n = pay
                .iter()
                .filter(|&&k| psychic(&cards[u.energy[k]]))
                .count();
            to.is_none_or(|t| t == *slot).then_some((n, Some(i)))
        })
        .max_by_key(|&(n, _)| n)
}

// Conservative damage threshold for either a direct attack after gusting
// or a snipe in place. Do not count weakness or random protection triggers.
fn threshold(cards: &[Card], o: &Observation<'_>, i: usize, snipe: bool) -> Option<u16> {
    let q = &o.boards[1 - o.actor];
    let u = q.field.get(i)?;
    let s = cards[u.top()].stats();
    let bench = snipe && i > 0;
    let legacy = !q.legacy_used
        && u.energy
            .iter()
            .any(|&id| matches!(cards[id].kind, Kind::Special(Special::Legacy)));
    if s.prizes.saturating_sub(usize::from(legacy)) < o.boards[o.actor].prize_count
        || u.status.shield_until >= o.turn
        || u.status.damage_shield_until >= o.turn
        || q.active_tools.get(i) == Some(&Some(Tool::Survival))
        || bench && (s.tera || s.prizes == 1 && q.active_powers.contains(&Some(Power::Flower)))
        || !snipe
            && matches!(
                q.active_powers.get(i).copied().flatten(),
                Some(Power::Guard | Power::Link(Link::PreventEx))
            )
    {
        return None;
    }
    let mut hp = o.max_hp[1 - o.actor].get(i)?.saturating_sub(u.damage);
    if !bench && s.resistance == Some(Element::Psychic) {
        hp += s.resistance_amount;
    }
    if u.status.reduce_until >= o.turn {
        hp += u.status.reduction;
    }
    if q.active_tools.get(i) == Some(&Some(Tool::Band)) && s.evolves_from.is_some() && !s.stage2 {
        hp += 30;
    }
    Some(hp)
}

fn snipe(cards: &[Card], o: &Observation<'_>, fuel: usize) -> Option<usize> {
    let p = &o.boards[o.actor];
    let (hp, target) = (0..o.boards[1 - o.actor].field.len())
        .filter_map(|i| threshold(cards, o, i, true).map(|hp| (hp, i)))
        .min()?;
    if let Some(Pending::Snipe(d)) = o.pending {
        return o
            .actions
            .iter()
            .position(|a| matches!(a, Action::Resolve { slot, .. } if *slot == target && d >= hp));
    }
    for (slot, u) in p.field.iter().enumerate() {
        let card = &cards[u.top()];
        let Some((attack, m)) = card
            .stats()
            .attacks
            .iter()
            .enumerate()
            .find(|(_, m)| m.effect == Effect::Tail)
        else {
            continue;
        };
        let Some((paid, pivot)) = retreat(cards, o, Some(slot)) else {
            continue;
        };
        let missing =
            special::missing_for(cards, &u.energy, &m.cost, special::Holder::new(card, false));
        let needed = missing.max(usize::from(hp.saturating_sub(u.damage * 2).div_ceil(40)));
        if needed > fuel + paid || u.damage + 20 * needed as u16 >= *o.max_hp[o.actor].get(slot)? {
            continue;
        }
        if slot > 0 {
            return pivot;
        }
        return o.actions.iter().position(|a| match *a {
            Action::Attack { attack: i, .. } => needed == 0 && i == attack,
            Action::Power {
                slot: from,
                target: 0,
                ..
            } => needed > 0 && p.active_powers.get(from) == Some(&Some(Power::Embrace)),
            _ => false,
        });
    }
    if p.field.len() >= p.field_limit {
        return None;
    }
    let (paid, _) = retreat(cards, o, None)?;
    let needed = usize::from(hp.div_ceil(40)).max(2);
    if needed > fuel + paid {
        return None;
    }
    let ready = |id: usize| tail(&cards[id]) && cards[id].stats().hp > 20 * needed as u16;
    let recover = p.discard.iter().any(|&id| ready(id));
    o.actions.iter().position(|a| match *a {
        Action::Place { hand } => ready(o.hand[hand]),
        Action::Pick { card } => {
            ready(card) || recover && matches!(cards[card].kind, Kind::Trainer(Trainer::Stretcher))
        }
        Action::Play { hand, target, .. }
            if matches!(cards[o.hand[hand]].kind, Kind::Trainer(Trainer::Stretcher)) =>
        {
            p.discard.get(target).copied().is_some_and(ready)
        }
        _ => false,
    })
}

// Preserve the last Candy and a playable gust when the remaining Basic can
// still jump directly to a powered Stage 2. Prefer a single legal discard
// pair using the existing scores rather than filling the search with copies.
fn evolve(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    scores: &[f32],
    fuel: usize,
) -> Option<usize> {
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    let candy = |id: usize| matches!(cards[id].kind, Kind::Trainer(Trainer::Candy));
    let gust = |id: usize| match cards[id].kind {
        Kind::Trainer(Trainer::CounterCatcher) => p.prize_count > q.prize_count,
        Kind::Trainer(Trainer::Boss) => !o.supported,
        _ => false,
    };
    let powered = |id: usize| matches!(&cards[id].kind, Kind::Pokemon(s) if s.stage2 && s.power == Some(Power::Embrace));
    let live = p
        .active_powers
        .iter()
        .position(|&power| power == Some(Power::Embrace));
    let id = if let Some(slot) = live {
        p.field.get(slot)?.top()
    } else {
        if !o.hand.iter().any(|&id| candy(id)) {
            return None;
        }
        plan.ids().iter().copied().find(|&id| powered(id))?
    };
    let s = cards[id].stats();
    let (attack, m) = s.attacks.iter().enumerate().find(|(_, m)| {
        matches!(m.effect, Effect::Plain | Effect::Cleanse)
            && m.cost
                .iter()
                .all(|e| matches!(e, Element::Psychic | Element::Colorless))
    })?;
    let target = (0..q.field.len()).find(|&i| {
        threshold(cards, o, i, false).is_some_and(|hp| hp <= m.damage)
            && (i == 0 || o.hand.iter().any(|&k| gust(k)))
    })?;
    let slot = if let Some(i) = live {
        i
    } else {
        let middle = s.evolves_from.as_ref()?;
        let base = plan.ids().iter().find_map(|&k| match &cards[k].kind {
            Kind::Pokemon(t) if cards[k].name == *middle => t.evolves_from.as_ref(),
            _ => None,
        })?;
        p.field
            .iter()
            .position(|u| u.entered < o.turn && cards[u.top()].name == *base)?
    };
    let (paid, pivot) = retreat(cards, o, Some(slot))?;
    let u = p.field.get(slot)?;
    let missing = special::missing_for(
        cards,
        &u.energy,
        &m.cost,
        special::Holder::new(&cards[id], false),
    );
    if missing > fuel + paid || u.damage + 20 * missing as u16 >= s.hp {
        return None;
    }
    if live.is_some() {
        if slot != 0 {
            return pivot;
        }
        return o.actions.iter().position(|a| match *a {
            Action::Power {
                slot, target: 0, ..
            } => missing > 0 && p.active_powers.get(slot) == Some(&Some(Power::Embrace)),
            Action::Play {
                hand, target: i, ..
            } => missing == 0 && target > 0 && target == i && gust(o.hand[hand]),
            Action::Attack { attack: i, .. } => missing == 0 && target == 0 && attack == i,
            _ => false,
        });
    }
    if o.phase == Phase::Search {
        return o
            .actions
            .iter()
            .position(|a| matches!(*a, Action::Pick { card } if powered(card)));
    }
    if o.hand.iter().any(|&id| powered(id)) {
        return o.actions.iter().position(|a| match *a {
            Action::Play {
                hand,
                target,
                source,
                ..
            } if target == slot && candy(o.hand[hand]) => o
                .hand
                .get(source + usize::from(source >= hand))
                .copied()
                .is_some_and(powered),
            _ => false,
        });
    }
    let remaining = plan.ids().iter().filter(|&&k| powered(k)).count();
    if remaining <= p.discard.iter().filter(|&&k| powered(k)).count() {
        return None;
    }
    o.actions
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let Action::Ultra { discard, .. } = a else {
                return None;
            };
            let keeps = |need: &dyn Fn(usize) -> bool| {
                o.hand
                    .iter()
                    .enumerate()
                    .any(|(j, &id)| !discard.contains(&j) && need(id))
            };
            (keeps(&candy) && (target == 0 || keeps(&gust))).then_some(i)
        })
        .max_by(|&i, &j| scores[i].total_cmp(&scores[j]))
}

pub(super) fn adjust(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    scores: &mut [f32],
    root: bool,
) {
    let p = &o.boards[o.actor];
    if scores.len() != o.actions.len()
        || scores.len() < 2
        || o.turn <= 2
        || !(1..=3).contains(&p.prize_count)
        || p.field.is_empty()
        || o.boards[1 - o.actor].field.is_empty()
        || !(matches!(o.phase, Phase::Main | Phase::Search)
            || matches!(o.pending, Some(Pending::Snipe(_))))
    {
        return;
    }
    let live = p.active_powers.contains(&Some(Power::Embrace));
    if !live
        && !o
            .hand
            .iter()
            .any(|&id| matches!(cards[id].kind, Kind::Trainer(Trainer::Candy)))
    {
        return;
    }
    let fuel = p.discard.iter().filter(|&&id| psychic(&cards[id])).count();
    let pick = if live { snipe(cards, o, fuel) } else { None }
        .or_else(|| evolve(cards, o, plan, scores, fuel));
    if let Some(i) = pick.filter(|&i| i < scores.len()) {
        let peak = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        scores[i] = peak + if root { 1.5 } else { 3. };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::tests::zh_catalog, Deck, Game};

    fn id(name: &str) -> usize {
        zh_catalog()
            .cards
            .iter()
            .position(|c| c.name == name)
            .unwrap()
    }
    fn setup() -> Game<'static> {
        let c = zh_catalog();
        let d: Deck = [("拉鲁拉丝", 4), ("基本超能量", 56)]
            .map(|(name, count)| (c.cards[id(name)].id.clone(), count))
            .into();
        let mut g = Game::new(c, [&d; 2], 52, 1024).unwrap();
        while g.turn() == 0 {
            let index = g
                .legal()
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(index).unwrap();
        }
        g
    }

    #[test]
    fn search_must_preserve_the_last_candy_and_gust() {
        let g = setup();
        let c = &zh_catalog().cards;
        let mut o = g.observe();
        o.turn = 7;
        let a = o.actor;
        let energy = [id("基本超能量"); 3];
        o.boards[a].discard = &energy;
        o.boards[a].prize_count = 2;
        o.boards[1 - a].prize_count = 1;
        let mut foe = vec![o.boards[1 - a].field[0].clone(); 2];
        foe[1].stack.push(id("沙奈朵ex"));
        o.boards[1 - a].field = &foe;
        o.max_hp[1 - a] = vec![70, 150];
        o.boards[1 - a].active_powers = vec![None, Some(Power::Embrace)];
        o.boards[1 - a].active_tools = vec![None; 2];
        let hand = [
            id("高级球"),
            id("神奇糖果"),
            id("反击捕捉器"),
            energy[0],
            id("奇鲁莉安"),
        ];
        o.hand = &hand;
        o.actions = [[1, 3], [2, 3], [3, 4]]
            .map(|discard| Action::Ultra { hand: 0, discard })
            .to_vec();
        o.actions.push(Action::Evolve { hand: 4, slot: 0 });
        let plan = DeckPlan::new(c, &[id("拉鲁拉丝"), hand[4], id("沙奈朵ex")]);
        for root in [false, true] {
            let mut scores = [-2., -1., -100., 0.];
            adjust(c, &o, &plan, &mut scores, root);
            assert!(scores[2] > scores[3]);
        }
        // A tied prize race disables Counter Catcher.
        o.boards[1 - a].prize_count = 2;
        let mut scores = [0.; 4];
        adjust(c, &o, &plan, &mut scores, true);
        assert_eq!(scores, [0.; 4]);
    }

    #[test]
    fn recovery_can_use_retreat_energy_but_cannot_pivot_in_a_search_menu() {
        let g = setup();
        let mut o = g.observe();
        let c = &zh_catalog().cards;
        let a = o.actor;
        let tail_id = c.iter().position(tail).unwrap();
        let mut field = vec![o.boards[a].field[0].clone(); 2];
        field[0].stack.push(id("沙奈朵ex"));
        field[0].energy = vec![id("基本超能量"); 2];
        field[1].stack = vec![tail_id];
        o.turn = 7;
        o.phase = Phase::Search;
        o.boards[a].field = &field[..1];
        o.boards[a].active_powers = vec![Some(Power::Embrace)];
        o.boards[a].prize_count = 1;
        o.boards[a].retreat_cost = Some(2);
        let discard = [tail_id];
        o.boards[a].discard = &discard;
        o.actions = vec![
            Action::Pick {
                card: id("高级球")
            },
            Action::Pick {
                card: id("夜间担架"),
            },
        ];
        let plan = DeckPlan::for_actor(&g);
        let mut scores = [0., -100.];
        adjust(c, &o, &plan, &mut scores, true);
        assert!(scores[1] > scores[0]);
        o.retreated = true;
        scores = [0., 0.];
        adjust(c, &o, &plan, &mut scores, true);
        assert_eq!(scores, [0.; 2]);
        o.retreated = false;
        o.boards[a].discard = &[];
        o.boards[a].field = &field;
        o.boards[a].active_powers.push(None);
        o.max_hp[a] = vec![310, 90];
        adjust(c, &o, &plan, &mut scores, true);
        assert_eq!(scores, [0.; 2]);
        o.phase = Phase::Main;
        o.actions = vec![
            Action::End,
            Action::Retreat {
                slot: 1,
                pay: vec![0, 1],
            },
        ];
        adjust(c, &o, &plan, &mut scores, true);
        assert!(scores[1] > scores[0]);
    }
}
