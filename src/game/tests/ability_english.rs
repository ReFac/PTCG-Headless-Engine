//! Exercise the registered English revisions through real action choices.
//! These fixtures pin individual public board states and private hand/deck windows.
use super::{en as unit, use_power as power, *};
use Link::*;

fn board(own: &[&str], other: &[&str]) -> Game<'static> {
    let mut g = fixture();
    for (seat, names) in g.seats.iter_mut().zip([own, other]) {
        seat.field = names.iter().map(|k| unit(k)).collect();
    }
    g
}
fn legal_power(g: &Game<'_>, slot: usize) -> bool {
    g.legal()
        .iter()
        .any(|a| matches!(a,Action::Power{slot:i,..} if *i==slot))
}
fn place(g: &mut Game<'_>, hand: usize) {
    choose(g, |a| *a == Action::Place { hand })
}

#[test]
fn growth_counts_energy_units_not_physical_cards_and_solar_transfer_repeats() {
    let mut g = board(&["me1-3", "me1-10", "me1-10"], &["sv5-44"]);
    let grass = id("sve-1");
    g.seats[0].field[0].energy = vec![grass, grass];
    assert_eq!(g.quotes()[0].missing, 0);
    assert_eq!(g.quotes()[0].attached_units, 4);
    assert!(g.legal().contains(&Action::Retreat {
        slot: 1,
        pay: vec![0, 1]
    }));
    power(&mut g, 0);
    assert_eq!(g.quotes()[0].missing, 2);
    assert_eq!(g.seats[0].field[1].energy, [grass]);
    choose(&mut g, |a| {
        matches!(
            a,
            Action::Power {
                source: 1,
                target: 0,
                ..
            }
        )
    });
    assert_eq!(g.seats[0].field[0].energy, [grass, grass]);
    g.seats[0].field.truncate(1);
    assert_eq!(g.quotes()[0].missing, 2);
}

#[test]
fn starter_can_only_replace_first_active_and_can_be_declined_without_a_basic() {
    let mut g = fixture();
    g.turn = 0;
    g.phase = Phase::Setup;
    for p in &mut g.seats {
        p.field.clear()
    }
    g.seats[0].hand = vec![id("me1-28"), id("sv5-44")];
    assert!(g.legal().contains(&Action::Place { hand: 0 }));
    assert!(!g.legal().contains(&Action::Skip));
    place(&mut g, 1);
    assert!(!g.legal().contains(&Action::Place { hand: 0 }));
    g.seats[0].field.clear();
    g.seats[0].hand = vec![id("me1-28"); 7];
    let mut accept = g.clone();
    place(&mut accept, 0);
    assert_eq!(accept.seats[0].field[0].top(), id("me1-28"));
    skip(&mut g);
    assert!(g.seats[0].mulligans >= 1);
    assert_eq!(g.seats[0].hand.len(), 7);
    assert_eq!(g.seats[0].prizes.len(), 6);
}

#[test]
fn two_shared_limits_block_a_second_copy_but_declining_last_ditch_is_free() {
    let mut g = board(&["me1-104", "me1-104"], &["sv5-44"]);
    assert!(!legal_power(&g, 1));
    power(&mut g, 0);
    assert_eq!(g.seats[0].hand.len(), 2);
    g.seats[0].switch(1);
    assert!(!legal_power(&g, 0));
    g.seats[0].hand = vec![id("me3-62"); 3];
    g.seats[0].deck.push(id("me1-114"));
    place(&mut g, 0);
    assert!(g.observe().searchable.is_empty());
    skip(&mut g);
    place(&mut g, 0);
    resolve(&mut g, 0, 0);
    choose(&mut g, |a| {
        *a == Action::Pick {
            card: id("me1-114"),
        }
    });
    assert_eq!(g.seats[0].public_picks, [id("me1-114")]);
    place(&mut g, 0);
    assert_eq!(g.phase, Phase::Main);
}

#[test]
fn hand_evolution_powers_open_only_their_specific_deck_search() {
    for (base, evo, pick) in [
        ("me1-16", "me1-17", "me1-61"),
        ("me2pt5-11", "me2pt5-12", "me2pt5-14"),
    ] {
        let mut g = board(&[base], &["sv5-44"]);
        g.seats[0].hand = vec![id(evo)];
        g.seats[0].deck = vec![id(pick), id("sve-1")];
        choose(&mut g, |a| matches!(a, Action::Evolve { .. }));
        assert!(g.observe().searchable.is_empty());
        resolve(&mut g, 0, 0);
        assert_eq!(g.observe().searchable.len(), 2);
        assert_eq!(
            g.legal(),
            [
                Action::Resolve {
                    slot: 0,
                    index: id(pick)
                },
                Action::Skip
            ]
        );
        resolve(&mut g, 0, id(pick));
        assert_eq!(g.seats[0].field[1].stack, [id(pick)]);
        assert_eq!(g.seats[0].deck, [id("sve-1")]);
    }
    for (base, evo, draw) in [("me1-54", "me1-55", 2), ("me1-55", "me1-56", 3)] {
        let mut g = board(&[base], &["sv5-44"]);
        g.seats[0].hand = vec![id(evo)];
        choose(&mut g, |a| matches!(a, Action::Evolve { .. }));
        resolve(&mut g, 0, 0);
        assert_eq!(g.seats[0].hand.len(), draw);
    }
}

