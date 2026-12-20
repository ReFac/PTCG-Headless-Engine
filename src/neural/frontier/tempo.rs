//! Paired-search priors for attacks paid from the hand. A matching basic
//! energy can power the attack OR pay for its damage, never both.
use super::DeckPlan;
use crate::{
    cards::{Card, Kind, Trainer as T},
    game::{
        extra::Follow,
        items::{Item, Selection},
        Observation, Pending,
    },
    mechanics::Power,
    Action,
};

pub(super) fn adjust(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    scores: &mut [f32],
    root: bool,
) {
    let Some((id, cost, unit)) = plan.hand_fuel else {
        return;
    };
    let p = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    let base = |k: usize| cards[id].stats().evolves_from.as_ref() == Some(&cards[k].name);
    // The base is matched by its evolution name. The attacker must
    // match the canonical card, including its effect, not just the name.
    let attacker = |k: usize| id == k;
    let energy = |k: usize| matches!(cards[k].kind, Kind::Energy(_));
    let pays = |k: usize| matches!(cards[k].kind, Kind::Energy(e) if e == cost);
    let charged = |slot: usize| p.field[slot].energy.iter().copied().any(pays);
    let field = p.field.iter().filter(|u| attacker(u.top())).count();
    let young = p.field.iter().filter(|u| base(u.top())).count();
    let lines = field + young;
    let hand = o.hand.iter().copied().filter(|&k| energy(k)).count();
    let has_cost = o.hand.iter().copied().any(pays);
    let has_evo = o.hand.iter().copied().any(attacker);
    let recoverable = p.discard.iter().filter(|&&k| energy(k)).count();
    let active = p.field.first().is_some_and(|u| attacker(u.top()));
    // This pre-modifier threshold only ranks actions. Simulations still
    // use the game's complete damage rules and legal payment menu.
    let need = |i: usize| {
        o.max_hp[1 - o.actor][i]
            .saturating_sub(q.field[i].damage)
            .div_ceil(unit) as usize
    };
    let target = if q.field.is_empty() { 0 } else { need(0) };
    let short = hand < target + usize::from(active && !charged(0));
    let retrieval = |k: usize| matches!(cards[k].kind, Kind::Trainer(T::Extra(Item::Retrieval)));
    let want = |k: usize| -> f32 {
        if base(k) {
            return match lines {
                0 => 8.,
                1 => 5.,
                2 => 2.5,
                _ => -2.,
            };
        }
        if attacker(k) && young > 0 && !has_evo {
            return if field == 0 { 7. } else { 3.5 };
        }
        if pays(k) && !has_cost && !o.attached {
            return 4.;
        }
        if retrieval(k) && short && recoverable >= 2 && !o.hand.iter().copied().any(retrieval) {
            return 5.;
        }
        match &cards[k].kind {
            Kind::Trainer(T::Vessel) if short && recoverable < 2 => 3.,
            Kind::Trainer(T::Poffin) if lines < 2 && o.turn <= 3 => 4.,
            Kind::Pokemon(s)
                if s.power == Some(Power::Metal) && young > 0 && field == 0 && !has_evo =>
            {
                4.
            }
            _ => 0.,
        }
    };
    let keep = |i: usize| {
        let k = o.hand[i];
        if attacker(k) && young > 0
            || retrieval(k)
                && !o
                    .hand
                    .iter()
                    .enumerate()
                    .any(|(j, &x)| j != i && retrieval(x))
        {
            3.5
        } else if energy(k) && (short || hand == target) {
            2.
        } else {
            0.
        }
    };
    // Play encodes costs after removing the Trainer. Ultra encodes
    // both original hand indices. Converting Ultra too would shift a cost.
    let after_play = |played: usize, slot: usize| keep(slot + usize::from(slot >= played));
    for (a, x) in o.actions.iter().zip(scores) {
        if *x < -90. {
            continue;
        }
        let d = match *a {
            Action::First { go_first: true } => 2.,
            Action::Pick { card } => want(card),
            Action::Resolve { index, .. } => match o.pending {
                Some(Pending::Item(Selection::Codebreaking { .. } | Selection::Trolley(_)))
                    if o.searchable.contains(&index) =>
                {
                    want(index)
                }
                Some(Pending::Follow(Follow::HandFuel(_, d)))
                    if (d as usize) < target * unit as usize =>
                {
                    if pays(o.hand[index]) && o.hand.iter().any(|&k| energy(k) && !pays(k)) {
                        0.
                    } else {
                        1.5
                    }
                }
                Some(Pending::Item(Selection::Retrieval { .. }))
                    if !has_cost && pays(p.discard[index]) =>
                {
                    2.
                }
                _ => 0.,
            },
            Action::Place { hand } if base(o.hand[hand]) => {
                want(o.hand[hand]) + if p.field.is_empty() { 2. } else { 0. }
            }
            Action::Place { hand }
                if cards[o.hand[hand]].stats().prizes > 1 && lines < 2 && p.field.len() >= 3 =>
            {
                -2.5
            }
            Action::Evolve { hand, slot } if attacker(o.hand[hand]) => {
                if slot == 0 || charged(slot) {
                    5.
                } else {
                    3.
                }
            }
            Action::Power { slot, .. }
                if p.active_powers[slot] == Some(Power::Coin) && p.deck_count > 4 =>
            {
                if slot == 0 {
                    3.5
                } else {
                    1.5
                }
            }
            Action::Power { slot, .. }
                if p.active_powers[slot] == Some(Power::Metal) && young > 0 && !has_evo =>
            {
                4.
            }
            Action::Attach { hand: i, slot } => {
                let k = p.field[slot].top();
                if pays(o.hand[i]) && !charged(slot) && (attacker(k) || base(k)) {
                    if slot == 0 {
                        4.5
                    } else if active && charged(0) && hand <= target {
                        -4.
                    } else {
                        2.5
                    }
                } else if energy(o.hand[i]) && active && charged(0) && hand <= target && o.turn > 2
                {
                    -6.
                } else if energy(o.hand[i]) && (attacker(k) || base(k)) {
                    -3.
                } else {
                    0.
                }
            }
            Action::Promote { slot } | Action::Retreat { slot, .. } => {
                let k = p.field[slot].top();
                if attacker(k) && (charged(slot) || !o.attached && has_cost) {
                    4.
                } else if base(k) && (has_evo || charged(slot)) {
                    2.
                } else {
                    0.
                }
            }
            Action::Ultra {
                discard: [a, b], ..
            } => -keep(a) - keep(b),
            Action::Play {
                hand: i,
                target: j,
                source,
                ..
            } => match cards[o.hand[i]].kind {
                Kind::Trainer(T::Extra(Item::Retrieval)) => {
                    let gain = if short && recoverable >= 2 {
                        3.
                    } else if recoverable < 2 || !short {
                        -3.
                    } else {
                        0.
                    };
                    gain - after_play(i, j) - after_play(i, source)
                }
                Kind::Trainer(T::Vessel) => (if short { 2. } else { 0. }) - after_play(i, j),
                Kind::Trainer(T::Poffin) if lines < 2 && o.turn <= 3 => 4.,
                Kind::Trainer(T::Boss | T::CounterCatcher | T::Prime | T::Catcher)
                    if active && charged(0) && j < q.field.len() =>
                {
                    let prizes =
                        |i: usize| cards[q.field[i].top()].stats().prizes.min(p.prize_count);
                    if need(j) <= hand && (short || prizes(j) > prizes(0)) {
                        6.
                    } else if !short && need(j) > hand {
                        -5.
                    } else {
                        0.
                    }
                }
                _ => 0.,
            },
            Action::Attack { .. } if active && !short => 4.,
            Action::End if active && charged(0) && hand > 0 => -6.,
            _ => 0.,
        };
        *x += d * if root { 1. } else { 1.7 };
    }
}

