//! Visible, pre-modifier damage for ordering search candidates. A target
//! away from slot zero is assumed to have been brought into the Active Spot.
use super::super::features;
use crate::{
    cards::{Card, Effect, Element, Kind},
    formula::Factor,
    game::{calculation::Rule, techniques::Technique, Observation, Unit},
    mechanics::Tool,
    special,
};

/// Moving a card from hand to the Bench changes these attacks even when
/// none of the attacker's own Energy changes. For these formulas a Basic
/// Energy goes into the field-wide pool regardless of who receives it.
pub(super) fn shared_fuel(effect: Effect) -> bool {
    matches!(
        effect,
        Effect::HandFuel(_)
            | Effect::BoardFuel(_)
            | Effect::HandPower
            | Effect::Scale(Factor::OurHand, _)
    )
}

/// `extra` is one prospective attachment from hand. For attacks with
/// optional discards, estimate the maximum available damage. The simulator
/// still chooses payments, checks attack legality and applies defenses.
pub(in crate::neural) fn estimate(
    cards: &[Card],
    o: &Observation<'_>,
    slot: usize,
    target: usize,
    index: usize,
    extra: Option<usize>,
) -> Option<u16> {
    base_damage(cards, o, slot, target, index, extra, false)
}

/// Energy Switch spends the Trainer from hand while relocating an Energy
/// already in play. Neither zone's count of Basic Energy cards changes.
pub(super) fn estimate_move(
    cards: &[Card],
    o: &Observation<'_>,
    slot: usize,
    target: usize,
    index: usize,
    id: usize,
) -> Option<u16> {
    base_damage(cards, o, slot, target, index, Some(id), true)
}