#[test]
fn spiteful_evolution_bypasses_age_but_not_first_turn_or_locks() {
    let mut g = board(&["me4-38"], &["sv5-44"]);
    g.seats[0].hand = vec![id("me4-39")];
    g.turn = 1;
    assert!(!legal_power(&g, 0));
    g.turn = 3;
    g.seats[0].field[0].entered = 3;
    g.seats[0].locks.evolve = 3;
    assert!(!legal_power(&g, 0));
    g.seats[0].locks.evolve = 0;
    power(&mut g, 0);
    assert_eq!(g.seats[0].field[0].stack, [id("me4-38"), id("me4-39")]);
    assert_eq!(g.seats[0].field[0].damage, 20);
}

#[test]
fn private_top_windows_never_replenish_or_shuffle_uninspected_cards_to_bottom() {
    let mut g = board(&["me6-79"], &["sv5-44"]);
    g.seats[0].deck = vec![
        id("me1-114"),
        id("me1-104"),
        id("sve-2"),
        id("sv5-44"),
        id("me1-3"),
        id("me1-28"),
        id("me1-10"),
        id("sv5-161"),
    ];
    assert!(g.observe().visible_top.is_empty());
    power(&mut g, 0);
    assert_eq!(g.observe().visible_top.len(), 6);
    assert!(g.observe().searchable.is_empty());
    resolve(&mut g, 0, 0);
    assert_eq!(g.seats[0].hand, [id("sv5-161")]);
    assert_eq!(g.seats[0].public_picks, [id("sv5-161")]);
    assert_eq!(&g.seats[0].deck[5..], &[id("me1-114"), id("me1-104")]);
    g.seats[0].hand = vec![id("me6-84")];
    g.seats[0].deck = vec![
        id("me1-114"),
        id("me1-104"),
        id("sve-3"),
        id("sve-2"),
        id("sv5-44"),
        id("sv5-161"),
    ];
    place(&mut g, 0);
    assert!(g.observe().visible_top.is_empty());
    resolve(&mut g, 1, 0);
    assert_eq!(g.observe().visible_top.len(), 4);
    assert!(!g.legal().contains(&Action::Resolve { slot: 1, index: 0 }));
    resolve(&mut g, 1, 2);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-2")]);
    assert_eq!(&g.seats[0].deck[3..], &[id("me1-114"), id("me1-104")]);
    g.seats[0].field[1] = unit("me1-63");
    g.seats[0].deck = vec![
        id("sve-1"),
        id("sve-3"),
        id("sve-2"),
        id("sv5-44"),
        id("sv5-161"),
    ];
    assert!(g.trigger_link(0, 1, true));
    assert!(g.observe().visible_top.is_empty());
    resolve(&mut g, 0, 0);
    assert_eq!(g.observe().visible_top.len(), 4);
    resolve(&mut g, 0, 2);
    assert_eq!(g.observe().visible_top.len(), 3);
    resolve(&mut g, 1, 2);
    assert_eq!(g.legal(), [Action::Skip]);
    skip(&mut g);
    assert_eq!(g.seats[0].deck.len(), 3);
}

#[test]
fn mega_requirements_match_element_and_attachment_zone() {
    let mut g = board(&["me2-18", "me2-7", "me2-82", "me2-62"], &["sv5-44"]);
    g.seats[0].hand = vec![id("sve-2"), id("sve-2"), id("me6-88")];
    g.seats[0].field[1].damage = 90;
    assert!((0..3).all(|i| !legal_power(&g, i)));
    g.seats[0].field.push(unit("me2-13"));
    assert!(legal_power(&g, 2));
    power(&mut g, 0);
    power(&mut g, 0);
    assert_eq!(g.seats[0].field[4].energy, [id("sve-2"); 2]);
    assert!(!g.attached);
    g.seats[0].field[4] = unit("me1-3");
    power(&mut g, 1);
    assert_eq!(g.seats[0].field[1].damage, 30);
    power(&mut g, 2);
    assert_eq!(g.seats[0].field[0].top(), id("me2-82"));
    g.seats[0].switch(3);
    assert_eq!(g.link_bonus(0), 0);
    g.seats[0].field[4] = unit("me2-56");
    assert_eq!(g.link_bonus(0), 120);
    assert!(!g.legal().contains(&Action::Place { hand: 0 }));
    g.seats[0].field[4] = unit("me1-104");
    place(&mut g, 0);
    assert_eq!(g.seats[0].field[5].top(), id("me6-88"));
}

#[test]
fn surge_and_generator_search_after_activation_only_and_charge_the_correct_unit() {
    let mut g = board(&["me2-68", "me2-62", "me2pt5-64"], &["sv5-44"]);
    let dark = id("sve-7");
    let bolt = id("sve-4");
    g.seats[0].deck = vec![dark, bolt, bolt, bolt];
    assert!(!legal_power(&g, 2));
    g.seats[0].played.push(id("me2pt5-185"));
    assert!(legal_power(&g, 2));
    assert!(g.observe().searchable.is_empty());
    power(&mut g, 0);
    let mut miss = g.clone();
    skip(&mut miss);
    assert_eq!(miss.seats[0].field[1].damage, 0);
    resolve(&mut g, 1, dark);
    assert_eq!(g.seats[0].field[1].energy, [dark]);
    assert_eq!(g.seats[0].field[1].damage, 20);
    power(&mut g, 2);
    resolve(&mut g, 2, bolt);
    resolve(&mut g, 2, bolt);
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].field[2].energy, [bolt, bolt]);
    assert_eq!(g.seats[0].deck, [bolt]);
}