// Score public resources symmetrically. Prefer an evolution that can
// actually attack and a replacement over a wide bench of stranded basics.
pub(super) fn evaluate(
    cards: &[Card],
    o: &Observation<'_>,
    plans: &[DeckPlan; 2],
    root: usize,
    prior: f32,
) -> f32 {
    if plans[root].hand_fuel.is_none() {
        return prior;
    }
    let score = |a: usize| {
        let p = &o.boards[a];
        let Some((id, cost, _)) = plans[a].hand_fuel else {
            return 0.;
        };
        let mut engines = 0usize;
        let mut basic = 0usize;
        let mut ready = 0usize;
        for u in p.field {
            if u.top() == id {
                engines += 1;
                ready += usize::from(
                    u.energy
                        .iter()
                        .any(|&e| matches!(cards[e].kind,Kind::Energy(k) if k==cost)),
                );
            } else if cards[id].stats().evolves_from.as_ref() == Some(&cards[u.top()].name) {
                basic += 1;
            }
        }
        0.24 * engines.min(2) as f32
            + 0.20 * ready.min(1) as f32
            + 0.16 * (basic + engines).min(3) as f32
            - 0.045
                * p.discard
                    .iter()
                    .filter(|&&k| matches!(cards[k].kind, Kind::Trainer(T::Extra(Item::Retrieval))))
                    .count() as f32
    };
    (prior + 0.31 * (score(root) - score(1 - root)).tanh()).clamp(-0.99, 0.99)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::tests::zh_catalog, Deck, Game};

    fn game() -> Game<'static> {
        let deck: Deck =
            serde_json::from_str(include_str!("../../../decks/fuzhou/06.json")).unwrap();
        let mut g = Game::new(zh_catalog(), [&deck; 2], 24, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        g
    }

    fn card(name: &str) -> usize {
        zh_catalog()
            .cards
            .iter()
            .position(|c| c.name == name)
            .unwrap()
    }

    #[test]
    fn matching_cost_is_not_also_spendable_damage() {
        let g = game();
        let c = &g.catalog().cards;
        let plan = DeckPlan::for_actor(&g);
        let (gold, cost, n) = plan.hand_fuel.unwrap();
        assert_eq!(
            (gold, cost, n),
            (card("赛富豪ex"), crate::cards::Element::Metal, 50)
        );
        let mut o = g.observe();
        let a = o.actor;
        let mut lead = o.boards[a].field[0].clone();
        lead.stack = vec![gold];
        let steel = card("基本钢能量");
        let hand = [steel, card("基本雷能量"), card("薄雾能量")];
        o.hand = &hand;
        o.turn = 4;
        o.max_hp[1 - a][0] = 100;
        let front = [lead.clone()];
        o.boards[a].field = &front;
        o.actions = vec![
            Action::Attach { hand: 0, slot: 0 },
            Action::Attach { hand: 1, slot: 0 },
            Action::End,
        ];
        let mut empty = [0.; 3];
        adjust(c, &o, &plan, &mut empty, true);
        assert!(empty[0] > empty[1] && empty[0] > 0.);
        lead.energy.push(steel);
        let paid = [lead];
        o.boards[a].field = &paid;
        let mut full = [0.; 3];
        adjust(c, &o, &plan, &mut full, true);
        assert!(full[0] < 0. && full[1] < 0.);
        o.pending = Some(Pending::Follow(Follow::HandFuel(n, 50)));
        o.actions = vec![
            Action::Resolve { slot: 0, index: 0 },
            Action::Resolve { slot: 0, index: 1 },
            Action::Skip,
        ];
        let mut payments = [0.; 3];
        adjust(c, &o, &plan, &mut payments, false);
        assert!(payments[1] > payments[0]);
        o.pending = Some(Pending::Follow(Follow::HandFuel(n, 100)));
        let mut finished = [0.; 3];
        adjust(c, &o, &plan, &mut finished, false);
        assert_eq!(finished, [0.; 3]);
    }

    #[test]
    fn trainers_shift_hand_indices_and_unrelated_decks_are_unchanged() {
        let g = game();
        let c = &g.catalog().cards;
        let mut o = g.observe();
        let plan = DeckPlan::for_actor(&g);
        let other = DeckPlan::new(c, &[card("基本雷能量")]);
        let item = card("超级能量回收");
        let hand = [card("基本钢能量"), item, card("友好宝芬"), card("大地容器")];
        o.hand = &hand;
        o.max_hp[1 - o.actor][0] = 200;
        let play = |hand, target, source| Action::Play {
            hand,
            target,
            source,
            energy: 0,
        };
        o.actions = vec![
            play(1, 0, 2),
            play(1, 1, 2),
            play(3, 0, 0),
            play(3, 2, 0),
            Action::End,
        ];
        let mut scores = [0., 0., 0., 0., -100.];
        let before = scores;
        adjust(c, &o, &other, &mut scores, true);
        assert_eq!(scores, before);
        adjust(c, &o, &plan, &mut scores, true);
        assert!(scores[1] > scores[0] && scores[3] > scores[2]);
        assert_eq!(scores[4], -100.);
    }

    #[test]
    fn replacement_is_valued_from_the_public_board() {
        let g = game();
        let c = &g.catalog().cards;
        let plans = std::array::from_fn(|a| DeckPlan::new(c, g.public_decklists()[a]));
        let mut o = g.observe();
        let mut field = vec![o.boards[0].field[0].clone(); 2];
        field[0].stack = vec![card("赛富豪ex")];
        field[0].energy = vec![card("基本钢能量")];
        field[1].stack = vec![card("索财灵")];
        o.boards[0].field = &field;
        o.boards[1].field = &field[..1];
        let a = evaluate(c, &o, &plans, 0, 0.);
        assert!(a > 0.);
        assert_eq!(a, -evaluate(c, &o, &plans, 1, 0.));
        o.hand = &[];
        assert_eq!(a, evaluate(c, &o, &plans, 0, 0.));
    }
}
