use super::*;
use crate::game::tests::{
    announce, armed_cn, cn, end as pass, owned as count, resolve as pick, skip, zh, zh_catalog,
    zh_fixture,
};
use std::collections::BTreeSet;

fn ready(card: &str, attack: usize) -> Game<'static> {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed_cn(card, attack);
    g
}

fn has(g: &Game<'_>, which: usize) -> bool {
    g.legal()
        .iter()
        .any(|a| matches!(a,Action::Attack{attack,..} if *attack==which))
}

#[test]
fn homeward_chime_shuffles_the_whole_stack_even_when_milotic_blocks_happy_return() {
    let mut g = ready("cn-b76333365072ea2f", 1);
    g.seats[1].field.push(cn("cn-b1498d4092287b37"));
    let stack = [zh("波波"), zh("比比鸟"), zh("基本火能量"), zh("活力头带")];
    let ally = &mut g.seats[0].field[1];
    ally.stack = stack[..2].to_vec();
    ally.energy.push(stack[2]);
    ally.tool = Some(stack[3]);
    g.seats[0].deck = vec![zh("基本水能量")];
    let before = count(&g, 0);
    let mut blocked = g.clone();
    announce(&mut g, 1);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[0].field.len(), 1);
    assert!(g.seats[0].hand.is_empty());
    assert!(stack.iter().all(|id| g.seats[0].deck.contains(id)));
    assert_eq!(count(&g, 0), before);

    blocked.seats[0].field[0] = armed_cn("cn-4e6a80f170a0fb66", 0);
    let mut unlocked = blocked.clone();
    // A different Milotic with the same name does not prohibit returns.
    *unlocked.seats[1].field.last_mut().unwrap() = cn("cn-5a07d629523fc9f2");
    announce(&mut blocked, 0);
    assert_eq!(blocked.seats[0].field.len(), 2);
    assert_eq!(blocked.turn, 4);
    announce(&mut unlocked, 0);
    pick(&mut unlocked, 1, 0);
    assert_eq!(unlocked.seats[0].hand, stack);
}