#[test]
fn distinct_search_filters_reveal_only_cards_required_and_topdeck_after_shuffle() {
    let mut g = board(&["me4-51", "me2pt5-7", "me3-36", "me5-70"], &["sv5-44"]);
    let flower = id("me2pt5-3");
    let psychic = id("sve-5");
    let supporter = id("me1-114");
    g.seats[0].deck = vec![flower, psychic, psychic, psychic, supporter, id("sve-1")];
    power(&mut g, 3);
    choose(&mut g, |a| *a == Action::Pick { card: supporter });
    power(&mut g, 1);
    resolve(&mut g, 0, flower);
    power(&mut g, 2);
    resolve(&mut g, 0, psychic);
    resolve(&mut g, 0, psychic);
    assert_eq!(
        g.seats[0].public_picks,
        [supporter, flower, psychic, psychic]
    );
    power(&mut g, 0);
    assert!(!g.legal().contains(&Action::Skip));
    resolve(&mut g, 0, id("sve-1"));
    assert_eq!(g.seats[0].deck.last(), Some(&id("sve-1")));
    assert_eq!(g.seats[0].public_picks.len(), 4);
}

#[test]
fn team_requirements_remove_only_colorless_and_hand_threshold_rechecks_each_time() {
    let mut g = board(&["me6-35", "me6-54", "me6-48", "me6-85"], &["sv5-44"]);
    for (slot, missing) in [(0, 1), (1, 1), (2, 2), (3, 0)] {
        g.seats[0].field.swap(0, slot);
        assert_eq!(g.quotes()[0].missing, missing);
        g.seats[0].field.swap(0, slot);
    }
    g.seats[0].field.pop();
    assert_eq!(g.quotes()[0].missing, 3);
    g.seats[0].field[0] = unit("me3-12");
    assert_eq!(g.quotes()[0].missing, 4);
    g.seats[1].hand = vec![id("sve-2"); 4];
    assert_eq!(g.quotes()[0].missing, 1);
    g.seats[0].field[0] = unit("me6-47");
    g.seats[0].field[0].energy = vec![id("sve-5"); 2];
    g.seats[0].hand = vec![id("sve-2"); 9];
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Attack { .. })));
    g.seats[0].hand.push(id("sve-2"));
    assert!(g.legal().iter().any(|a| matches!(a, Action::Attack { .. })));
}

#[test]
fn rotom_can_hold_two_tools_then_chooses_one_after_adapter_disappears() {
    let mut g = board(&["sv8-61", "me2-29", "sv5-44"], &["sv5-44"]);
    let tool = id("sv5-159");
    g.seats[0].hand = vec![tool; 3];
    for _ in 0..2 {
        choose(&mut g, |a| matches!(a, Action::Equip { slot: 0, .. }))
    }
    assert!(!g.can_equip(0, 0));
    assert_eq!(g.retreat(0), 0);
    g.seats[0].field.remove(1);
    g.settle_main();
    assert_eq!(g.pending, Some(Pending::Ability(ToolRack, 1)));
    resolve(&mut g, 0, 0);
    assert_eq!(g.seats[0].discard, [tool]);
    assert_eq!(g.seats[0].field[0].tools().count(), 1);
}

#[test]
fn multi_hand_attachments_do_not_spend_the_normal_attachment() {
    let mut g = board(
        &["me2pt5-163", "me2pt5-175", "me6-21", "me6-31"],
        &["sv5-44"],
    );
    g.seats[0].hand = vec![id("sv5-161"), id("sve-2"), id("sve-4"), id("sve-2")];
    power(&mut g, 1);
    assert_eq!(g.seats[0].field[0].energy, [id("sv5-161")]);
    power(&mut g, 2);
    assert_eq!(g.seats[0].field[2].energy, [id("sve-2")]);
    assert_eq!(
        g.legal(),
        [
            Action::Resolve { slot: 2, index: 0 },
            Action::Resolve { slot: 3, index: 0 },
            Action::Skip
        ]
    );
    resolve(&mut g, 3, 0);
    assert_eq!(g.seats[0].field[3].energy, [id("sve-4")]);
    assert!(!g.attached);
    assert_eq!(g.seats[0].hand, [id("sve-2")]);
}

#[test]
fn switch_reactions_stack_counters_then_reload_and_transfer_only_matching_energy() {
    let mut g = board(
        &["me1-38", "me4-64"],
        &["me2-36", "me2pt5-101", "me2pt5-101"],
    );
    g.seats[0].hand = vec![id("sve-3"); 3];
    g.seats[0].field[0].energy = vec![id("sve-8"), id("sve-8"), id("sve-2")];
    g.seats[0].switch(1);
    assert!(g.offer_switched(false));
    assert_eq!(
        g.seats[0].field[0].status.special,
        Some(Condition::Confused)
    );
    assert_eq!(g.seats[0].field[1].damage, 40);
    resolve(&mut g, 1, 0);
    resolve(&mut g, 1, 0);
    assert_eq!(g.pending, Some(Pending::Ability(MetalRoad, 0)));
    resolve(&mut g, 1, 0);
    resolve(&mut g, 1, 0);
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].field[0].energy, [id("sve-8"); 2]);
    assert_eq!(
        g.seats[0].field[1].energy,
        [id("sve-2"), id("sve-3"), id("sve-3")]
    );
    assert_eq!(g.seats[0].hand, [id("sve-3")]);
    assert!(!g.attached);
    g.seats[0].switch(1);
    assert!(!g.offer_switched(false));
    g.seats[0].switch(1);
    assert!(!g.offer_switched(false));
}

