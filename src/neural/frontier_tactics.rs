//! Small tactical residuals for the frontier policy only. Inputs are restricted
//! to the acting seat's observation and the public registration.
use super::{features, frontier::damage, DeckPlan};
use crate::{
    cards::{Card, Effect, Element, Kind, Trainer as T},
    game::{
        borrow::{Invocation, Selection as BorrowChoice},
        calculation::Rule,
        items::Selection,
        Observation, Pending, Phase,
    },
    links::Link as L,
    mechanics::Power as P,
    special, Action,
};

fn entry(power: Option<P>) -> bool {
    matches!(
        power,
        Some(P::Hawk | P::Intercept | P::Link(L::LastDitchCatch))
    )
}

/// Placement from the opening hand does not trigger play-from-hand abilities.
/// Even a poor bench target can be insurance against losing an empty board.
pub(super) fn setup(cards: &[Card], o: &Observation<'_>, plan: &DeckPlan, out: &mut [f32]) {
    if o.phase != Phase::Setup || o.actions.len() < 2 {
        return;
    }
    let field = o.boards[o.actor].field;
    let insurance =
        field.len() == 1 && (o.first == Some(o.actor) || cards[field[0].top()].stats().hp <= 80);
    for (act, x) in o.actions.iter().zip(out) {
        match *act {
            Action::Place { hand } => {
                let id = o.hand[hand];
                let s = cards[id].stats();
                let mut score = 3. * plan.priority(id);
                if field.is_empty() {
                    let lock = s.attacks.iter().any(|m| m.effect == Effect::ItemLock);
                    score += s.hp as f32 / 55. - 2. * s.retreat as f32
                        + if lock || s.power == Some(P::Link(L::RunErrand)) {
                            10.
                        } else {
                            0.
                        };
                    if entry(s.power) || matches!(s.power, Some(P::Blood | P::DrawKo)) {
                        score -= 8.;
                    }
                    *x = score;
                } else {
                    let defer = entry(s.power) || matches!(s.power, Some(P::Blood | P::DrawKo));
                    *x = score - 2. - if defer { 10. } else { 0. }
                        + if insurance { 14. } else { 0. };
                }
            }
            Action::Ready => *x = 0.,
            _ => (),
        }
    }
}

fn impact(cards: &[Card], o: &Observation<'_>, id: usize, i: usize) -> f32 {
    let atk = &cards[id].stats().attacks[i];
    let us = &o.boards[o.actor];
    let foe = &o.boards[1 - o.actor];
    let base = atk.damage as f32;
    match atk.effect {
        Effect::BenchScale(n) => us.field.len().saturating_sub(1) as f32 * n as f32,
        Effect::EnergyBoth => {
            base + 30. * (us.field[0].energy.len() + foe.field[0].energy.len()) as f32
        }
        Effect::HandFuel(n) => {
            n as f32
                * o.hand
                    .iter()
                    .filter(|&&k| matches!(cards[k].kind, Kind::Energy(_)))
                    .count() as f32
        }
        Effect::BoardFuel(n) => {
            n as f32 * us.field.iter().map(|u| u.energy.len()).sum::<usize>() as f32
        }
        Effect::Storm => base + 50. * (6usize.saturating_sub(foe.prize_count)) as f32,
        Effect::Spread => base + 60.,
        Effect::Shadow => base + 30.,
        Effect::NoAttack => 0.90 * base,
        Effect::Snipe => 100.,
        Effect::Calculated(Rule::Invoke(Invocation::TeamN)) => us
            .field
            .iter()
            .skip(1)
            .map(|unit| &cards[unit.top()])
            .filter(|card| card.affiliation("N的", "N"))
            .flat_map(|card| &card.stats().attacks)
            .map(|m| m.damage as f32)
            .fold(0., f32::max),
        Effect::Scale(..) | Effect::Calculated(_) => base.max(100.),
        _ => base,
    }
}

// Keep the rollout policy's allowance for spread damage and tempo
// costs. A damage estimate for the active target alone loses those terms.
fn project(
    cards: &[Card],
    o: &Observation<'_>,
    slot: usize,
    target: usize,
    index: usize,
    extra: Option<usize>,
) -> Option<u16> {
    let atk = &cards[o.boards[o.actor].field[slot].top()].stats().attacks[index];
    match atk.effect {
        Effect::Spread | Effect::Shadow | Effect::NoAttack => None,
        _ => damage::estimate(cards, o, slot, target, index, extra),
    }
}