#[test]
fn every_reviewed_attack_signature_includes_text_cost_and_damage() {
    let en = crate::game::tests::catalog();
    let zh = zh_catalog();
    for row in include_str!("../../../../data/effects/techniques.jsonl").lines() {
        let (id, i, name, _, c): (String, usize, String, String, Command) =
            serde_json::from_str(row).unwrap();
        let raw = en.source(&id).or_else(|| zh.source(&id)).unwrap();
        let mut m = raw["attacks"][i].clone();
        assert_eq!(m["name"], name);
        assert_eq!(
            crate::attacks::registered(&m),
            Some(Effect::Process(Execute(c))),
            "{id}"
        );
        for key in ["text", "damage", "cost"] {
            let old = m[key].take();
            assert!(crate::attacks::registered(&m).is_none(), "{id}");
            m[key] = old;
        }
    }
}
#[test]
fn stadium_and_steven_search_filter_targets_and_reveal_only_public_choices() {
    let mut g = ready("cn-5d4648140c28ef9a", 0);
    let stadium = zh("阻碍之塔");
    g.seats[0].deck = vec![stadium, zh("基本火能量"), stadium];
    assert!(g.observe().visible_top.is_empty());
    announce(&mut g, 0);
    assert_eq!(
        g.legal(),
        [
            Action::Resolve {
                slot: 0,
                index: stadium
            },
            Action::Skip
        ]
    );
    pick(&mut g, 0, stadium);
    assert_eq!(g.seats[0].hand, [stadium]);
    assert_eq!(g.seats[0].public_picks, [stadium]);
    let mut g = ready("cn-fa7a4d69ea6ce498", 0);
    let beldum = zh("大吾的铁哑铃");
    let skarmory = zh("大吾的盔甲鸟");
    g.seats[0].deck = vec![
        zh("大吾的金属怪"),
        zh("cn-984053263ac7bde3"),
        skarmory,
        beldum,
    ];
    announce(&mut g, 0);
    assert_eq!(g.legal().len(), 3);
    pick(&mut g, 0, skarmory);
    pick(&mut g, 0, beldum);
    assert_eq!(g.seats[0].field[2].top(), skarmory);
    assert_eq!(g.seats[0].field[3].top(), beldum);
    assert_eq!(g.seats[0].field[3].entered, 3);
}
#[test]
fn harden_uses_final_damage_and_expires_on_switch() {
    let mut g = ready("cn-6b8b04ef528bfb08", 0);
    announce(&mut g, 0);
    assert_eq!(g.current(), 1);
    g.strike_damage(0, 40, true);
    assert_eq!(g.seats[0].field[0].damage, 0);
    g.strike_damage(0, 50, true);
    assert_eq!(g.seats[0].field[0].damage, 50);
    g.seats[0].switch(1);
    g.seats[0].switch(1);
    assert_eq!(g.seats[0].field[0].status.harden, None);
}
#[test]
fn porygon_moves_one_opposing_energy_only_on_heads_and_obeys_mist() {
    let mut outcomes = BTreeSet::new();
    for seed in 0..16 {
        let mut g = ready("cn-bcd5abe915ddb9ee", 0);
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        let fire = zh("基本火能量");
        g.seats[1].field[0].energy = vec![fire];
        let before = count(&g, 1);
        let mut blocked = g.clone();
        blocked.seats[1].field[0].energy.push(zh("薄雾能量"));
        announce(&mut g, 0);
        announce(&mut blocked, 0);
        assert_eq!(g.audit_coins(), blocked.audit_coins());
        let heads = g.audit_coins()[0];
        outcomes.insert(heads);
        assert!(blocked.seats[1].field[1].energy.is_empty());
        if heads {
            assert_eq!(g.observe().energy_choices, [vec![0]]);
            assert_eq!(g.legal(), [Action::Resolve { slot: 1, index: 0 }]);
            pick(&mut g, 1, 0);
        }
        assert_eq!(g.seats[1].field[1].energy.len(), usize::from(heads));
        assert_eq!(count(&g, 1), before);
    }
    assert_eq!(outcomes.len(), 2);
}
#[test]
fn one_target_charge_stays_on_chosen_slot_and_paired_charge_caps_each_type() {
    let mut g = ready("cn-d9f011ea0d2d3ca4", 0);
    let fire = zh("基本火能量");
    let grass = zh("基本草能量");
    let bolt = zh("基本雷能量");
    g.seats[0].discard = vec![fire, grass, zh("夜光能量")];
    let before = count(&g, 0);
    announce(&mut g, 0);
    pick(&mut g, 1, fire);
    assert_eq!(
        g.legal(),
        [
            Action::Resolve {
                slot: 1,
                index: grass
            },
            Action::Skip
        ]
    );
    pick(&mut g, 1, grass);
    assert_eq!(g.seats[0].field[1].energy, [fire, grass]);
    assert_eq!(count(&g, 0), before);
    let mut g = ready("cn-7a36954b519cca63", 0);
    g.seats[0].deck = vec![grass, grass, grass, bolt, bolt, bolt];
    announce(&mut g, 0);
    pick(&mut g, 1, grass);
    pick(&mut g, 0, grass);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a,Action::Resolve{index,..} if *index==grass)));
    pick(&mut g, 1, bolt);
    pick(&mut g, 1, bolt);
    assert_eq!(g.seats[0].field[1].energy, [grass, bolt, bolt]);
    assert_eq!(g.seats[0].deck.len(), 2);
}
#[test]
fn summoned_unit_is_the_only_target_for_the_transfer() {
    let mut g = ready("cn-b757d095ca46d144", 0);
    let basic = zh("大吾的铁哑铃");
    g.seats[0].deck = vec![basic];
    announce(&mut g, 0);
    pick(&mut g, 0, basic);
    assert_eq!(g.legal(), [Action::Resolve { slot: 2, index: 0 }]);
    pick(&mut g, 2, 0);
    assert!(g.seats[0].field[0].energy.is_empty());
    assert_eq!(g.seats[0].field[2].energy.len(), 1);
}
#[test]
fn counters_are_bench_only_and_knockout_waits_for_all_assignments() {
    let mut g = ready("cn-182e5a40100e8d00", 0);
    g.seats[1].field[1].damage = 120;
    let mut protected = cn("cn-984053263ac7bde3");
    protected.energy.push(zh("薄雾能量"));
    g.seats[1].field.push(protected);
    announce(&mut g, 0);
    for _ in 0..5 {
        assert_eq!(g.seats[1].field.len(), 3);
        assert_eq!(g.legal(), [Action::Resolve { slot: 1, index: 0 }]);
        pick(&mut g, 1, 0)
    }
    assert_eq!(g.seats[1].field.len(), 2);
    assert_eq!(g.seats[1].field[0].damage, 110);
    assert_eq!(g.seats[1].field[1].damage, 0);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[1].last_damage_ko, 0);
}
#[test]
fn ordered_enemy_cards_are_private_until_commit_and_stay_in_the_selected_order() {
    let mut g = ready("cn-08bac96bf4207bb9", 0);
    let deck = [
        "基本钢能量",
        "基本草能量",
        "基本超能量",
        "基本雷能量",
        "基本水能量",
        "基本斗能量",
    ]
    .map(zh);
    g.seats[1].deck = deck.to_vec();
    assert!(g.observe().visible_top.is_empty());
    announce(&mut g, 0);
    assert_eq!(
        g.observe().visible_top,
        deck[1..].iter().rev().copied().collect::<Vec<_>>()
    );
    for _ in 0..4 {
        pick(&mut g, 0, 4)
    }
    assert!(g.observe().visible_top.is_empty());
    assert_eq!(g.seats[1].hand, [deck[1]]);
    assert_eq!(
        g.seats[1].deck,
        [deck[0], deck[2], deck[3], deck[4], deck[5]]
    );
}
#[test]
fn conditional_ko_and_poison_checkup_do_not_count_as_damage_knockouts() {
    let mut g = ready("cn-19e5f0a1a88f18a9", 0);
    announce(&mut g, 0);
    assert_eq!(g.seats[0].field[0].damage, 200);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[1].last_damage_ko, 0);
    let mut g = ready("cn-3c8e0d933b4a4599", 0);
    g.seats[1].field[0] = cn("cn-42cb5a13aea1c515");
    announce(&mut g, 0);
    assert_eq!(g.seats[1].field[0].status.poison_extra, 70);
    assert_eq!(g.seats[1].field[0].damage, 180);
    g.seats[1].field[0].status.apply(Condition::Poisoned);
    pass(&mut g);
    assert_eq!(g.seats[1].field[0].damage, 190);
}
#[test]
fn named_move_and_seat_restrictions_are_independent() {
    let mut g = ready("cn-34b06616825d9267", 1);
    assert!(!has(&g, 1));
    announce(&mut g, 0);
    pass(&mut g);
    assert!(has(&g, 1));
    pass(&mut g);
    pass(&mut g);
    assert!(!has(&g, 1));
    let mut g = ready("cn-410b1b0dc08cc26c", 0);
    assert!(!has(&g, 0));
    g.turn = 2;
    g.first = 1;
    assert!(has(&g, 0));
    let mut g = ready("cn-7f646adb730e9a63", 1);
    g.seats[1].field.push(cn("大吾的铁哑铃"));
    let before = count(&g, 1);
    announce(&mut g, 1);
    pick(&mut g, 2, 0);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[1].field.len(), 1);
    assert_eq!(count(&g, 1), before);
    pass(&mut g);
    assert!(!has(&g, 1));
    g.seats[0].switch(1);
    g.seats[0].switch(1);
    assert!(!has(&g, 1));
}
#[test]
fn empty_hand_does_not_pay_and_patrol_protects_the_deck() {
    let mut g = ready("cn-b7f3330f4dfc0fa4", 0);
    assert!(g.seats[0].hand.is_empty());
    announce(&mut g, 0);
    skip(&mut g);
    assert!(g.seats[0].hand.is_empty());
    let mut g = ready("cn-18b9f45948b6ac29", 0);
    g.seats[1].field[0].tool = Some(zh("巡逻帽"));
    let deck_len = g.seats[1].deck.len();
    announce(&mut g, 0);
    assert_eq!(g.seats[1].deck.len(), deck_len - 1);
    assert!(g.seats[1].discard.is_empty());
}
#[test]
fn both_active_stacks_return_before_promotions_and_owner_promotes_first() {
    let mut g = ready("cn-e21c64f7c1542417", 0);
    let before = [count(&g, 0), count(&g, 1)];
    announce(&mut g, 0);
    assert_eq!((g.actor, g.phase), (0, Phase::Promote));
    g.step(0).unwrap();
    assert_eq!((g.actor, g.phase), (1, Phase::Promote));
    g.step(0).unwrap();
    assert_eq!(g.turn, 4);
    assert_eq!([count(&g, 0), count(&g, 1)], before);
}
#[test]
fn self_shuffle_with_empty_bench_ends_in_empty_field_after_search() {
    let mut g = ready("cn-bc1c6ed8c563a7ec", 0);
    g.seats[0].field.truncate(1);
    let old = count(&g, 0);
    announce(&mut g, 0);
    assert_eq!(g.observe().boards[0].field.len(), 0);
    assert!(!g.legal().contains(&Action::Skip));
    let id = g.seats[0].deck[0];
    pick(&mut g, 0, id);
    skip(&mut g);
    assert_eq!(g.outcome().unwrap().reason, Reason::EmptyField);
    assert_eq!(count(&g, 0), old);
}