#[test]
fn lustrous_assist_requires_mega_latias_moving_and_stops_on_request() {
    let mut g = board(&["sv5-44", "me1-101", "me1-100"], &["sv5-44"]);
    g.seats[0].field[0].energy = vec![id("sve-2"), id("sv5-161")];
    g.seats[0].switch(1);
    assert!(!g.offer_switched(false));
    g.seats[0].switch(2);
    assert!(g.offer_switched(false));
    resolve(&mut g, 1, 1);
    skip(&mut g);
    assert_eq!(g.seats[0].field[0].energy, [id("sv5-161")]);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-2")]);
    assert!(g.seats[0].field[2].used);
}

#[test]
fn exact_damage_ko_source_distinguishes_fragile_husk_and_concealment() {
    for (attacker, hit, taken) in [
        ("sv9-30", true, 0),
        ("sv9-30", false, 1),
        ("sv5-44", true, 1),
    ] {
        let mut g = board(&[attacker], &["me1-61", "sv5-44"]);
        g.seats[1].field[0].damage = 999;
        g.hit = hit.then_some((1, 0, false));
        if hit {
            g.mark_attack_damage(1, 0);
        }
        g.resolve_knockouts();
        assert_eq!(g.seats[0].prizes.len(), 6 - taken);
    }
    let mut g = board(&["sv9-30"], &["me2-56", "me2-56", "me2-62", "sv5-44"]);
    g.seats[1].field[0].damage = 999;
    g.seats[1].field[2].damage = 999;
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    g.bench_hits = 1 << 2;
    g.mark_attack_damage(1, 2);
    g.resolve_knockouts();
    // Mega Gengar ex gives up two and Seviper none, even with two copies.
    assert_eq!(g.seats[0].prizes.len(), 4);
}

#[test]
fn mentally_calm_blocks_only_opposing_diver_catch_before_the_knockout_is_committed() {
    for (mut g, water, target, huntail, milotic) in [
        (
            fixture(),
            id("sve-3"),
            unit("sv5-44"),
            unit("sv10-55"),
            unit("sv6-50"),
        ),
        (
            zh_fixture(),
            zh("基本水能量"),
            cn("cn-57baf167abc28a21"),
            cn("cn-c795b10cd48f9c4d"),
            cn("cn-b1498d4092287b37"),
        ),
    ] {
        g.seats[1].field = vec![target, huntail];
        g.seats[1].field[0].energy = vec![water; 2];
        for owner in [0, 1] {
            let mut g = g.clone();
            g.seats[owner].field.push(milotic.clone());
            g.strike_damage(0, 160, false);
            g.finish_turn();
            if owner == 1 {
                assert_eq!(g.pending, Some(Pending::Ability(DeepCatch, 0)));
                resolve(&mut g, 0, 0);
                assert_eq!(g.seats[1].hand, [water; 2]);
            } else {
                assert!(g.seats[1].hand.is_empty());
                assert_eq!(
                    g.seats[1].discard.iter().filter(|&&id| id == water).count(),
                    2
                );
            }
            assert_eq!(g.phase, Phase::Promote);
        }
    }
}

#[test]
fn mentally_calm_prevents_optional_energy_return_but_not_base_damage() {
    for (key, attack, base, paid) in [("sv8-11", 1, 80, 3), ("me4-22", 0, 120, 1)] {
        let mut g = battle(key, attack);
        g.seats[1].field[0] = unit("sv6-134");
        let mut locked = g.clone();
        locked.seats[1].field.push(unit("sv6-50"));
        let before = locked.seats[0].field[0].energy.clone();
        announce(&mut locked, attack);
        assert_eq!(locked.seats[1].field[0].damage, base);
        assert_eq!(locked.seats[0].field[0].energy, before);
        assert!(locked.seats[0].hand.is_empty());

        announce(&mut g, attack);
        resolve(&mut g, 0, 0);
        assert_eq!(g.seats[1].field[0].damage, base + 80);
        assert_eq!(g.seats[0].hand.len(), paid);
    }
}

#[test]
fn turtonator_cannot_discard_energy_already_returned_by_tuck_tail() {
    for locked in [false, true] {
        let mut g = battle("me3-62", 0);
        g.seats[0].field.push(unit("sv5-44"));
        g.seats[1].field[0] = unit("me3-17");
        if locked {
            g.seats[1].field.push(unit("sv6-50"));
        }
        announce(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 60);
        if locked {
            assert_eq!(g.pending, Some(Pending::Ability(ClawCounter, 0)));
            resolve(&mut g, 0, 0);
            assert_eq!(g.seats[0].discard.len(), 1);
            assert_eq!(g.seats[0].field[0].energy.len(), 2);
        } else {
            assert_eq!(g.phase, Phase::Promote);
            assert_eq!(g.seats[0].hand.len(), 4);
            assert!(g.seats[0].discard.is_empty());
        }
    }
}