// A forecast is only a ranking hint. Resolve all defenses and stochastic
// damage in the engine before evaluating a child, even for an apparent KO.
fn pressure(cards: &[Card], o: &Observation<'_>, slot: usize, target: usize, dynamic: bool) -> f32 {
    let own = &o.boards[o.actor];
    let foe = &o.boards[1 - o.actor];
    let u = &own.field[slot];
    let s = cards[u.top()].stats();
    let def = cards[foe.field[target].top()].stats();
    let blocked = match foe.active_powers[target] {
        Some(P::Link(L::PreventEx)) => s.prizes > 1,
        Some(P::Guard) => own.active_powers[slot].is_some(),
        _ => false,
    };
    let holder = features::holder(cards, o, o.actor, u);
    let mut best = 0f32;
    for (i, m) in s.attacks.iter().enumerate() {
        let quote = o.attack_info.get(i).filter(|_| slot == 0);
        let missing = quote.map_or_else(
            || special::missing_for(cards, &u.energy, &m.cost, holder),
            |q| q.missing,
        );
        if missing != 0 || blocked && m.effect != Effect::Pierce {
            continue;
        }
        let computed = if dynamic {
            project(cards, o, slot, target, i, None)
        } else {
            None
        };
        let base = computed
            .or_else(|| quote.and_then(|q| q.scaled_damage))
            .map_or_else(|| impact(cards, o, u.top(), i), f32::from);
        let damage = match m.effect {
            Effect::ItemLock if o.turn < 5 => 65.,
            Effect::HandFuel(_) | Effect::BoardFuel(_) | Effect::Snipe if !dynamic => base,
            _ if def.weakness == Some(s.element)
                && (!dynamic || foe.field[target].status.no_weakness_until < o.turn) =>
            {
                base * 2.
            }
            _ if def.resistance == Some(s.element)
                && (!dynamic || m.effect != Effect::IgnoreResistance) =>
            {
                base - def.resistance_amount as f32
            }
            _ => base,
        };
        best = best.max(damage);
    }
    let left = o.max_hp[1 - o.actor][target].saturating_sub(foe.field[target].damage);
    best.min(left as f32) / 35.
        + if left > 0 && best >= left as f32 {
            4. * def.prizes.min(own.prize_count) as f32
        } else {
            0.
        }
}

// Ask about the specific attack being enabled. A cheap filler move already
// being paid for is not a reason to stop attaching to a future main attacker.
fn attach(cards: &[Card], o: &Observation<'_>, slot: usize, id: usize, from_hand: bool) -> f32 {
    let b = &o.boards[o.actor];
    let u = &b.field[slot];
    let s = cards[u.top()].stats();
    if b.active_powers[slot] == Some(P::MoveDamage)
        && matches!(cards[id].kind, Kind::Energy(Element::Darkness))
        && u.energy
            .iter()
            .all(|&e| !matches!(cards[e].kind, Kind::Energy(Element::Darkness)))
    {
        return 4.;
    }
    let h = features::holder(cards, o, o.actor, u);
    let mut paid = [0; 61];
    let k = u.energy.len();
    paid[..k].copy_from_slice(&u.energy);
    paid[k] = id;
    let mut gain: f32 = -3.;
    for (index, atk) in s.attacks.iter().enumerate() {
        let quote = o.attack_info.get(index).filter(|_| slot == 0);
        let cost = quote.map_or(atk.cost.as_slice(), |q| q.cost.as_slice());
        let discount = quote.map_or(0, |q| q.any_discount);
        let before = quote.map_or_else(
            || special::missing_for(cards, &u.energy, cost, h),
            |q| q.missing,
        );
        if before == 0 {
            continue;
        }
        let after = special::missing_for(cards, &paid[..=k], cost, h).saturating_sub(discount);
        if after >= before {
            continue;
        }
        let projected = if from_hand {
            project(cards, o, slot, 0, index, Some(id))
        } else {
            None
        };
        let dmg = projected
            .or_else(|| quote.and_then(|q| q.scaled_damage))
            .map(f32::from)
            .unwrap_or_else(|| impact(cards, o, u.top(), index));
        let value = ((dmg - 60.) / 30.).clamp(0., 6.);
        let ready = if slot == 0 || b.retreat_cost == Some(0) {
            1.
        } else {
            0.75
        };
        gain = gain.max(ready * value / (after + 1) as f32);
    }
    gain
}

