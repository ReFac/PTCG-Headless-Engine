//! Opening development and attack enablers from the acting player's observation.
//! Adjust only the optional Frontier search. The registered policies keep their
//! original logits and all payments and knockouts are resolved by the engine.
use super::DeckPlan;
use crate::{
    cards::{Card, Effect, Element, Kind, Trainer},
    game::{items::Item, Observation, Pending, Phase},
    mechanics::{Power, Stadium, Tool},
    Action,
};

fn has_attack(card: &Card, effect: Effect) -> bool {
    card.stats().attacks.iter().any(|m| m.effect == effect)
}

fn evolves(cards: &[Card], plan: &DeckPlan, base: &Card) -> bool {
    plan.ids().iter().any(|&id| {
        matches!(&cards[id].kind, Kind::Pokemon(s) if s.evolves_from.as_ref() == Some(&base.name))
    })
}

// Different printings can enable the same evolution. Count a Basic already
// in hand as available, including the first pick of a multi-card search.
fn starter(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan, id: usize) -> f32 {
    let p = &o.boards[o.actor];
    let card = &cards[id];
    if !card.basic() || p.field.len() >= p.field_limit {
        return 0.;
    }
    let copies = p
        .field
        .iter()
        .filter(|u| cards[u.top()].name == card.name)
        .count()
        + o.hand
            .iter()
            .filter(|&&k| cards[k].name == card.name)
            .count();
    if copies == 0 {
        if card.stats().power == Some(Power::Poison)
            && plan
                .ids()
                .iter()
                .any(|&k| matches!(cards[k].kind, Kind::Tool(Tool::Ancient)))
        {
            return 12.;
        }
        if has_attack(card, Effect::Tail) && p.active_powers.contains(&Some(Power::Embrace)) {
            return 11.;
        }
    }
    if o.turn > 2 || copies >= 2 || plan.priority(id) < 0.65 || !evolves(cards, plan, card) {
        return 0.;
    }
    if copies == 0 {
        14.
    } else if plan
        .ids()
        .iter()
        .filter(|&&k| cards[k].name == card.name)
        .count()
        >= 3
    {
        // Offset the existing duplicate penalty only for the second starter.
        11.
    } else {
        0.
    }
}

fn shielded_bench(cards: &[Card], o: &Observation<'_>, slot: usize) -> bool {
    let q = &o.boards[1 - o.actor];
    let s = cards[q.field[slot].top()].stats();
    slot > 0 && (s.tera || (s.prizes == 1 && q.active_powers.contains(&Some(Power::Flower))))
}

// A fully paid Tail can keep gaining 40 damage per attachment. Stop when
// further damage no longer improves the available prize exchange.
fn tail_gain(cards: &[Card], o: &Observation<'_>, target: usize) -> f32 {
    let p = &o.boards[o.actor];
    let u = &p.field[target];
    let q = &o.boards[1 - o.actor];
    let damage = u.damage * 2;
    let mut now = 0;
    let mut after = 0;
    for (i, v) in q.field.iter().enumerate() {
        if shielded_bench(cards, o, i) {
            continue;
        }
        let hp = o.max_hp[1 - o.actor][i].saturating_sub(v.damage);
        let prizes = cards[v.top()].stats().prizes.min(p.prize_count);
        if hp <= damage {
            now = now.max(prizes);
        }
        if hp <= damage + 40 {
            after = after.max(prizes);
        }
    }
    if after > now {
        16.
    } else if now > 0 && u.energy.len() >= 2 {
        -8.
    } else if target == 0 || p.retreat_cost == Some(0) {
        12.
    } else {
        6.
    }
}