#[test]
fn infinite_shadow_returns_the_whole_evolution_stack_only_on_attack_damage() {
    let stack = [id("me3-48"), id("me3-49"), id("me3-50")];
    for (slot, hit, locked) in [
        (0, true, false),
        (1, true, false),
        (0, false, false),
        (0, true, true),
    ] {
        let mut g = board(&["sv9-30"], &["me3-50", "sv5-44"]);
        if locked {
            g.seats[0].field.push(unit("sv6-50"));
        }
        let field = &mut g.seats[1].field;
        field.swap(0, slot);
        field[slot].stack = stack.to_vec();
        field[slot].energy = vec![id("sve-7")];
        field[slot].tool = Some(id("sv5-159"));
        if hit {
            g.strike_damage(slot, 160, false);
        } else {
            field[slot].damage = 160;
        }
        g.resolve_knockouts();
        for card in stack {
            assert_eq!(g.seats[1].hand.contains(&card), hit && !locked);
            assert_eq!(g.seats[1].discard.contains(&card), !hit || locked);
        }
        assert!(g.seats[1].discard.contains(&id("sve-7")));
        assert!(g.seats[1].discard.contains(&id("sv5-159")));
        assert_eq!(g.seats[0].prizes.len(), 5);
    }
}

#[test]
fn photon_cord_moves_two_matching_basics_to_one_bench_before_the_award() {
    let mut g = board(&["sv9-30"], &["me5-28", "sv5-44", "sv5-44"]);
    let bolt = id("sve-4");
    g.seats[1].field[0].energy = vec![bolt, bolt, bolt, id("sv5-161")];
    g.seats[1].field[0].damage = 999;
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    g.finish_turn();
    assert_eq!(g.actor, 1);
    assert_eq!(g.pending, Some(Pending::Ability(PhotonCord, 0)));
    assert!(!g.legal().contains(&Action::Skip));
    assert_eq!(g.seats[0].prizes.len(), 6);
    resolve(&mut g, 2, 0);
    assert_eq!(
        g.legal(),
        [Action::Resolve { slot: 2, index: 0 }, Action::Skip]
    );
    resolve(&mut g, 2, 0);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.phase, Phase::Promote);
    assert_eq!(g.seats[1].field[1].energy, [bolt, bolt]);
    assert!(g.seats[1].discard.contains(&bolt));
}

#[test]
fn flapping_has_two_timings_and_startling_drop_checks_source_and_turn() {
    let mut g = board(&["me2-53", "sv5-44"], &["sv5-44"]);
    g.seats[0].deck = vec![id("me4-63"); 20];
    g.seats[1].deck = vec![id("me4-63"); 4];
    assert!(g.trigger_link(0, 0, true));
    resolve(&mut g, 0, 0);
    assert_eq!(g.seats[1].deck.len(), 2);
    // Discarding two Ferrothorn triggers twice, never recursively.
    assert_eq!(g.seats[0].deck.len(), 4);
    g.mill_top(0, 1);
    assert_eq!(g.seats[1].deck.len(), 2);
    let mut g = board(&["sv5-44"], &["me2-53", "sv5-44"]);
    g.seats[1].field[0].damage = 999;
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    let before = g.seats[0].deck.len();
    g.finish_turn();
    assert_eq!(g.pending, Some(Pending::Ability(SandyFlapping, 0)));
    resolve(&mut g, 0, 0);
    assert_eq!(g.seats[0].deck.len(), before - 2);
    assert_eq!(g.phase, Phase::Promote);
}

#[test]
fn opposing_ability_immunity_and_attack_effect_immunity_leave_direct_damage_intact() {
    let mut g = board(
        &["me4-22", "me5-38"],
        &["me3-31", "me5-33", "me5-34", "me5-5", "me5-6", "me2-70"],
    );
    g.seats[0].hand.push(id("sve-3"));
    assert!(!g.protected(1, 0));
    assert!(!g.ability_target(1, 0));
    for slot in 1..=4 {
        assert!(g.protected(1, slot));
        assert!(!g.ability_target(1, slot));
    }
    assert!(g.ability_target(1, 5));
    assert!(g.protected(1, 5));
    assert_eq!(g.retreat(1), g.catalog.cards[id("me3-31")].stats().retreat);
    power(&mut g, 0);
    assert_eq!(g.seats[0].discard, [id("sve-3")]);
    assert_eq!(g.seats[1].field[5].damage, 60);
    g.hit_bench(1, 1, 10);
    assert_eq!(g.seats[1].field[1].damage, 10);
    g.seats[0].field[0] = unit("me3-31");
    g.seats[1].field[0] = unit("me4-52");
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    g.finish_turn();
    assert!(!g.seats[0].field[0].status.poisoned);
}

#[test]
fn feedback_counts_actual_grass_units_and_stacks_spiritomb_only_for_darkness() {
    let mut g = board(&["sv9-30"], &["me4-7", "me1-10", "me1-87", "me1-87"]);
    g.seats[1].field[0].energy = vec![id("sve-1"), id("sve-2")];
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    g.react_to_damage(1);
    assert_eq!(g.seats[0].field[0].damage, 60);
    g.seats[1].field[0] = unit("me2-62");
    g.react_to_damage(1);
    assert_eq!(g.seats[0].field[0].damage, 80);
    g.seats[0].field[0] = unit("me3-31");
    g.react_to_damage(1);
    assert_eq!(g.seats[0].field[0].damage, 0);
}