fn search(cards: &[Card], o: &Observation<'_>, id: usize) -> f32 {
    let b = &o.boards[o.actor];
    match &cards[id].kind {
        Kind::Pokemon(s) => {
            let live = b
                .field
                .iter()
                .find(|u| s.evolves_from.as_ref() == Some(&cards[u.top()].name));
            if let Some(u) = live {
                if o.hand.contains(&id) {
                    return -5.;
                }
                let engine = matches!(
                    s.power,
                    Some(
                        P::Infernal
                            | P::Marnie
                            | P::Coin
                            | P::Recon
                            | P::Embrace
                            | P::Quick
                            | P::Link(L::Trade | L::RipeningCharge)
                    )
                );
                return (if engine || s.prizes > 1 { 4. } else { 1. })
                    + 1.5 * u.energy.len().min(2) as f32;
            }
            if s.printed_basic {
                let direct = o.search.is_some_and(|(t, _)| t.to_bench());
                if direct && entry(s.power) {
                    return -10.;
                }
                if b.field.iter().any(|u| u.top() == id) && s.prizes > 1 {
                    return -6.;
                }
                if matches!(s.power, Some(P::Link(L::LastDitchCatch)))
                    && !o.supported
                    && !direct
                    && o.hand.len() < 5
                {
                    return 6.;
                }
                if matches!(s.power, Some(P::DrawKo)) && b.last_ko > 0 && b.last_ko + 1 == o.turn {
                    return 6.;
                }
                if o.hand.iter().any(|&i| {
                    matches!(&cards[i].kind, Kind::Pokemon(t)
                        if t.evolves_from.as_ref() == Some(&cards[id].name))
                }) {
                    return 4.;
                }
            }
            0.
        }
        Kind::Trainer(T::Lillie) if !o.supported && b.deck_count > 9 && o.hand.len() < 5 => 4.,
        Kind::Trainer(T::Boss | T::CounterCatcher)
            if b.prize_count <= 2 && o.boards[1 - o.actor].field.len() > 1 =>
        {
            3.
        }
        _ => 0.,
    }
}