#[test]
fn direct_prizes_interrupt_the_attack_and_resume_the_correct_hand_effect() {
    let lucky = zh("cn-91ac4640e59f4c79");
    for (card, attack, shuffle) in [
        ("cn-c68b1a8271eb99ab", 1, false),
        ("cn-49b06ae7bdf4cd81", 0, true),
    ] {
        let mut g = ready(card, attack);
        g.enable_player(0, None).unwrap();
        g.seats[0].prizes[2] = lucky;
        if shuffle {
            g.seats[0].hand = vec![zh("基本火能量"); 30];
        }
        let before = g.seats[0].deck.len();
        announce(&mut g, attack);
        while matches!(g.pending, Some(Pending::Process(_))) {
            g.step(0).unwrap();
        }
        assert!(matches!(g.pending, Some(Pending::Claim { .. })));
        pick(&mut g, 0, 2);
        if shuffle {
            assert_eq!(g.seats[0].hand.len(), 30);
            assert_eq!(g.seats[0].prizes.len(), 6);
            pick(&mut g, 0, 4);
        }
        assert!(matches!(
            g.pending,
            Some(Pending::Ability(Link::LuckyPrize, _))
        ));
        assert!(!g.seats[0].hand.contains(&lucky));
        skip(&mut g);
        assert_eq!(g.turn, 4);
        assert_eq!(g.seats[0].prizes.len(), if shuffle { 4 } else { 5 });
        if shuffle {
            assert!(g.seats[0].hand.is_empty());
            assert_eq!(g.seats[0].deck.len(), before + 32);
        } else {
            assert_eq!(g.seats[0].hand, [lucky]);
        }
    }
}