#[test]
fn defensive_auras_use_current_health_opposing_type_and_actual_energy_supply() {
    let mut g = board(&["sv9-30"], &["me2-22", "me3-24", "me3-24", "me6-52"]);
    g.seats[1].field[0].energy.push(id("sve-3"));
    assert_eq!(g.link_defense(1, 0), 80);
    assert_eq!(g.link_defense(1, 3), 60);
    g.seats[1].field[3].damage = 10;
    assert_eq!(g.link_defense(1, 3), 0);
    g.seats[0].field[0] = unit("me1-10");
    assert_eq!(g.link_defense(1, 0), 50);
    g.seats[1].field[2] = unit("me5-62");
    g.seats[0].field[0].energy.push(id("sve-1"));
    assert!(g.link_blocks(1, 0) && g.link_blocks(1, 1));
    g.seats[0].field[0].energy.push(id("sve-2"));
    assert!(!g.link_blocks(1, 0));
    g.seats[1].field.swap(0, 2);
    g.seats[0].field[0].energy.clear();
    assert!(!g.link_blocks(1, 0));
    g.seats[1].field[0] = unit("me3-45");
    let health = g.hp(1, 0);
    g.seats[1].field[0].energy = vec![id("sv5-161"); 2];
    assert_eq!(g.hp(1, 0), health + 150);
    g.seats[1].field[0] = unit("me2pt5-117");
    assert!(g.of_type(1, 0, Element::Psychic) && g.of_type(1, 0, Element::Fighting));
}

#[test]
fn attack_modifiers_track_prizes_and_hand_equality_before_weakness() {
    let mut g = board(&["me2pt5-148"], &["me1-24"]);
    g.seats[1].prizes.truncate(3);
    assert_eq!(g.link_bonus(0), 90);
    assert_eq!(g.link_penalty(0), 30);
    g.seats[0].field[0] = unit("me4-29");
    assert_eq!(g.link_bonus(0), 80);
    g.seats[0].hand.push(id("sve-4"));
    assert_eq!(g.link_bonus(0), 0);
    g.seats[0].field[0] = unit("me3-31");
    assert_eq!(g.link_penalty(0), 0);
}

#[test]
fn retreat_uses_one_coin_even_for_two_goodra_and_keeps_payment_on_tails() {
    let base = board(&["sv5-44", "sv5-44"], &["me4-68", "me4-68", "me5-38"]);
    assert_eq!(base.retreat(0), 2);
    let mut seen = [false; 2];
    for seed in 0..16 {
        let mut g = base.clone();
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        g.seats[0].field[0].energy = vec![id("sve-3"); 2];
        choose(&mut g, |a| matches!(a, Action::Retreat { .. }));
        assert_eq!(g.audit_coins().len(), 1);
        let heads = g.audit_coins()[0];
        seen[usize::from(heads)] = true;
        assert_eq!(g.seats[0].discard.len(), if heads { 2 } else { 0 });
        assert_eq!(g.seats[0].field[0].moved_active, heads);
        if !heads {
            assert_eq!(g.seats[0].field[0].energy.len(), 2)
        }
        assert!(g.retreated);
    }
    assert_eq!(seen, [true, true]);
    let mut g = base;
    g.seats[0].field[1] = unit("me6-82");
    assert_eq!(g.retreat(0), 0);
}

#[test]
fn heads_require_a_choice_and_tails_never_become_a_free_energy_action() {
    for key in ["me1-97", "me5-45", "me2pt5-15", "me6-57", "me3-14"] {
        let mut seen = [false; 2];
        for seed in 0..16 {
            let mut g = board(&[key], &["sv5-44", "sv9-30"]);
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            g.seats[1].field[0].energy = vec![id("sve-2"), id("sve-3")];
            g.seats[1].hand.push(id("sve-1"));
            if key == "me1-97" {
                assert!(g.trigger_link(0, 0, true));
                assert!(g.audit_coins().is_empty());
                resolve(&mut g, 0, 0);
            } else {
                power(&mut g, 0)
            }
            let heads = g.audit_coins()[0];
            seen[usize::from(heads)] = true;
            if !heads {
                assert_eq!(g.phase, Phase::Main);
                assert_eq!(g.seats[1].field[0].energy.len(), 2);
                assert_eq!(g.seats[1].hand.len(), 1);
            } else if key == "me3-14" {
                assert_eq!(g.seats[1].discard, [id("sve-1")]);
            } else {
                assert!(!g.legal().contains(&Action::Skip));
                if key == "me6-57" {
                    resolve(&mut g, 1, 0);
                    assert_eq!(g.seats[1].field[0].top(), id("sv9-30"));
                } else {
                    resolve(&mut g, 0, 1);
                    assert_eq!(g.seats[1].field[0].energy, [id("sve-2")]);
                    if key == "me2pt5-15" {
                        assert_eq!(g.seats[1].hand.last(), Some(&id("sve-3")))
                    } else {
                        assert_eq!(g.seats[1].discard, [id("sve-3")]);
                    }
                }
            }
        }
        assert_eq!(seen, [true, true]);
    }
}

#[test]
fn repeatable_gather_and_wash_obey_source_and_element_filters() {
    let mut g = board(&["sv5-44", "me2pt5-84", "me3-19"], &["sv5-44"]);
    g.seats[0].field[0].energy = vec![id("sve-3")];
    g.seats[0].field[2].energy = vec![id("sv5-161")];
    power(&mut g, 1);
    power(&mut g, 1);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-3"), id("sv5-161")]);
    power(&mut g, 2);
    assert!(!legal_power(&g, 2));
    assert_eq!(g.seats[0].field[1].energy, [id("sv5-161")]);
    assert_eq!(g.seats[0].field[0].energy, [id("sve-3")]);
}

