use super::*;
use crate::game::tests::{announce as use_attack, battle, choose, en, id, resolve as pick, skip};

fn setup(card: &str, index: usize) -> Game<'static> {
    let mut g = battle(card, index);
    // A bulky target without Weakness or Resistance.
    g.seats[1].field[0] = en("me4-65");
    g
}

fn coins(g: &mut Game<'_>, n: usize, k: usize) {
    for seed in 0..100 {
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        if g.clone().heads(n) == k {
            return;
        }
    }
    unreachable!();
}

#[test]
fn openings_allow_exactly_the_marked_attacks_on_turn_one() {
    let mut g = setup("me1-105", 0);
    g.turn = 1;
    g.seats[0].deck = vec![id("sve-1"), id("sve-2")];
    use_attack(&mut g, 0);
    assert!(!g.legal().contains(&Action::Skip));
    pick(&mut g, 0, id("sve-2"));
    assert_eq!(g.seats[0].hand, [id("sve-2")]);
    assert!(g.seats[0].public_picks.is_empty());
    let mut g = setup("me2pt5-67", 0);
    g.turn = 1;
    g.seats[0].hand = vec![id("sve-5"); 2];
    use_attack(&mut g, 0);
    assert_eq!(g.seats[0].hand.len(), 5);
    assert_eq!(g.seats[0].discard, [id("sve-5"); 2]);
    let mut g = setup("me6-33", 1);
    g.turn = 1;
    g.seats[0].field[0].energy.push(id("sve-4"));
    g.seats[0].deck = vec![id("me5-84")];
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 1, .. })));
    use_attack(&mut g, 0);
    pick(&mut g, 0, id("me5-84"));
    assert!(g.seats[0].field[0].energy.contains(&id("me5-84")));
}
#[test]
fn before_damage_failure_and_base_override_are_decided_once() {
    for (start, damage) in [(0, 260), (10, 30)] {
        let mut g = setup("me1-94", 1);
        g.seats[1].field[0].damage = start;
        use_attack(&mut g, 1);
        assert_eq!(g.seats[1].field[0].damage, start + damage);
    }
    for (count, damage) in [(3, 0), (4, 220), (5, 220)] {
        let mut g = setup("me2-20", 0);
        g.seats[0].hand = vec![id("sve-2"); count];
        g.seats[0].hand.push(id("sve-4"));
        use_attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, damage);
        assert_eq!(g.seats[0].discard.len(), if count < 4 { 0 } else { 4 });
        assert!(g.seats[0].hand.contains(&id("sve-4")));
    }
    for n in [0, 1] {
        let mut g = setup("me5-67", 0);
        coins(&mut g, 1, n);
        use_attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 30 * n as u16);
        assert_eq!(g.seats[0].field[0].status.shield_until == 4, n == 1);
    }
}
#[test]
fn railgun_requires_the_named_special_energy_and_applies_its_bonus() {
    for (voltaic, damage) in [(false, 0), (true, 280)] {
        let mut g = setup("me5-26", 1);
        if voltaic {
            g.seats[0].field[0].energy[1] = id("me5-84");
        }
        use_attack(&mut g, 1);
        assert_eq!(g.seats[1].field[0].damage, damage);
    }
}
#[test]
fn impact_and_moving_to_bench_do_not_share_the_same_duration() {
    let mut g = setup("me1-51", 0);
    g.seats[1].hand.push(id("sve-1"));
    use_attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 10);
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 0, hand: 0 }));
    assert_eq!(g.seats[1].field[0].damage, 90);
    let mut g = setup("me4-39", 0);
    g.seats[1].hand.push(id("sve-1"));
    g.seats[1].field.push(en("sv9-30"));
    use_attack(&mut g, 0);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attach { slot: 0, .. })));
    assert!(g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attach { slot: 1, .. })));
    g.seats[1].switch(1);
    assert!(g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attach { slot: 1, .. })));
}
#[test]
fn stadium_loss_locks_only_the_opponents_stadium() {
    for owner in [0, 1] {
        let mut g = setup("me1-31", 0);
        g.stadium = Some((owner, id("me6-96")));
        g.stadium_partner = Some(id("me6-97"));
        g.seats[1].hand = vec![id("me6-98"), id("me5-84"), id("me6-99")];
        use_attack(&mut g, 0);
        assert_eq!(g.stadium.is_none(), owner == 1);
        assert_eq!(g.stadium_partner.is_none(), owner == 1);
        if owner == 1 {
            assert!(g.seats[owner]
                .discard
                .ends_with(&[id("me6-96"), id("me6-97")]));
        }
        assert_eq!(
            g.legal()
                .iter()
                .any(|a| matches!(a, Action::PairStadium { left: 0, right: 2 })),
            owner == 0
        );
        assert!(g
            .legal()
            .iter()
            .any(|a| matches!(a, Action::Attach { slot: 0, hand: 1 })));
    }
}
#[test]
fn chaos_lock_follows_the_player_and_the_wall_follows_the_active() {
    let mut g = setup("me6-45", 0);
    let backup = g.seats[0].field[0].clone();
    g.seats[0].field.push(backup);
    use_attack(&mut g, 0);
    assert!(g.blocks_damage(1));
    g.seats[0].switch(1);
    assert!(!g.blocks_damage(1));
    choose(&mut g, |a| *a == Action::End);
    assert_eq!(g.turn, 5);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 0, .. })));
}
#[test]
fn lowest_hp_chooses_between_both_fields_and_ignores_the_attacker() {
    let mut g = setup("me1-41", 0);
    g.seats[0].field[0].damage = 140;
    g.seats[0].field.push(en("sv5-44"));
    g.seats[1].field[0].damage = 220;
    g.seats[1].field.push(en("sv9-30"));
    use_attack(&mut g, 0);
    assert_eq!(
        g.legal(),
        [
            Action::Resolve { slot: 0, index: 1 },
            Action::Resolve { slot: 1, index: 0 }
        ]
    );
    pick(&mut g, 0, 1);
    assert_eq!(g.seats[1].prizes.len(), 5);
    assert_eq!(g.seats[0].field.len(), 1);
}
#[test]
fn counters_require_the_exact_ability_threshold_and_respect_mist() {
    for n in [12, 13] {
        let mut g = setup("me5-35", 0);
        g.seats[0].discard = (0..n)
            .map(|i| id(["me5-5", "me5-6", "me5-33", "me5-34"][i % 4]))
            .collect();
        g.seats[0].discard.push(id("sv9-30"));
        g.seats[1].field.push(en("sv9-30"));
        for u in &mut g.seats[1].field {
            u.damage = 30;
        }
        g.seats[1].field[1].energy.push(id("sv5-161"));
        use_attack(&mut g, 0);
        if n == 13 {
            pick(&mut g, 0, 0);
            assert_eq!(g.seats[1].field[0].damage, 30);
            pick(&mut g, 1, 0);
        }
        assert_eq!(g.seats[1].field[0].damage, if n == 13 { 120 } else { 30 });
        assert_eq!(g.seats[1].field[1].damage, 30);
    }
    let mut g = setup("me5-6", 0);
    g.seats[0].discard = vec![id("me5-5"); 6];
    use_attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 40);
}
#[test]
fn charge_attaches_at_most_one_per_benched_pokemon() {
    let mut g = setup("me1-60", 0);
    g.seats[0].field.extend([en("sv5-44"), en("sv9-30")]);
    g.seats[0].deck = vec![id("sve-5"); 3];
    use_attack(&mut g, 0);
    pick(&mut g, 2, id("sve-5"));
    assert_eq!(
        g.legal(),
        [
            Action::Resolve {
                slot: 1,
                index: id("sve-5")
            },
            Action::Skip
        ]
    );
    pick(&mut g, 1, id("sve-5"));
    skip(&mut g);
    assert_eq!(g.seats[0].deck.len(), 1);
}
#[test]
fn opponent_attaches_first_and_retains_private_hand_information() {
    let mut g = setup("me4-18", 0);
    g.seats[0].hand = vec![id("sve-1"); 4];
    g.seats[1].hand = vec![id("sve-4"), id("me5-84")];
    use_attack(&mut g, 0);
    assert_eq!(g.actor, 1);
    assert_eq!(
        g.legal(),
        [Action::Resolve { slot: 0, index: 0 }, Action::Skip]
    );
    pick(&mut g, 0, 0);
    skip(&mut g);
    assert_eq!(g.actor, 0);
    for _ in 0..3 {
        pick(&mut g, 0, 0);
    }
    assert_eq!(g.turn, 4);
    assert_eq!(g.seats[0].hand, [id("sve-1")]);
    assert_eq!(g.seats[1].field[0].energy, [id("sve-4")]);
}
#[test]
fn shapeshifter_uses_the_discarded_supporter_without_showing_the_foes_hand() {
    let mut g = setup("me1-20", 0);
    g.supported = true;
    let supporter = id("rsv10pt5-81");
    g.seats[0].deck = vec![id("sve-1"), id("sve-1"), id("sve-1"), supporter];
    g.seats[1].hand = vec![id("sve-4")];
    use_attack(&mut g, 0);
    assert!(g.observe().inspected_hand.is_empty());
    assert_eq!(
        g.legal(),
        [Action::Resolve {
            slot: 0,
            index: supporter
        }]
    );
    pick(&mut g, 0, supporter);
    assert_eq!(g.turn, 4);
    assert_eq!(g.seats[0].discard, [supporter]);
    assert_eq!(g.seats[0].hand, [id("sve-1"); 3]);
}
#[test]
fn skill_thief_requires_an_empty_hand_and_can_choose_noncopy_bench_moves() {
    let mut g = setup("me5-54", 0);
    g.seats[1].field[0] = en("me5-54");
    g.seats[1].field.push(en("sv9-30"));
    let mut blocked = g.clone();
    blocked.seats[0].hand.push(id("sve-1"));
    use_attack(&mut blocked, 0);
    assert_eq!(blocked.turn, 4);
    use_attack(&mut g, 0);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Resolve{slot,index:0} if *slot==id("me5-54"))));
    pick(&mut g, id("sv9-30"), 0);
    assert_eq!(g.turn, 4);
    assert_eq!(g.seats[1].field[0].damage, 40);
}
#[test]
fn snap_inspection_shuffles_only_the_selected_cards_and_limits_by_heads() {
    let mut g = setup("me4-71", 0);
    g.seats[1].hand = vec![id("sve-1"), id("sve-4"), id("sve-1")];
    assert!(g.observe().inspected_hand.is_empty());
    coins(&mut g, 3, 2);
    use_attack(&mut g, 0);
    assert_eq!(g.observe().inspected_hand.len(), 3);
    pick(&mut g, 0, id("sve-1"));
    assert_eq!(g.observe().inspected_hand.len(), 2);
    pick(&mut g, 0, id("sve-4"));
    assert_eq!(g.turn, 4);
    assert!(g.observe().inspected_hand.is_empty());
    assert_eq!(g.seats[1].hand[0], id("sve-1"));
    assert_eq!(g.seats[1].hand.len(), 2);
}
#[test]
fn lure_shrinks_the_revealed_window_after_each_pick() {
    let mut g = setup("me6-60", 0);
    let foe = &mut g.seats[1];
    foe.deck = vec![
        id("sv5-44"),
        id("sve-1"),
        id("sve-1"),
        id("sve-1"),
        id("sv9-30"),
        id("sv9-30"),
    ];
    use_attack(&mut g, 0);
    assert_eq!(g.seats[1].revealed_returns.len(), 5);
    pick(&mut g, 0, id("sv9-30"));
    pick(&mut g, 0, id("sv9-30"));
    assert_eq!(g.legal(), [Action::Skip]);
    skip(&mut g);
    assert_eq!(g.seats[1].field.len(), 3);
}
#[test]
fn all_energy_costs_discard_or_shuffle_before_choosing_a_target() {
    for (key, index, dmg, shuffle) in [("me2pt5-98", 1, 120, false), ("me3-55", 0, 220, true)] {
        let mut g = setup(key, index);
        g.seats[0].deck.clear();
        g.seats[1].field.push(en("me4-65"));
        let n = g.seats[0].field[0].energy.len();
        use_attack(&mut g, index);
        assert_eq!(g.seats[0].field[0].energy.len(), 0);
        assert_eq!(g.seats[0].discard.len(), if shuffle { 0 } else { n });
        assert_eq!(g.seats[0].deck.len(), if shuffle { n } else { 0 });
        pick(&mut g, 1, 0);
        assert_eq!(g.seats[1].field[1].damage, dmg);
    }
}