/// Tune legal action priors, leaving final ranking to sampled outcomes.
/// Root changes are deliberately smaller than rollout tie-breakers.
pub(super) fn adjust(
    cards: &[Card],
    o: &Observation<'_>,
    plan: &DeckPlan,
    out: &mut [f32],
    root: bool,
    dynamic: bool,
) {
    if o.turn == 0 {
        return setup(cards, o, plan, out);
    }
    if out.len() < 2 {
        return;
    }
    let b = &o.boards[o.actor];
    let q = &o.boards[1 - o.actor];
    if b.field.is_empty() || q.field.is_empty() {
        return;
    }
    let peak = out.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let current = std::cell::OnceCell::new();
    let pivot = |slot, target| {
        let before = current.get_or_init(|| pressure(cards, o, 0, 0, dynamic));
        (pressure(cards, o, slot, target, dynamic) - before).clamp(-10., 10.)
    };
    for (act, x) in o.actions.iter().zip(out) {
        let gain = match *act {
            Action::Resolve { slot, index } => match o.pending {
                Some(Pending::Borrow(BorrowChoice::Source(k))) => {
                    let sign = if k == Invocation::TheirChoice {
                        -1.
                    } else {
                        1.
                    };
                    sign * impact(cards, o, slot, index).min(350.) / 20.
                }
                Some(
                    Pending::Item(Selection::CrispinAttach(_))
                    | Pending::Pump(..)
                    | Pending::FirePump(..)
                    | Pending::Turbo(_),
                ) => attach(cards, o, slot, index, false),
                Some(Pending::Recon | Pending::Attract | Pending::Item(Selection::Pokegear)) => o
                    .visible_top
                    .get(index)
                    .map_or(0., |&id| search(cards, o, id)),
                _ => 0.,
            },
            Action::Pick { card } => search(cards, o, card),
            Action::Retreat { slot, .. } => pivot(slot, 0) - 2.,
            Action::Promote { slot } => pressure(cards, o, slot, 0, dynamic) * 0.6,
            Action::Play {
                hand,
                target,
                source,
                ..
            } => match cards[o.hand[hand]].kind {
                Kind::Trainer(T::Boss | T::CounterCatcher | T::Prime | T::Catcher) => {
                    pivot(source, target) - 1.
                }
                Kind::Trainer(T::Switch) => pivot(target, 0) - 2.,
                _ => 0.,
            },
            Action::Attach { hand, slot } => attach(cards, o, slot, o.hand[hand], dynamic),
            Action::Place { hand } => {
                let s = cards[o.hand[hand]].stats();
                if b.field.len() == 1 {
                    3.
                } else if s.power == Some(P::DrawKo) && (b.last_ko == 0 || b.last_ko + 1 != o.turn)
                    || s.power == Some(P::Link(L::LastDitchCatch)) && o.supported
                {
                    -6.
                } else {
                    0.
                }
            }
            Action::Power { slot, target, .. } => match b.active_powers[slot] {
                Some(P::Link(L::Chains | L::NightGate | L::Freedom)) => pivot(target, 0) - 2.,
                Some(P::Teal | P::Link(L::RipeningCharge)) if b.deck_count > 4 => 5.,
                Some(P::DrawKo | P::Recon | P::Coin | P::Link(L::RunErrand))
                    if b.deck_count > 6 =>
                {
                    3.
                }
                _ => 0.,
            },
            Action::End
                if b.field.len() == 1
                    && o.actions.iter().any(|x| matches!(x, Action::Place { .. })) =>
            {
                -12.
            }
            _ => 0.,
        };
        if root && *x < -90. && gain >= 4. {
            *x = peak - 6.;
        }
        *x += gain * if root { 0.35 } else { 1. };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{game::tests::catalog, Deck, Game};

    fn leaders() -> Game<'static> {
        let deck: Deck = [("sv6-128".to_owned(), 4), ("sve-5".to_owned(), 56)].into();
        let mut g = Game::new(catalog(), [&deck; 2], 9133, 1024).unwrap();
        while g.turn() == 0 {
            let actions = g.legal();
            let choice = actions
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(choice).unwrap();
        }
        g
    }
    fn id(code: &str) -> usize {
        catalog().cards.iter().position(|c| c.id == code).unwrap()
    }

    #[test]
    fn entry_ability_waits_unless_losing_the_active_would_empty_the_field() {
        let g = leaders();
        let plan = DeckPlan::for_actor(&g);
        let cards = &g.catalog().cards;
        let mut o = g.observe();
        let meowth = [id("me3-62")];
        o.phase = Phase::Setup;
        o.turn = 0;
        o.hand = &meowth;
        o.actions = vec![Action::Place { hand: 0 }, Action::Ready];
        let mut logits = [0., 0.];
        setup(cards, &o, &plan, &mut logits);
        assert!(logits[0] > logits[1]);
        let safe = vec![o.boards[o.actor].field[0].clone(); 2];
        o.boards[o.actor].field = &safe;
        setup(cards, &o, &plan, &mut logits);
        assert!(logits[0] < logits[1]);
    }

    #[test]
    fn different_copy_choices_have_opposite_priorities_for_the_defender() {
        let g = leaders();
        let plan = DeckPlan::for_actor(&g);
        let mut o = g.observe();
        let slot = id("me2pt5-155"); // N's Zekrom
        o.phase = Phase::Resolve;
        o.actions = (0..2)
            .map(|index| Action::Resolve { slot, index })
            .collect();
        for (actor, better) in [(Invocation::TeamN, 1), (Invocation::TheirChoice, 0)] {
            o.pending = Some(Pending::Borrow(BorrowChoice::Source(actor)));
            let mut scores = [0.; 2];
            adjust(&g.catalog().cards, &o, &plan, &mut scores, false, false);
            assert!(scores[better] > scores[1 - better]);
        }
    }

    #[test]
    fn pivot_scores_use_basic_energy_and_do_not_count_special_energy_as_fuel() {
        let c = crate::game::tests::zh_catalog();
        let cards = &c.cards;
        let deck: Deck = serde_json::from_str(include_str!("../../decks/zh-CN-fire.json")).unwrap();
        let mut g = Game::new(c, [&deck; 2], 57, 1024).unwrap();
        while g.turn() == 0 {
            g.step(0).unwrap();
        }
        let id = |key: &str| {
            cards
                .iter()
                .position(|c| c.id == key || c.name == key)
                .unwrap()
        };
        let mut o = g.observe();
        let a = o.actor;
        let mut team = vec![o.boards[a].field[0].clone(); 2];
        team[0].stack = vec![id("cn-69d944837089b91f")];
        team[0].energy = vec![id("基本雷能量"), id("基本斗能量")];
        team[1].energy = vec![id("薄雾能量")];
        o.boards[a].field = &team;
        o.attack_info.clear();
        o.turn = 4;
        o.max_hp[1 - a][0] = 650;
        let current = pressure(cards, &o, 0, 0, true);
        assert!(current > 0.);
        assert!(pressure(cards, &o, 0, 0, false) > current);
        let mut more = team.clone();
        more[1].energy[0] = id("基本草能量");
        o.boards[a].field = &more;
        assert!(pressure(cards, &o, 0, 0, true) > current);
    }

    #[test]
    fn correct_energy_unlocks_the_main_attack_even_when_a_cheap_move_is_paid() {
        let g = leaders();
        let mut o = g.observe();
        let cards = &g.catalog().cards;
        let mut line = o.boards[o.actor].field.to_vec();
        line[0].stack.push(id("sv6-130")); // Dragapult ex
        line[0].energy = vec![id("sve-5")];
        o.boards[o.actor].field = &line;
        o.attack_info.clear();
        assert!(attach(cards, &o, 0, id("sve-2"), true) > attach(cards, &o, 0, id("sve-5"), true));
    }
}