pub(super) fn adjust(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    scores: &mut [f32],
    root: bool,
) {
    if scores.len() < 2 {
        return;
    }
    let p = &o.boards[o.actor];
    let tool = |id: usize, t| matches!(cards[id].kind, Kind::Tool(k) if k == t);
    let tm = || plan.ids().iter().any(|&id| tool(id, Tool::Evolution));
    if o.phase == Phase::ChooseFirst {
        // Going second unlocks a supporter search and a TM attack on turn 2.
        if tm()
            && plan
                .ids()
                .iter()
                .any(|&id| matches!(cards[id].kind, Kind::Trainer(Trainer::Arven)))
        {
            for (a, s) in o.actions.iter().zip(scores) {
                if *a == (Action::First { go_first: false }) {
                    *s += 7.;
                }
            }
        }
        return;
    }
    if o.turn == 0 || p.field.is_empty() || o.boards[1 - o.actor].field.is_empty() {
        return;
    }
    let peak = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let user = |slot: usize| &cards[p.field[slot].top()];
    let power = |slot: usize| p.active_powers[slot];
    let evolution = || {
        p.field
            .iter()
            .skip(1)
            .any(|u| evolves(cards, plan, &cards[u.top()]))
    };
    let free_attack = |slot| has_attack(user(slot), Effect::StatusDiscount);
    let poison_ready = || {
        p.active_powers.iter().enumerate().any(|(i, &ability)| {
            ability == Some(Power::Poison)
                && (p.field[i].tool.is_some_and(|k| tool(k, Tool::Ancient))
                    || o.hand.iter().any(|&k| tool(k, Tool::Ancient)))
        })
    };
    let coin = p.active_powers.contains(&Some(Power::Coin));
    let code = |id: usize| {
        matches!(
            cards[id].kind,
            Kind::Trainer(Trainer::Extra(Item::Codebreaking))
        )
    };
    let stack = coin && o.played_this_turn.iter().any(|&id| code(id));
    let psychic = |id: usize| matches!(cards[id].kind, Kind::Energy(Element::Psychic));
    let embrace = p.active_powers.contains(&Some(Power::Embrace));
    for (action, score) in o.actions.iter().zip(scores.iter_mut()) {
        let boost = match *action {
            Action::Pick { card } if o.turn == 2 && tool(card, Tool::Evolution)
                && !o.hand.contains(&card) && p.field[0].tool.is_none()
                && (evolution() || o.hand.iter().any(|&i| matches!(cards[i].kind, Kind::Trainer(Trainer::Poffin | Trainer::NestBall)))) => 12.,
            Action::Pick { card } => starter(cards, o, plan, card),
            Action::Play { hand, .. } if o.turn == 2
                && matches!(cards[o.hand[hand]].kind, Kind::Trainer(Trainer::Arven))
                && tm() && p.field[0].tool.is_none() => 7.,
            Action::Attach { slot: 0, .. } if o.turn == 2 && p.field[0].energy.is_empty()
                && (p.active_tools[0] == Some(Tool::Evolution)
                    || o.hand.iter().any(|&k| tool(k, Tool::Evolution))) && evolution() => 10.,
            Action::Machine if p.active_tools[0] == Some(Tool::Evolution) => {
                if !evolution() { -20. } else if o.turn == 2 { 6. } else { 0. }
            }
            Action::Equip { hand, slot } => match cards[o.hand[hand]].kind {
                // These tools are discarded at end of turn unless a Tower
                // disables their effects. A turn-one machine cannot attack.
                Kind::Tool(Tool::Evolution | Tool::Devolution | Tool::Turbo | Tool::Crisis | Tool::Ambush | Tool::Fluorite)
                    if o.turn == 1 && !o.stadium.is_some_and(|(_, id)| matches!(cards[id].kind, Kind::Stadium(Stadium::Tower))) => -100.,
                Kind::Tool(Tool::Evolution) if o.turn == 2 && slot == 0 && evolution() => 10.,
                Kind::Tool(Tool::Ancient) if user(slot).stats().power == Some(Power::Poison) => 14.,
                Kind::Tool(Tool::Ancient) if !user(slot).stats().ancient => -100.,
                Kind::Tool(Tool::Mochi) if free_attack(slot) => 9.,
                Kind::Tool(Tool::Charm) if has_attack(user(slot), Effect::Tail) => 12.,
                Kind::Tool(Tool::Charm) if !user(slot).basic() => -14.,
                _ => 0.,
            },
            Action::Retreat { slot, .. } | Action::Promote { slot } => {
                if free_attack(slot) && poison_ready() {
                    12.
                } else if embrace && has_attack(user(slot), Effect::Tail)
                    && p.field[slot].damage >= 40 && p.field[slot].energy.len() >= 2 {
                    10.
                } else { 0. }
            }
            Action::Power { slot, source, target, .. } => match power(slot) {
                Some(Power::Embrace) if has_attack(user(target), Effect::Tail) => tail_gain(cards, o, target),
                Some(Power::MoveDamage) if source == 0 && has_attack(user(0), Effect::Tail) => -7.,
                Some(Power::Poison) if free_attack(0) && !p.field[0].status.poisoned => 12.,
                Some(Power::Coin) if stack && p.deck_count > 3 => 10.,
                Some(Power::Metal) if stack || o.hand.iter().any(|&k| Trainer::FindMetal.accepts(&cards[k])) => -7.,
                _ => 0.,
            },
            Action::Play { hand, .. } if coin && code(o.hand[hand]) && p.deck_count > 4
                && o.actions.iter().any(|a| matches!(*a, Action::Power { slot, .. } if power(slot) == Some(Power::Coin))) => 10.,
            Action::Ultra { discard, .. } if embrace && p.discard.iter().filter(|&&id| psychic(id)).count() < 3 => {
                discard.iter().filter(|&&i| psychic(o.hand[i])).count() as f32 * 3.
            }
            Action::Resolve { slot, .. } if matches!(o.pending, Some(Pending::Snipe(_)))
                && shielded_bench(cards, o, slot) => -20.,
            _ => 0.,
        };
        if boost <= -90. {
            *score = -100.;
        } else if root {
            // Reinstate high-value choices overlooked by the capped policy,
            // while leaving the final ranking to paired forecasts.
            if boost >= 9. {
                *score = score.max(peak - 2.);
            }
            *score += boost * 0.18;
        } else if boost >= 9. {
            *score = score.max(peak + 0.5 * (boost - 8.));
        } else {
            *score += boost;
        }
    }
    if root && scores.iter().all(|&s| s <= -90.) {
        if let Some(i) = o.actions.iter().position(|a| *a == Action::End) {
            scores[i] = 0.;
        }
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

    fn attacker(effect: Effect) -> usize {
        zh_catalog()
            .cards
            .iter()
            .position(|c| matches!(c.kind, Kind::Pokemon(_)) && has_attack(c, effect))
            .unwrap()
    }

    fn setup() -> Game<'static> {
        let c = zh_catalog();
        let deck: Deck = [("拉鲁拉丝", 4), ("基本超能量", 56)]
            .map(|(name, n)| (c.cards[id(name)].id.clone(), n))
            .into();
        let mut g = Game::new(c, [&deck; 2], 19, 1024).unwrap();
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

    fn power(slot: usize, target: usize) -> Action {
        Action::Power {
            slot,
            source: 0,
            target,
            index: 0,
            count: 0,
        }
    }

    #[test]
    fn restore_second_starter_but_leave_third_to_base_policy() {
        let g = setup();
        let mut o = g.observe();
        let c = &zh_catalog().cards;
        let base = id("拉鲁拉丝");
        let plan = DeckPlan::new(c, &[base, base, base, base, id("奇鲁莉安")]);
        o.phase = Phase::Search;
        o.actions = vec![Action::Pick { card: base }, Action::StopSearch];
        let hand = [base];
        for (held, restore) in [(&[][..], true), (&hand[..], false)] {
            o.hand = held;
            let mut scores = [-100., 0.];
            adjust(c, &o, &plan, &mut scores, true);
            assert_eq!(scores[0] > -90., restore);
        }
    }

    #[test]
    fn evolution_machine_needs_second_turn_and_a_bench_target() {
        let g = setup();
        let mut o = g.observe();
        let c = &zh_catalog().cards;
        let hand = [id("招式学习器 进化")];
        let plan = DeckPlan::new(c, &[id("拉鲁拉丝"), id("奇鲁莉安"), id("派帕"), hand[0]]);
        o.hand = &hand;
        o.actions = vec![Action::Equip { hand: 0, slot: 0 }, Action::End];
        let mut scores = [0., -100.];
        adjust(c, &o, &plan, &mut scores, true);
        assert!(scores[0] < scores[1]);
        o.turn = 2;
        let field = vec![o.boards[o.actor].field[0].clone(); 2];
        o.boards[o.actor].field = &field;
        scores = [-8., 8.];
        adjust(c, &o, &plan, &mut scores, false);
        assert!(scores[0] > scores[1]);
        o.phase = Phase::ChooseFirst;
        o.turn = 0;
        o.actions = vec![
            Action::First { go_first: true },
            Action::First { go_first: false },
        ];
        scores = [0., -2.];
        adjust(c, &o, &plan, &mut scores, true);
        assert!(scores[1] > scores[0]);
    }

    #[test]
    fn paid_tail_can_charge_again_to_cross_a_knockout_threshold() {
        let g = setup();
        let mut o = g.observe();
        let c = &zh_catalog().cards;
        o.turn = 5;
        let a = o.actor;
        let mut field = vec![o.boards[a].field[0].clone(); 2];
        field[0].stack = vec![attacker(Effect::Tail)];
        field[0].damage = 40;
        field[0].energy = vec![id("基本超能量"); 2];
        field[1].stack = vec![id("沙奈朵ex")];
        o.boards[a].field = &field;
        o.boards[a].active_powers = vec![None, Some(Power::Embrace)];
        o.actions = vec![power(1, 0), power(1, 1)];
        for hp in [110, 70] {
            o.max_hp[1 - a][0] = hp;
            let mut scores = [-8., 8.];
            adjust(c, &o, &DeckPlan::for_actor(&g), &mut scores, false);
            assert_eq!(scores[0] > scores[1], hp == 110);
        }
    }

    #[test]
    fn save_ancient_tool_for_poison_and_enable_discount() {
        let g = setup();
        let mut o = g.observe();
        let c = &zh_catalog().cards;
        o.turn = 4;
        let a = o.actor;
        let mut field = vec![o.boards[a].field[0].clone(); 2];
        field[0].stack = vec![attacker(Effect::StatusDiscount)];
        field[1].stack = vec![c
            .iter()
            .position(
                |card| matches!(&card.kind, Kind::Pokemon(s) if s.power == Some(Power::Poison)),
            )
            .unwrap()];
        o.boards[a].field = &field;
        o.boards[a].active_powers = vec![None, Some(Power::Poison)];
        let hand = [id("驱劲能量 古代")];
        o.hand = &hand;
        o.actions = vec![
            Action::Equip { hand: 0, slot: 0 },
            Action::Equip { hand: 0, slot: 1 },
        ];
        let mut scores = [0., -100.];
        adjust(c, &o, &DeckPlan::for_actor(&g), &mut scores, true);
        assert!(scores[0] < -90. && scores[1] > -90.);
        o.actions = vec![power(1, 0), Action::End];
        scores = [-8., 0.];
        adjust(c, &o, &DeckPlan::for_actor(&g), &mut scores, false);
        assert!(scores[0] > scores[1]);
    }

    #[test]
    fn stack_before_drawing_then_draw_before_searching() {
        let g = setup();
        let mut o = g.observe();
        let c = &zh_catalog().cards;
        o.turn = 4;
        let hand = [id("暗码迷的解读")];
        o.hand = &hand;
        o.boards[o.actor].active_powers = vec![Some(Power::Coin), Some(Power::Metal)];
        o.actions = vec![
            power(0, 0),
            Action::Play {
                hand: 0,
                target: 0,
                source: 0,
                energy: 0,
            },
        ];
        let mut scores = [8., -8.];
        adjust(c, &o, &DeckPlan::for_actor(&g), &mut scores, false);
        assert!(scores[1] > scores[0]);
        o.played_this_turn = &hand;
        o.hand = &[];
        o.actions[1] = power(1, 0);
        scores = [-8., 8.];
        adjust(c, &o, &DeckPlan::for_actor(&g), &mut scores, false);
        assert!(scores[0] > scores[1]);
    }
}