#[test]
fn special_conditions_and_exact_counters_are_independent_ko_gates() {
    for (key, index, damage, condition, ko) in [
        ("me1-86", 0, 50, true, false),
        ("me1-86", 0, 60, false, true),
        ("me1-86", 0, 70, false, false),
        ("me5-48", 1, 60, false, false),
        ("me5-48", 1, 0, true, true),
    ] {
        let mut g = setup(key, index);
        g.seats[1].field[0].damage = damage;
        g.seats[1].field[0].status.poisoned = condition;
        use_attack(&mut g, index);
        assert_eq!(
            g.seats[1].field.is_empty(),
            ko,
            "{key} {damage} {condition}"
        );
        assert_eq!(g.seats[0].prizes.len(), if ko { 3 } else { 6 });
    }
}
#[test]
fn protection_is_specific_to_the_attackers_ability_evolution_or_burn() {
    let mut g = setup("me4-33", 0);
    use_attack(&mut g, 0);
    assert!(!g.blocks_damage(1));
    g.seats[1].field[0] = en("me1-56");
    assert!(g.blocks_damage(1));
    let mut g = setup("me5-24", 0);
    use_attack(&mut g, 0);
    assert!(g.blocks_damage(1));
    g.seats[1].field[0] = en("sv9-30");
    assert!(!g.blocks_damage(1));
    let mut g = setup("me5-7", 1);
    use_attack(&mut g, 1);
    assert!(!g.blocks_damage(1));
    g.seats[1].field[0].status.burned = true;
    assert!(g.blocks_damage(1));
}
#[test]
fn effects_that_remove_tools_preserve_basic_energy_and_respect_mist() {
    let mut g = setup("me4-65", 0);
    let balloon = id("zsv10pt5-79");
    let basic = id("sve-4");
    let special = id("me5-84");
    let mist = id("sv5-161");
    g.seats[1].field.push(en("sv9-30"));
    for u in &mut g.seats[1].field {
        u.energy = vec![basic, special];
        u.tool = Some(balloon);
    }
    g.seats[1].field[1].energy.push(mist);
    use_attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].energy, [basic]);
    assert_eq!(g.seats[1].field[0].tool, None);
    assert_eq!(g.seats[1].field[1].tool, Some(balloon));
    assert_eq!(g.seats[1].field[1].energy, [basic, special, mist]);
    assert_eq!(g.seats[1].discard, [balloon, special]);
    let mut g = setup("me3-61", 0);
    g.seats[1].field[0].tool = Some(balloon);
    g.seats[1].field[0].energy.push(special);
    use_attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 20);
    assert_eq!(g.seats[1].field[0].status.special, None);
    assert_eq!(g.seats[1].field[0].energy, [special]);
    assert_eq!(g.seats[1].discard, [balloon]);
}
#[test]
fn typed_costs_extra_energy_and_rebound_are_counted_as_units() {
    let mut g = setup("me1-85", 1);
    g.seats[0].field[0].energy = vec![id("sve-7")];
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 1, .. })));
    g.seats[0].field[0].damage = 10;
    use_attack(&mut g, 1);
    assert_eq!(g.seats[1].field[0].damage, 130);
    let mut g = setup("me4-32", 0);
    g.seats[1].field.push(en("sv5-44"));
    g.seats[0].field[0]
        .energy
        .extend([id("sve-4"), id("sve-1")]);
    use_attack(&mut g, 0);
    assert_eq!(g.legal(), [Action::Resolve { slot: 1, index: 0 }]);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[1].field[0].damage, 120);
    assert_eq!(g.seats[1].discard, [id("sv5-44")]);
    let mut g = setup("me3-11", 1);
    g.seats[0].field[0].energy.push(id("sv6-166"));
    use_attack(&mut g, 1);
    assert_eq!(g.seats[0].field[0].energy, [id("sv6-166")]);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[1].field[0].damage, 90);
}
#[test]
fn assembled_legendary_stadium_enables_bench_damage() {
    for has_venue in [false, true] {
        let mut g = setup("me6-26", 1);
        if has_venue {
            g.stadium = Some((1, id("me6-98")));
            g.stadium_partner = Some(id("me6-99"));
        }
        g.seats[1].field.push(en("sv9-30"));
        use_attack(&mut g, 1);
        assert_eq!(g.seats[1].field[0].damage, 100);
        assert_eq!(g.seats[1].field[1].damage, if has_venue { 50 } else { 0 });
    }
}