fn base_damage(
    cards: &[Card],
    o: &Observation<'_>,
    slot: usize,
    target: usize,
    index: usize,
    extra: Option<usize>,
    moving: bool,
) -> Option<u16> {
    use Effect::*;
    let a = o.actor;
    let (p, q) = (&o.boards[a], &o.boards[1 - a]);
    let (u, v) = (p.field.get(slot)?, q.field.get(target)?);
    let stats = cards[u.top()].stats();
    let m = stats.attacks.get(index)?;
    let base = m.damage;
    let extra_basic = !moving && extra.is_some_and(|id| matches!(cards[id].kind, Kind::Energy(_)));
    let hand = o.hand.len().saturating_sub(usize::from(extra.is_some()));
    let basics = |ids: &[usize]| {
        ids.iter()
            .filter(|&&id| matches!(cards[id].kind, Kind::Energy(_)))
            .count()
    };
    // Discarding a Basic Energy consumes a physical card. Energy-based
    // attacks instead count what each card provides on its current holder.
    let ours = || {
        let h = features::holder(cards, o, a, u);
        special::total_units(cards, &u.energy, h)
            + extra.map_or(0, |id| special::units(cards, id, h))
    };
    let theirs = |unit: &Unit| {
        special::total_units(cards, &unit.energy, features::holder(cards, o, 1 - a, unit))
    };
    let taken = 6usize.saturating_sub(q.prize_count);
    let benches = p.field.len() + q.field.len() - 2;
    let bonus = |n: u16, count: usize| base.saturating_add(n.saturating_mul(count as u16));
    Some(match m.effect {
        HandFuel(n) => n * basics(o.hand).saturating_sub(usize::from(extra_basic)) as u16,
        BoardFuel(n) => {
            n * (p.field.iter().map(|b| basics(&b.energy)).sum::<usize>()
                + usize::from(extra_basic)) as u16
        }
        HandPower => 10 * hand as u16,
        Ember => bonus(30, taken),
        Storm => bonus(50, taken),
        EnergyField => 60 * q.field.iter().map(theirs).sum::<usize>() as u16,
        EnergyBoth => bonus(30, ours() + theirs(v)),
        EnergyFoe => bonus(20, theirs(v)),
        EnergySnipe(n) => n * ours() as u16,
        Overcharge => {
            let crystal = stats.tera && p.active_tools.get(slot) == Some(&Some(Tool::Crystal));
            bonus(
                80,
                usize::from(ours() + usize::from(crystal) >= m.cost.len() + 2),
            )
        }
        BenchScale(n) => n * (p.field.len() - 1) as u16,
        Moon => bonus(20, benches),
        Revenge | Avenge if p.last_damage_ko > 0 && p.last_damage_ko + 1 == o.turn => bonus(90, 1),
        ExWave if cards[v.top()].stats().prizes > 1 => 50,
        Chill if cards[v.top()].stats().element == Element::Fighting => bonus(30, 1),
        NeedsStadium if o.stadium.is_none() => 0,
        Lunar
            if !p
                .field
                .iter()
                .enumerate()
                .any(|(i, b)| i != slot && matches!(cards[b.top()].name.as_str(),"Lunatone" | "月石")) =>
        {
            0
        }
        Counters(n) => bonus(n, usize::from(u.damage / 10)),
        Process(Technique::Wounded(n)) => base.saturating_sub(n.saturating_mul(u.damage / 10)),
        Process(Technique::Switched(n)) if slot != 0 || u.moved_active => bonus(n, 1),
        Tail => u.damage.saturating_mul(2),
        Aim(n) | Volley(n) => n,
        Snipe => 100,
        Calculated(Rule::MinusEnergy(n)) => base.saturating_sub(n.saturating_mul(theirs(v) as u16)),
        Scale(Factor::TheirCounters, n) => bonus(n, usize::from(v.damage / 10)),
        Scale(Factor::TheirPrizesTaken, n) => bonus(n, taken),
        Scale(Factor::TheirActiveEnergy, n) => bonus(n, theirs(v)),
        Scale(Factor::OurEnergy, n) => bonus(n, ours()),
        Scale(Factor::BothActivesEnergy, n) => bonus(n, ours() + theirs(v)),
        Scale(Factor::OurHand, n) => bonus(n, hand),
        // A quote for the current active pair can be stale after a switch
        // or an attachment. Do not reuse it in a hypothetical position.
        Scale(..) | Calculated(Rule::Bonus(..) | Rule::Minus(_) | Rule::Recycle(..))
            if slot == 0 && target == 0 && extra.is_none() =>
        {
            o.attack_info.get(index)?.scaled_damage?
        }
        Scale(..)
        | Calculated(_)
        | Copy
        | Chain(_)
        | CoinRequired
        | CoinBonus(_)
        | FlipDamage(..)
        | Process(Technique::Inspect(_) | Technique::Execute(_)) => return None,
        _ => base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::tests::{catalog, zh_catalog},
        links::Link,
        mechanics::Power,
        Action, Catalog, Deck, Game,
    };

    fn setup(c: &'static Catalog, data: &str) -> Game<'static> {
        let deck: Deck = serde_json::from_str(data).unwrap();
        let mut g = Game::new(c, [&deck; 2], 57, 1024).unwrap();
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

    fn id(name: &str) -> usize {
        zh_catalog()
            .cards
            .iter()
            .position(|c| c.name == name || c.id == name)
            .unwrap()
    }

    #[test]
    fn basic_fuel_counts_cards_in_the_correct_zone_after_attaching_or_moving() {
        let g = setup(zh_catalog(), include_str!("../../../decks/zh-CN-fire.json"));
        let mut o = g.observe();
        let cards = &zh_catalog().cards;
        let (gold, gold_i) = (id("cn-f6e2ca2ea245db46"), 0);
        let (bolt, bolt_i) = (id("cn-69d944837089b91f"), 1);
        let grass = id("基本草能量");
        let mist = id("薄雾能量");
        let hand = [grass, grass, mist];
        o.hand = &hand;
        let mut field = vec![o.boards[o.actor].field[0].clone(); 2];
        field[0].stack = vec![gold];
        field[1].stack = vec![bolt];
        field[0].energy = vec![grass, mist];
        field[1].energy = vec![grass, grass];
        o.boards[o.actor].field = &field;
        o.boards[o.actor]
            .active_powers
            .push(Some(Power::Link(Link::WildGrowth)));
        for (extra, gold_damage, bolt_damage) in [
            (None, 100, 210),
            (Some(grass), 50, 280),
            (Some(mist), 100, 210),
        ] {
            assert_eq!(estimate(cards, &o, 0, 0, gold_i, extra), Some(gold_damage));
            assert_eq!(estimate(cards, &o, 1, 0, bolt_i, extra), Some(bolt_damage));
        }
        assert_eq!(estimate_move(cards, &o, 0, 0, gold_i, grass), Some(100));
        assert_eq!(estimate_move(cards, &o, 1, 0, bolt_i, grass), Some(210));
    }

    #[test]
    fn ember_uses_the_opponents_prizes_and_energy_both_tracks_the_new_target() {
        let g = setup(zh_catalog(), include_str!("../../../decks/zh-CN-fire.json"));
        let mut o = g.observe();
        let cards = &zh_catalog().cards;
        let (fire, fire_i) = (id("cn-fa60a2af59316ccf"), 0);
        let (leaf, leaf_i) = (id("cn-d2b33edd547bc73a"), 0);
        let grass = id("基本草能量");
        let mut us = vec![o.boards[o.actor].field[0].clone(); 2];
        us[0].stack = vec![fire];
        us[1].stack = vec![leaf];
        us[1].energy = vec![grass];
        let mut them = vec![o.boards[1 - o.actor].field[0].clone(); 2];
        them[1].energy = vec![grass];
        o.boards[o.actor].field = &us;
        o.boards[1 - o.actor].field = &them;
        o.boards[1 - o.actor]
            .active_powers
            .push(Some(Power::Link(Link::WildGrowth)));
        o.boards[1 - o.actor].prize_count = 2;
        assert_eq!(estimate(cards, &o, 0, 0, fire_i, None), Some(300));
        let base = cards[leaf].stats().attacks[leaf_i].damage;
        assert_eq!(estimate(cards, &o, 1, 0, leaf_i, None), Some(base + 30));
        assert_eq!(
            estimate(cards, &o, 1, 1, leaf_i, Some(grass)),
            Some(base + 120)
        );
    }

    #[test]
    fn damage_that_requires_inspecting_an_opposing_hand_stays_unknown() {
        let g = setup(catalog(), include_str!("../../../decks/en-fire.json"));
        let mut o = g.observe();
        let cards = &catalog().cards;
        let id = cards.iter().position(|c| c.id == "me2pt5-13").unwrap();
        assert_eq!(
            cards[id].stats().attacks[1].effect,
            Effect::Calculated(Rule::InspectEnergy(80))
        );
        let mut field = o.boards[o.actor].field.to_vec();
        field[0].stack = vec![id];
        o.boards[o.actor].field = &field;
        for count in [1, 8] {
            o.boards[1 - o.actor].hand_count = count;
            assert_eq!(estimate(cards, &o, 0, 0, 1, None), None);
        }
    }
}