#[test]
fn cursed_words_never_publishes_the_defenders_chosen_hand_cards() {
    let mut g = ready("cn-44bbad063c5e2799", 0);
    let fire = zh("基本火能量");
    let water = zh("基本水能量");
    g.seats[1].hand = vec![fire, water, fire, water];
    let mut other = g.clone();
    other.seats[1].hand.reverse();
    for game in [&mut g, &mut other] {
        announce(game, 0);
        for _ in 0..3 {
            assert_eq!(game.actor, 1);
            pick(game, 0, 0);
            assert!(game.seats[1].revealed_returns.is_empty());
        }
        assert_eq!(game.turn, 4);
        pass(game);
        assert_eq!(game.actor, 0);
    }
    assert_ne!(g.seats[1].hand, other.seats[1].hand);
    assert_eq!(
        serde_json::to_value(g.observe()).unwrap(),
        serde_json::to_value(other.observe()).unwrap()
    );
    // A text which actually instructs a reveal still creates a public record.
    let mut meowth = ready("cn-6449adeec28e0c2a", 0);
    meowth.seats[1].hand = vec![water];
    announce(&mut meowth, 0);
    assert_eq!(meowth.observe().boards[1].revealed_returns, [water]);
}

#[test]
fn optional_attack_search_is_a_private_commitment_before_looking() {
    let mut g = ready("cn-0360d1a16c4ce7c2", 0);
    g.seats[1].field[0] = cn("梦幻ex");
    let mut other = g.clone();
    other.seats[0].deck.fill(zh("基本水能量"));
    for v in [&mut g, &mut other] {
        announce(v, 0);
        assert_eq!(
            v.observe().actions,
            [Action::Resolve { slot: 0, index: 0 }, Action::Skip]
        );
        assert!(v.observe().searchable.is_empty());
    }
    assert_eq!(
        serde_json::to_value(g.observe()).unwrap(),
        serde_json::to_value(other.observe()).unwrap()
    );
    let mut decline = g.clone();
    let deck = decline.seats[0].deck.clone();
    skip(&mut decline);
    assert_eq!(decline.seats[0].deck, deck);
    assert_eq!(decline.turn, 4);
    pick(&mut g, 0, 0);
    assert_eq!(g.observe().searchable.len(), deck.len());
    assert!(!g.legal().contains(&Action::Skip));
    let mut reverse = g.clone();
    reverse.seats[0].deck.reverse();
    assert_eq!(
        serde_json::to_value(g.observe()).unwrap(),
        serde_json::to_value(reverse.observe()).unwrap()
    );
    pick(&mut g, 0, deck[0]);
    assert_eq!(g.seats[0].hand, [deck[0]]);
    assert!(g.observe().boards[0].public_picks.is_empty());
}