#[test]
fn groudon_uses_the_assembled_stadium_for_its_damage_bonus() {
    for present in [false, true] {
        let mut g = setup("me6-53", 1);
        g.seats[0].hand = vec![id("me6-94"), id("me6-95")];
        if present {
            choose(&mut g, |a| matches!(a, Action::PairStadium { .. }));
        }
        use_attack(&mut g, 1);
        assert_eq!(g.seats[1].field[0].damage, if present { 270 } else { 100 });
    }
}

#[test]
fn optional_english_search_looks_only_after_the_player_agrees() {
    for key in [
        "sv5-127",
        "sv6-106",
        "sv9-68",
        "zsv10pt5-3",
        "zsv10pt5-36",
        "me2pt5-92",
        "me5-34",
        "me6-88",
    ] {
        let mut g = setup(key, 0);
        g.seats[0].deck = vec![id("sve-1"), id("sve-2")];
        use_attack(&mut g, 0);
        assert_eq!(
            g.legal(),
            [Action::Resolve { slot: 0, index: 0 }, Action::Skip],
            "{key}"
        );
        assert!(g.observe().searchable.is_empty());
        pick(&mut g, 0, 0);
        assert_eq!(g.observe().searchable.len(), 2);
        if matches!(key, "sv9-68" | "zsv10pt5-36" | "me2pt5-92") {
            assert_eq!(g.legal(), [Action::Skip]);
        } else {
            assert!(!g.legal().contains(&Action::Skip));
        }
    }
}