#[test]
fn hand_bottom_costs_draw_counts_and_team_healing_are_ordered() {
    let mut g = board(
        &["me2pt5-53", "me4-13", "me6-28", "me3-9", "me2pt5-3"],
        &["sv5-44"],
    );
    g.seats[0].hand = vec![id("sve-2")];
    power(&mut g, 0);
    assert_eq!((g.seats[0].hand.len(), g.seats[1].hand.len()), (2, 1));
    power(&mut g, 1);
    assert_eq!(g.seats[0].hand.len(), 7);
    assert_eq!(g.seats[0].discard, [id("sve-2")]);
    power(&mut g, 2);
    let first = g.seats[0].hand[0];
    assert_eq!(g.seats[0].hand.len(), 8);
    resolve(&mut g, 0, 0);
    assert_eq!(g.seats[0].deck.first(), Some(&first));
    let foe = g.seats[1].hand[0];
    power(&mut g, 3);
    assert_eq!(g.seats[1].hand.len(), 4);
    assert_eq!(g.seats[1].deck.first(), Some(&foe));
    g.seats[0].field[0].damage = 20;
    g.seats[0].field[1].damage = 60;
    power(&mut g, 4);
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert_eq!(g.seats[0].field[1].damage, 30);
}

#[test]
fn shared_evolution_and_switch_handlers_preserve_who_chooses_the_replacement() {
    let mut g = board(
        &["me1-73", "me5-20", "me2pt5-152", "me6-17", "me5-68"],
        &["sv5-44", "sv9-30"],
    );
    g.seats[0].field[0].damage = 60;
    assert!(g.trigger_link(0, 1, true));
    resolve(&mut g, 0, 0);
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert!(g.trigger_link(0, 0, true));
    assert_eq!(g.actor, 0);
    resolve(&mut g, 1, 0);
    assert_eq!(g.seats[1].field[0].top(), id("sv9-30"));
    power(&mut g, 4);
    assert_eq!(g.seats[0].hand.len(), 1);
    power(&mut g, 3);
    assert_eq!(g.actor, 1);
    resolve(&mut g, 1, 0);
    assert_eq!(g.actor, 0);
    assert_eq!(g.seats[1].field[0].top(), id("sv5-44"));
    power(&mut g, 2);
    assert_eq!(g.seats[0].field[0].top(), id("me5-20"));
}

#[test]
fn shared_damage_reactions_award_no_choice_for_protected_attackers() {
    let mut g = board(&["sv9-30"], &["me3-17"]);
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    g.seats[0].field[0].energy = vec![id("sve-1"), id("sve-3")];
    let mut protected = g.clone();
    protected.seats[0].field[0].stack[0] = id("me3-31");
    protected.finish_turn();
    assert_eq!(protected.seats[0].field[0].energy.len(), 2);
    assert_eq!(protected.phase, Phase::Main);
    g.finish_turn();
    assert_eq!(g.actor, 1);
    assert!(!g.legal().contains(&Action::Skip));
    resolve(&mut g, 0, 1);
    assert_eq!(g.seats[0].discard, [id("sve-3")]);
    let mut g = board(&["sv9-30"], &["me2pt5-143", "sv5-44"]);
    g.seats[1].deck = vec![id("sve-3"), id("me1-104")];
    g.seats[1].field[0].damage = 999;
    g.hit = Some((1, 0, false));
    g.mark_attack_damage(1, 0);
    g.finish_turn();
    assert_eq!(g.actor, 1);
    assert_eq!(g.observe().searchable.len(), 2);
    assert!(!g.legal().contains(&Action::Skip));
    resolve(&mut g, 0, id("me1-104"));
    assert_eq!(g.seats[1].hand, [id("me1-104")]);
    assert_eq!(g.phase, Phase::Promote);
}

#[test]
fn shared_defense_flips_distinguish_fatal_and_nonfatal_damage() {
    for k in ["me2pt5-116", "me5-41", "me4-73"] {
        for seed in 0..12 {
            let mut g = board(&["sv5-44"], &[k]);
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            let hp = g.hp(1, 0);
            let rule = g.damage_rule(1, 0);
            let damage = rule.resolve(hp, false, &mut g.rng, &mut g.coins);
            assert_eq!(g.audit_coins().len(), 1);
            assert_eq!(
                damage,
                if !g.audit_coins()[0] {
                    hp
                } else if k == "me4-73" {
                    0
                } else {
                    hp - 10
                }
            );
            g.coins.events.clear();
            let rule = g.damage_rule(1, 0);
            rule.resolve(10, false, &mut g.rng, &mut g.coins);
            assert_eq!(g.audit_coins().len(), usize::from(k == "me4-73"));
        }
    }
}

#[test]
fn double_type_affects_live_filters_search_destinations_and_special_energy_triggers() {
    use crate::formula::Factor;
    let mut g = board(&["sv10-145", "me2pt5-117"], &["me5-33"]);
    let psychic = id("sve-5");
    let carbink = id("me2pt5-117");
    g.seats[0].deck = vec![psychic, carbink, id("me5-33")];
    assert_eq!(g.factor(0, Factor::OurFieldType(Element::Psychic)), 1);
    assert_eq!(g.factor(0, Factor::SharedType), 1);
    let filters =
        serde_json::from_value::<Vec<crate::environment::Requirement>>(serde_json::json!([
            {"count":{"zone":"bench","filter":{"element":"Psychic"}}},
            {"count":{"zone":"field","measure":"distinct_types"},"min":3}
        ]))
        .unwrap();
    assert!(g.requirements_met(0, &filters));
    power(&mut g, 0);
    resolve(&mut g, 1, psychic);
    skip(&mut g);
    g.seats[0].hand = vec![id("me3-88")];
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 1, .. }));
    assert_eq!(g.pending, Some(Pending::PsychicEnergy(2)));
    // The second Carbink has only its printed Fighting type while in the deck.
    assert!(!g.legal().contains(&Action::Resolve {
        slot: 0,
        index: carbink
    }));
    assert!(g.legal().contains(&Action::Resolve {
        slot: 0,
        index: id("me5-33")
    }));
    g.seats[0].field[1] = unit("sv5-44");
    assert!(!g.requirements_met(0, &filters));
}