#[test]
fn unrestricted_search_requires_the_first_card_only_if_available() {
    let mut g = ready("cn-9e6c0ee6f15d8d53", 0);
    let fire = zh("基本火能量");
    let water = zh("基本水能量");
    g.seats[0].deck = vec![fire, water];
    let mut empty = g.clone();
    empty.seats[0].deck.clear();
    announce(&mut empty, 0);
    assert_eq!(empty.legal(), [Action::Skip]);
    announce(&mut g, 0);
    assert!(!g.legal().contains(&Action::Skip));
    pick(&mut g, 0, fire);
    assert!(g.legal().contains(&Action::Skip));
    skip(&mut g);
    assert_eq!(g.seats[0].hand, [fire]);
    assert!(g.seats[0].public_picks.is_empty());
    assert_eq!(g.seats[0].deck, [water]);

    let mut g = zh_fixture();
    g.seats[0].discard = vec![fire, water];
    g.resource_start(Take(
        Source::Discard,
        Filter::Any,
        Destination::Hand,
        2,
        true,
    ));
    assert!(!g.legal().contains(&Action::Skip));
    pick(&mut g, 0, water);
    assert!(g.legal().contains(&Action::Skip));
    skip(&mut g);
    assert_eq!(g.seats[0].hand, [water]);
    assert_eq!(g.seats[0].public_picks, [water]);
}