#[test]
fn simultaneous_reactions_are_ordered_by_attacker_without_disclosing_search_targets() {
    // Miraidon and Pecharunt are hit by the same spread attack. Only their
    // owner may pick the Energy destination and the card for Final Chain.
    for first in 0..2 {
        let mut g = board(&["sv9-30"], &["me5-28", "me2pt5-143", "sv5-44"]);
        let bolt = id("sve-4");
        g.seats[1].field[0].energy.push(bolt);
        g.seats[1].deck = vec![id("sve-1"), id("sve-2")];
        g.strike_damage(0, 600, false);
        g.hit_bench(1, 1, 600);
        g.finish_turn();
        assert_eq!((g.actor, g.pending), (0, Some(Pending::KnockoutOrder)));
        assert_eq!(
            g.observe().knockout_effects,
            [(1, PhotonCord, 0), (1, GoldCoffin, 1)]
        );
        assert!(g.observe().searchable.is_empty());
        let mut copy = g.clone();
        copy.seats[1].deck = vec![bolt; 2];
        assert_eq!(
            serde_json::to_value(g.observe()).unwrap(),
            serde_json::to_value(copy.observe()).unwrap()
        );
        resolve(&mut g, 0, first);
        for item in [first, 1 - first] {
            assert_eq!(g.actor, 1);
            assert_eq!(g.seats[0].prizes.len(), 6);
            assert!(g.observe().knockout_effects.is_empty());
            if item == 0 {
                assert!(g.observe().searchable.is_empty());
                assert!(!g.legal().contains(&Action::Skip));
                resolve(&mut g, 2, 0);
            } else {
                assert_eq!(g.observe().searchable.len(), 2);
                resolve(&mut g, 0, id("sve-2"));
            }
        }
        assert_eq!(g.seats[0].prizes.len(), 4);
        assert_eq!(g.phase, Phase::Promote);
        assert_eq!(g.seats[1].field[0].energy, [bolt]);
        assert_eq!(g.seats[1].hand, [id("sve-2")]);
    }
}

#[test]
fn attachment_order_is_decided_before_any_knockout_and_never_replays_the_payment() {
    for heal_first in [false, true] {
        let mut g = board(&["sv9-107", "sv5-44"], &["sv5-104"]);
        g.seats[0].field[0].status.electrified_until = g.turn;
        g.seats[0].field[0].damage = 10;
        g.seats[0].hand = vec![id("sve-4")];
        choose(&mut g, |action| {
            matches!(action, Action::Attach { slot: 0, .. })
        });
        assert!(g.attached && g.seats[0].hand.is_empty());
        assert_eq!(g.seats[0].field[0].energy, [id("sve-4")]);
        assert_eq!(
            g.pending,
            Some(Pending::AttachmentOrder {
                owner: 0,
                slot: 0,
                remaining: [1, 1, 1],
                ending: false
            })
        );
        assert_eq!(g.legal().len(), 3);
        assert!(!g.legal().contains(&Action::Skip));
        if heal_first {
            resolve(&mut g, 0, 2);
            assert_eq!(g.phase, Phase::Promote);
            assert_eq!(g.seats[1].prizes.len(), 5);
            assert!(g.seats[0].discard.contains(&id("sve-4")));
        } else {
            resolve(&mut g, 0, 1);
            assert_eq!(g.seats[0].field[0].damage, 90);
            assert_eq!(g.seats[1].prizes.len(), 6);
            assert_eq!(g.legal().len(), 2);
            resolve(&mut g, 0, 0);
            assert_eq!(g.phase, Phase::Main);
            assert_eq!(g.seats[0].field[0].damage, 20);
            assert_eq!(g.seats[1].prizes.len(), 6);
            assert_eq!(g.seats[0].field[0].energy, [id("sve-4")]);
        }
    }
}

#[test]
fn teal_dance_finishes_drawing_before_auto_heal_and_two_gnawing_curses() {
    let mut g = board(&["sv9-107", "sv6-25"], &["sv5-104", "sv5-104"]);
    g.seats[0].hand = vec![id("sve-1")];
    g.seats[0].deck = vec![id("sve-2"), id("sve-3")];
    g.seats[0].field[1].damage = 10;
    power(&mut g, 1);
    assert_eq!(g.observe().hand, [id("sve-3")]);
    assert_eq!(
        g.pending,
        Some(Pending::AttachmentOrder {
            owner: 0,
            slot: 1,
            remaining: [2, 0, 1],
            ending: false
        })
    );
    resolve(&mut g, 1, 0);
    resolve(&mut g, 1, 2);
    assert_eq!(g.seats[0].field[1].damage, 20);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-1")]);
    assert_eq!(g.seats[0].deck, [id("sve-2")]);
    assert!(!g.attached && !legal_power(&g, 1));
    assert_eq!(g.phase, Phase::Main);
}