#[test]
fn amulet_of_hope_is_an_unrestricted_mandatory_search() {
    let mut g = zh_fixture();
    g.seats[1].field[0].tool = Some(zh("希望护身符"));
    g.strike_damage(0, 130, true);
    g.finish_turn();
    assert_eq!(g.actor, 1);
    assert!(matches!(
        g.pending,
        Some(Pending::Equipment(equipment::Event::Hope(_, 3)))
    ));
    assert!(!g.legal().contains(&Action::Skip));
    let id = g.seats[1].deck[0];
    pick(&mut g, 0, id);
    assert!(g.legal().contains(&Action::Skip));
    skip(&mut g);
    assert!(g.seats[1].public_picks.is_empty());
    assert_eq!(g.seats[1].hand, [id]);
}

#[test]
fn typed_discard_attack_minimum_depends_on_region() {
    for (mut g, may_skip) in [(zh_fixture(), false), (crate::game::tests::fixture(), true)] {
        let card = g
            .catalog
            .cards
            .iter()
            .position(|c| matches!(c.kind, Kind::Energy(Element::Water)))
            .unwrap();
        let cmd = Take(
            Source::Discard,
            Filter::Printed(Element::Water),
            Destination::Hand,
            2,
            true,
        );
        g.seats[0].discard = vec![card, card];
        g.resource_start(cmd);
        assert_eq!(g.legal().contains(&Action::Skip), may_skip);
        pick(&mut g, 0, card);
        assert!(g.legal().contains(&Action::Skip));
        skip(&mut g);
        assert_eq!(g.seats[0].discard, [card]);
    }
}

// Japanese Resolute Heart FAQ, Calamity Storm at 220 vs 230.
// Determine whether the hit was lethal while Lively Stadium is in play.
// A successful replacement leaves 10 HP after the Stadium is discarded.
#[test]
fn calamity_storm_checks_sturdy_against_the_pre_discard_hp() {
    for band in [false, true] {
        let mut g = ready("cn-19e5f0a1a88f18a9", 1);
        g.stadium = Some((1, zh("振奋竞技场")));
        g.seats[1].field[0] = cn("cn-cfbd2879ac292227");
        if band {
            g.seats[0].field[0].tool = Some(zh("活力头带"));
        }
        assert_eq!(g.hp(1, 0), 230);
        announce(&mut g, 1);
        let mut declined = g.clone();
        skip(&mut declined);
        assert!(declined.stadium.is_some());
        assert_eq!(
            declined.seats[1].field[0].damage,
            if band { 110 } else { 100 }
        );
        pick(&mut g, 0, 0);
        assert!(g.stadium.is_none());
        assert!(g.seats[1].discard.contains(&zh("振奋竞技场")));
        if band {
            assert_eq!(g.seats[0].prizes.len(), 6);
            assert_eq!(g.hp(1, 0), 200);
            assert_eq!(g.seats[1].field[0].damage, 190);
            assert_eq!(g.seats[1].field[0].history.hit_damage, 230);
        } else {
            assert_eq!(g.seats[0].prizes.len(), 4);
            assert_eq!(g.seats[1].last_damage_ko, 0);
            assert!(g.seats[1].discard.contains(&zh("cn-cfbd2879ac292227")));
        }
    }
}

#[test]
fn calamity_storm_does_not_reactivate_vitality_band_before_damage() {
    let mut g = ready("cn-19e5f0a1a88f18a9", 1);
    g.stadium = Some((0, zh("阻碍之塔")));
    g.seats[0].field[0].tool = Some(zh("活力头带"));
    g.seats[1].field[0] = cn("cn-cfbd2879ac292227");
    announce(&mut g, 1);
    pick(&mut g, 0, 0);
    assert!(g.stadium.is_none());
    assert_eq!(g.seats[1].field[0].history.hit_damage, 220);
    assert_eq!(g.seats[1].field[0].damage, 190);
    assert!(g.has_tool(0, 0, Tool::Vitality));
}
