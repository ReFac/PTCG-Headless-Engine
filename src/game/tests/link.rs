use super::{announce as attack, use_power as activate, *};

fn powers(g: &Game<'_>, i: usize) -> Vec<Action> {
    g.legal()
        .into_iter()
        .filter(|a| matches!(a,Action::Power{slot,..} if *slot==i))
        .collect()
}

#[test]
fn registered_powers_compile_and_are_bound_to_exact_revisions() {
    let chinese = zh_catalog();
    for row in include_str!("../../../data/effects/abilities.tsv").lines() {
        let key = row.split_once('\t').unwrap().0;
        let cat = if key.starts_with("cn-") {
            chinese
        } else {
            catalog()
        };
        let c = cat
            .lookup(key)
            .unwrap_or_else(|| panic!("{key}: {:?}", cat.exclusion(key)));
        assert!(matches!(c.stats().power, Some(Power::Link(_))));
        let mut raw = cat.source(key).unwrap().clone();
        raw["abilities"][0]["text"] = "unknown additional condition".into();
        assert_eq!(
            Catalog::parse(&raw.to_string()).unwrap().exclusion(key),
            Some("revision_mismatch")
        )
    }
}
#[test]
fn team_health_is_unique_and_loss_triggers_cascading_knockouts() {
    let mut g = fixture();
    g.seats[0].field.extend([en("sv9-37"), en("sv9-37")]);
    assert_eq!(g.hp(0, 0), 150);
    g.seats[0].field[0].damage = 110;
    g.seats[0].field[1].damage = 180;
    g.settle_main();
    assert_eq!(g.hp(0, 0), 150);
    assert_eq!(g.seats[1].prizes.len(), 5);
    g.seats[0].field[1].damage = 180;
    g.settle_main();
    assert_eq!(g.seats[1].prizes.len(), 3);
    assert_eq!(g.outcome().unwrap().winner, Some(1));
}
#[test]
fn bench_silence_hits_only_benched_stage_twos_on_both_sides() {
    let mut g = fixture();
    for p in &mut g.seats {
        p.field.extend([en("sv9-37"), en("sv5-114")]);
    }
    g.seats[1].field.push(en("sv8-107"));
    for a in 0..2 {
        assert_eq!(g.power(a, 1), None);
        assert_eq!(g.link(a, 2), Some(Link::MetalMaker));
    }
    g.seats[0].switch(1);
    assert_eq!(g.link(0, 0), Some(Link::TeamHealth));
    g.seats[1].switch(3);
    assert_eq!(g.link(1, 1), Some(Link::TeamHealth));
}
#[test]
fn energy_can_change_attack_bonus_and_survival_at_once() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-a0339c31c02e86f3");
    assert_eq!((g.hp(0, 0), g.bonus_damage(0)), (130, 0));
    g.seats[0].field[0].energy.push(zh("夜光能量"));
    g.seats[0].field[0].damage = 180;
    assert_eq!((g.hp(0, 0), g.bonus_damage(0)), (230, 100));
    g.seats[0].hand = vec![zh("薄雾能量")];
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 0, .. }));
    assert_eq!(g.phase, Phase::Promote);
    assert_eq!(g.seats[1].prizes.len(), 5);
    assert_eq!(g.seats[0].discard.len(), 3);
}
#[test]
fn trio_requires_both_live_partners_and_does_not_spend_normal_attachment() {
    let mut g = fixture();
    g.seats[0].field = vec![en("me55-18"), en("me55-11"), en("me55-11")];
    g.seats[0].hand = vec![id("sve-3"), id("sve-3")];
    g.seats[1].field.push(en("me55-55"));
    assert!(powers(&g, 0).is_empty());
    g.seats[0].field[2] = en("me55-55");
    activate(&mut g, 0);
    assert!(!g.attached && powers(&g, 0).is_empty());
    assert_eq!(g.seats[0].field[0].energy, [id("sve-3")]);
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 0, .. }));
    assert_eq!(g.seats[0].field[0].energy.len(), 2)
}
#[test]
fn damage_to_all_uses_active_weakness_and_separate_bench_protection() {
    let mut g = fixture();
    g.seats[0].field[0] = en("me55-18");
    g.seats[0].field[0].energy = vec![id("sve-3"); 3];
    g.seats[1]
        .field
        .extend([en("sv9-30"), en("sv6-20"), en("sv8pt5-67")]);
    attack(&mut g, 0);
    assert_eq!(g.observe().boards[1].counters, [5, 2, 0, 2]);
}
#[test]
fn pair_changes_both_sides_weakness_without_stacking() {
    let mut g = fixture();
    g.seats[1].field.push(en("me55-4"));
    assert_eq!(g.weakness_factor(), 2);
    g.seats[1].field.extend([en("sv6-9"), en("me55-4")]);
    assert_eq!(g.weakness_factor(), 3);
    g.seats[0].field[0].energy.push(id("sve-3"));
    attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 60)
}
#[test]
fn pulse_distinguishes_hand_power_and_discard_and_does_not_stack() {
    let mut g = zh_fixture();
    g.seats[1]
        .field
        .extend([cn("cn-85781a15b37b99f9"), cn("cn-85781a15b37b99f9")]);
    g.seats[0]
        .field
        .extend([cn("cn-35ed49a23c1b8d2a"), cn("cn-97915fb8e499e5ca")]);
    g.seats[0].hand = vec![zh("基本超能量"), zh("基本草能量")];
    g.seats[0].discard = vec![zh("基本雷能量")];
    assert_eq!(g.pulse(0), 0);
    g.seats[1].field.push(cn("正电拍拍"));
    activate(&mut g, 2);
    assert_eq!((g.seats[0].field[1].damage, g.seats[0].hand.len()), (20, 3));
    activate(&mut g, 3);
    assert_eq!(g.seats[0].field[1].damage, 20);
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 1, .. }));
    assert_eq!(g.seats[0].field[1].damage, 40)
}
#[test]
fn lunar_cycle_shares_a_limit_and_requires_a_basic_payment_and_partner() {
    let mut g = fixture();
    g.seats[0].field.extend([en("me1-74"), en("me1-74")]);
    g.seats[0].hand = vec![id("sve-6"); 2];
    assert!(powers(&g, 1).is_empty());
    g.seats[0].field[0] = en("me1-75");
    g.seats[0].hand = vec![id("sv5-162")];
    assert!(powers(&g, 1).is_empty());
    g.seats[0].hand = vec![id("sve-6"); 2];
    activate(&mut g, 1);
    assert_eq!(g.seats[0].discard, [id("sve-6")]);
    assert_eq!(g.seats[0].hand.len(), 4);
    assert!(powers(&g, 2).is_empty());
    g.seats[0].field[0].energy.push(id("sve-6"));
    attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 70);
}
#[test]
fn metal_maker_uses_only_the_original_four_and_bottoms_the_rest() {
    let mut g = fixture();
    g.seats[0].field.push(en("sv5-114"));
    let m = id("sve-8");
    let w = id("sve-3");
    let f = id("sve-2");
    g.seats[0].deck = vec![m, m, w, f, m];
    assert!(g.observe().visible_top.is_empty());
    activate(&mut g, 1);
    assert_eq!(g.observe().visible_top, [m, f, w, m]);
    resolve(&mut g, 0, 0);
    assert_eq!(g.observe().visible_top, [f, w, m]);
    resolve(&mut g, 1, 2);
    assert_eq!(g.legal(), vec![Action::Skip]);
    g.step(0).unwrap();
    assert_eq!(g.seats[0].deck.last(), Some(&m));
    assert!(g.seats[0].field.iter().all(|u| u.energy == [m]));
    assert!(g.observe().visible_top.is_empty());
}
#[test]
fn dual_search_limits_types_and_has_no_premature_reveal() {
    let mut g = fixture();
    g.seats[0].field.push(en("sv10-145"));
    let m = id("sve-8");
    let p = id("sve-5");
    g.seats[0].deck = vec![m, p, m, id("sve-1")];
    assert!(g.observe().searchable.is_empty());
    activate(&mut g, 1);
    assert_eq!(g.observe().searchable.len(), 4);
    assert!(!g.legal().contains(&Action::Resolve { slot: 0, index: p }));
    resolve(&mut g, 1, m);
    assert_eq!(
        g.legal(),
        [Action::Resolve { slot: 1, index: p }, Action::Skip]
    );
    resolve(&mut g, 1, p);
    assert_eq!(g.seats[0].field[1].energy, [m, p]);
    assert_eq!(g.phase, Phase::Main);
    assert!(powers(&g, 1).is_empty());
}
#[test]
fn dig_acceptance_precedes_inspection_and_skip_does_not_shuffle() {
    let mut g = fixture();
    let f = id("sve-6");
    g.seats[0].hand = vec![id("sv5-85")];
    g.seats[0].deck = vec![f, f, id("sve-1"), f, f];
    choose(&mut g, |a| matches!(a, Action::Place { .. }));
    assert!(g.observe().searchable.is_empty());
    let mut skipped = g.clone();
    skip(&mut skipped);
    assert_eq!(g.seats[0].deck, skipped.seats[0].deck);
    resolve(&mut g, 0, 0);
    assert_eq!(g.observe().searchable.len(), 5);
    for _ in 0..3 {
        resolve(&mut g, 0, f)
    }
    assert_eq!(g.seats[0].discard, [f; 3]);
    assert_eq!(g.phase, Phase::Main);
}

#[test]
fn first_turn_search_is_a_narrow_exception_and_does_not_loosen_normal_attacks() {
    let mut g = fixture();
    g.turn = 1;
    g.seats[0].field[0] = en("sv6-9");
    g.seats[0].field[0].energy = vec![id("sve-1"); 2];
    let legal = g.legal();
    assert!(legal
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 0, .. })));
    assert!(!legal
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 1, .. })));
    attack(&mut g, 0);
    assert_eq!(g.search, Some((Trainer::FindBasic, 2)));
    choose(&mut g, |a| *a == Action::StopSearch);
    assert_eq!(g.turn, 2);
}
#[test]
fn partner_can_come_and_go_before_early_evolution() {
    let mut g = fixture();
    g.turn = 1;
    g.seats[0].field[0] = en("rsv10pt5-8");
    g.seats[0].field[0].entered = 1;
    g.seats[0].hand = vec![id("rsv10pt5-9")];
    let action = Action::Evolve { slot: 0, hand: 0 };
    assert!(!g.legal().contains(&action));
    g.seats[0].field.push(en("zsv10pt5-9"));
    assert!(g.legal().contains(&action));
    g.seats[0].field.pop();
    assert!(!g.legal().contains(&action));
}
#[test]
fn repeated_energy_power_filters_by_affiliation_and_never_takes_special_cards() {
    let mut g = fixture();
    g.seats[0].field.extend([en("sv9-53"), en("sv9-52")]);
    g.seats[0].hand = vec![id("sve-4"), id("sve-4"), id("sv5-162")];
    assert_eq!(powers(&g, 1).len(), 2);
    choose(&mut g, |a| {
        matches!(
            a,
            Action::Power {
                slot: 1,
                target: 2,
                ..
            }
        )
    });
    assert_eq!(powers(&g, 1).len(), 2);
    activate(&mut g, 1);
    assert!(powers(&g, 1).is_empty() && !g.attached);
    assert_eq!(g.seats[0].hand, [id("sv5-162")])
}
#[test]
fn ace_lock_is_a_physical_tool_condition_even_when_its_effect_is_suppressed() {
    let mut g = fixture();
    g.seats[1].field.push(en("sv6pt5-40"));
    g.seats[0].hand = vec![id("sv8-191"), id("sv7-142"), id("sve-3")];
    let ok = |g: &Game<'_>| {
        g.legal().iter().any(|a| {
            matches!(
                a,
                Action::Attach { hand: 0, .. } | Action::Equip { hand: 1, .. }
            )
        })
    };
    assert!(ok(&g));
    g.seats[1].field[1].tool = Some(id("sv7-142"));
    g.stadium = Some((1, id("sv6-153")));
    assert!(g.tool(1, 1).is_none() && !ok(&g));
    assert!(g.legal().contains(&Action::Attach { slot: 0, hand: 2 }));
}
#[test]
fn heal_block_suppresses_legal_targets_but_does_not_prevent_attachment() {
    let mut g = zh_fixture();
    g.seats[1].field.push(cn("cn-b228f0b864db4482"));
    g.seats[0]
        .field
        .extend([cn("cn-74f2f5e53bdff89a"), cn("cn-3c4fcaa2bbb590b4")]);
    g.seats[0].field[0].damage = 40;
    g.seats[0].discard.push(zh("基本斗能量"));
    assert!(powers(&g, 2).is_empty());
    activate(&mut g, 3);
    let active = &g.seats[0].field[0];
    assert_eq!(active.energy, [zh("基本斗能量")]);
    assert_eq!(active.damage, 40);
    g.seats[1].field.pop();
    activate(&mut g, 2);
    assert_eq!(g.seats[0].field[0].damage, 20);
    g.seats[1].field.push(cn("cn-dc9080d0ec923e58"));
    assert!(!g.can_heal(0, 0) && !g.can_heal(1, 1));
}
#[test]
fn prize_bonus_is_limited_to_direct_attack_damage_on_a_basic() {
    for (defender, expected) in [("sv5-44", 4), ("sv9-37", 5)] {
        let mut g = fixture();
        g.seats[0].field[0] = en("rsv10pt5-67");
        g.seats[0].field[0].energy = vec![id("sve-7"); 5];
        g.seats[1].field = vec![en(defender), en("sv5-44")];
        attack(&mut g, 0);
        assert_eq!(g.seats[0].prizes.len(), expected);
    }
    let mut g = fixture();
    g.seats[0].field[0] = en("rsv10pt5-67");
    g.seats[1].field[0] = en("sv5-44");
    g.seats[1].field[0].damage = 110;
    g.settle_main();
    assert_eq!(g.seats[0].prizes.len(), 5);
}
#[test]
fn evolution_trigger_may_be_declined_and_is_not_the_opponents_decision() {
    let mut g = fixture();
    g.seats[0].field.push(en("sv9-135"));
    g.seats[1].field.push(en("sv5-44"));
    g.seats[0].hand = vec![id("sv9-136")];
    choose(&mut g, |a| matches!(a, Action::Evolve { slot: 1, .. }));
    assert_eq!(g.actor, 0);
    assert_eq!(
        g.legal(),
        [Action::Resolve { slot: 1, index: 0 }, Action::Skip]
    );
    let mut no = g.clone();
    skip(&mut no);
    assert_eq!(no.seats[1].field[0].top(), id("sv9-30"));
    resolve(&mut g, 1, 0);
    assert_eq!(g.seats[1].field[0].top(), id("sv5-44"));
}
#[test]
fn poison_on_hit_resolves_before_the_source_is_knocked_out() {
    let mut g = fixture();
    g.seats[0].field[0].energy = vec![id("sve-3"); 3];
    g.seats[1].field = vec![en("sv5-8"), en("sv9-30")];
    attack(&mut g, 1);
    assert_eq!(g.phase, Phase::Promote);
    assert!(g.seats[0].field[0].status.poisoned);
    g.step(0).unwrap();
    assert_eq!(g.seats[0].field[0].damage, 10)
}
#[test]
fn chain_coin_damage_stops_on_first_tails() {
    let mut seen = [false; 2];
    for seed in 1..40 {
        let mut g = fixture();
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        g.seats[0].field[0] = en("sv5-64");
        g.seats[0].field[0].energy = vec![id("sve-1")];
        attack(&mut g, 0);
        assert_eq!(g.coins.last(), Some(&false));
        let heads = g.coins.len() - 1;
        seen[usize::from(heads > 0)] = true;
        assert!(g.coins[..heads].iter().all(|&h| h));
        assert_eq!(g.seats[1].field[0].damage, heads as u16 * 10);
    }
    assert_eq!(seen, [true, true]);
}
#[test]
fn break_energy_offers_a_choice_only_on_heads_and_respects_mist() {
    let mut seen = [false; 2];
    for seed in 0..20 {
        let mut g = fixture();
        g.rng = ChaCha8Rng::seed_from_u64(seed);
        g.seats[0].field[0] = en("sv5-102");
        g.seats[0].field[0].energy.push(id("sve-7"));
        g.seats[1].field[0].energy = vec![id("sve-2"), id("sve-3")];
        let mut mist = g.clone();
        mist.seats[1].field[0].energy.push(id("sv5-161"));
        attack(&mut mist, 0);
        assert_eq!(mist.seats[1].field[0].energy.len(), 3);
        assert_eq!(mist.pending, None);
        attack(&mut g, 0);
        seen[usize::from(g.coins[0])] = true;
        if g.coins[0] {
            assert_eq!(g.legal().len(), 2);
            resolve(&mut g, 0, 1);
            assert_eq!(g.seats[1].discard, [id("sve-3")])
        } else {
            assert_eq!(g.seats[1].field[0].energy.len(), 2);
        }
    }
    assert_eq!(seen, [true, true])
}
#[test]
fn extra_text_or_different_chain_multiplier_remains_unavailable() {
    let mut record = catalog().source("sv5-64").unwrap().clone();
    record["attacks"][0]["damage"] = "20×".into();
    assert!(Catalog::parse(&record.to_string())
        .unwrap()
        .cards
        .is_empty());
    let mut record = catalog().source("sv5-102").unwrap().clone();
    record["attacks"][0]["text"] = format!(
        "{} Do something else.",
        record["attacks"][0]["text"].as_str().unwrap()
    )
    .into();
    assert!(Catalog::parse(&record.to_string())
        .unwrap()
        .cards
        .is_empty());
}

#[test]
fn legacy_supplies_one_wild_unit_and_cannot_stack_with_another_ace() {
    let c = &catalog().cards;
    let e = id("sv6-167");
    assert_eq!(special::typed_units(c, &[e], false, Element::Water), 1);
    assert_eq!(
        special::missing(c, &[e], &[Element::Water, Element::Fire]),
        1
    );
    let mut deck = Deck::from([
        ("sv5-44".into(), 4),
        ("sve-3".into(), 55),
        ("sv6-167".into(), 1),
    ]);
    assert!(catalog().validate(&deck).is_ok());
    deck.insert("sve-3".into(), 54);
    deck.insert("sv7-142".into(), 1);
    assert!(catalog().validate(&deck).is_err());
}
#[test]
fn legacy_consumes_once_on_damage_but_not_on_counter_knockouts() {
    let mut g = fixture();
    g.seats[1].field = vec![en("sv5-44"), en("sv5-44")];
    g.seats[1].field[0].energy.push(id("sv6-167"));
    g.seats[0].field[0].energy = vec![id("sve-3"); 3];
    let mut counter = g.clone();
    counter.seats[1].field[0].damage = 110;
    counter.settle_main();
    assert!(!counter.observe().boards[1].legacy_used);
    assert_eq!(counter.seats[0].prizes.len(), 5);
    let mut used = g.clone();
    used.seats[1].legacy_used = true;
    attack(&mut g, 1);
    attack(&mut used, 1);
    assert!(g.observe().boards[1].legacy_used);
    assert_eq!(g.seats[0].prizes.len(), 6);
    assert_eq!(used.seats[0].prizes.len(), 5)
}
#[test]
fn spiky_stacks_on_damaging_hits_even_when_holder_faints() {
    let mut g = fixture();
    g.seats[1].field = vec![en("sv5-44"), en("sv5-44")];
    g.seats[1].field[0].energy = vec![id("sv9-159"); 2];
    g.seats[0].field[0].energy = vec![id("sve-3"); 3];
    let mut shield = g.clone();
    shield.seats[1].field[0].status.shield_until = g.turn;
    attack(&mut shield, 1);
    assert_eq!(shield.seats[0].field[0].damage, 0);
    attack(&mut g, 1);
    assert_eq!(g.phase, Phase::Promote);
    assert_eq!(g.seats[0].field[0].damage, 40);
}
#[test]
fn boomerang_only_returns_for_owners_attack_effect_not_retreat() {
    let mut g = fixture();
    let b = id("sv6-166");
    g.seats[0].field = vec![en("sv9-30"), en("sv5-44")];
    g.seats[0].field[0].energy = vec![id("sve-2"), id("sve-2"), b];
    g.seats[0].discard.push(b);
    let mut pay = g.clone();
    choose(
        &mut g,
        |a| matches!(a,Action::Attack{attack:1,discard} if discard==&[2]),
    );
    assert_eq!(g.seats[0].discard, [b]);
    assert_eq!(g.seats[0].field[0].energy.len(), 3);
    choose(
        &mut pay,
        |a| matches!(a,Action::Retreat{pay,..} if pay.contains(&2)),
    );
    assert_eq!(pay.seats[0].discard.iter().filter(|&&i| i == b).count(), 2);
    assert!(!pay.seats[0].field[1].energy.contains(&b));
}
#[test]
fn therapy_attachment_clears_only_relevant_conditions_and_preserves_normal_action() {
    let mut g = zh_fixture();
    g.seats[0].field.push(cn("cn-add3e0511cc00212"));
    g.seats[0].field[0].status = Status {
        special: Some(Condition::Asleep),
        burned: true,
        poisoned: true,
        ..Status::default()
    };
    g.seats[0].hand = vec![zh("治疗能量"), zh("医疗能量")];
    activate(&mut g, 2);
    let status = g.seats[0].field[0].status;
    assert!(status.poisoned && status.burned && status.special.is_none());
    assert!(!g.attached);
    g.seats[0].field[0].status.apply(Condition::Confused);
    g.cleanse();
    assert_eq!(g.seats[0].field[0].status.special, None);
    g.seats[0].field[0].damage = 40;
    let mut denied = g.clone();
    denied.seats[1].field.push(cn("cn-dc9080d0ec923e58"));
    for game in [&mut g, &mut denied] {
        choose(game, |a| matches!(a, Action::Attach { slot: 0, .. }))
    }
    assert_eq!(g.seats[0].field[0].damage, 10);
    assert_eq!(denied.seats[0].field[0].damage, 40);
}

#[test]
fn evolution_keeps_damp_but_attack_counts_only_current_water_units() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-f3a17bdfba1dc07b");
    g.seats[0].field[0].energy = vec![zh("基本水能量"), zh("夜光能量"), zh("基本火能量")];
    g.seats[0].hand = vec![zh("cn-070131aab6387648")];
    g.seats[1].field[1] = cn("cn-42f96bbad8832f18");
    choose(&mut g, |a| matches!(a, Action::Evolve { slot: 0, .. }));
    assert_eq!(g.power(0, 0), Some(Power::Damp));
    assert_eq!(g.power(1, 1), None);
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(100));
    g.seats[0].field[0].energy.push(zh("薄雾能量"));
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(80));
}

// Official Klefki Q&A (いたずらロック): the first player's Ability
// takes effect first when both Active Pokémon are revealed at setup.
#[test]
fn mutual_locks_keep_the_first_players_source_and_release_its_targets_when_it_leaves() {
    for first in 0..2 {
        let mut g = zh_fixture();
        g.first = first;
        g.actor = first;
        g.seats[0].field = vec![cn("cn-39c15ba775273eeb"), cn("cn-0b566861f6f48e9c")];
        g.seats[1].field = vec![cn("cn-74184b8913ab7595"), cn("cn-0b566861f6f48e9c")];
        g.seats[first].hand = vec![zh("宝可梦交替")];
        let winner = [Power::Lock, Power::Flutter][first];
        assert_eq!(g.power(first, 0), Some(winner));
        assert_eq!(g.power(1 - first, 0), None);
        for seat in 0..2 {
            assert_eq!(
                g.observe().boards[seat].active_powers[1],
                (first == 1).then_some(Power::Restart)
            );
        }
        choose(&mut g, |act| {
            matches!(
                act,
                Action::Play {
                    hand: 0,
                    target: 1,
                    ..
                }
            )
        });
        assert_eq!(g.power(first, 0), None);
        assert_eq!(
            g.power(1 - first, 0),
            Some([Power::Lock, Power::Flutter][1 - first])
        );
        assert_eq!(
            g.power(1 - first, 1),
            (first == 0).then_some(Power::Restart)
        );
    }
}

#[test]
fn klefki_and_flutter_mane_respect_existing_active_and_prime_catcher_order() {
    for (mine, other, blocker) in [
        ("cn-39c15ba775273eeb", "cn-74184b8913ab7595", Power::Flutter),
        ("cn-74184b8913ab7595", "cn-39c15ba775273eeb", Power::Lock),
    ] {
        let mut g = zh_fixture();
        g.seats[0].field[1] = cn(mine);
        g.seats[1].field[1] = cn(other);
        let mut prime = g.clone();
        prime.seats[0].hand = vec![zh("顶尖捕捉器")];
        choose(&mut prime, |a| {
            matches!(
                a,
                Action::Play {
                    hand: 0,
                    target: 1,
                    source: 1,
                    ..
                }
            )
        });
        g.seats[1].switch(1);
        g.seats[0].hand = vec![zh("宝可梦交替")];
        choose(&mut g, |a| {
            matches!(
                a,
                Action::Play {
                    hand: 0,
                    target: 1,
                    ..
                }
            )
        });
        for game in [&mut prime, &mut g] {
            assert_eq!(game.power(1, 0), Some(blocker));
            assert_eq!(game.power(0, 0), None);
            end(game);
            assert_eq!(game.power(1, 0), Some(blocker));
            assert_eq!(game.power(0, 0), None);
        }
    }
}

#[test]
fn a_silenced_ting_lu_cannot_reenable_itself_by_damaging_the_active_blocker() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-7f42277826cf0886");
    g.seats[1].field[0] = cn("cn-74184b8913ab7595");
    g.seats[1].field[1] = cn("cn-070131aab6387648");
    g.seats[1].field[1].damage = 10;
    g.seats[1].field[0].status.poisoned = true;
    assert_eq!(g.power(0, 0), None);
    end(&mut g);
    assert_eq!(g.seats[1].field[0].damage, 10);
    assert_eq!(g.power(1, 0), Some(Power::Flutter));
    assert_eq!(g.power(1, 1), Some(Power::Damp));
    g.seats[1].hand = vec![zh("宝可梦交替"); 2];
    choose(&mut g, |a| matches!(a, Action::Play { target: 1, .. }));
    assert_eq!(g.link(0, 0), Some(Link::CursedLand));
    assert_eq!(g.power(1, 0), None);
    choose(&mut g, |a| matches!(a, Action::Play { target: 1, .. }));
    assert_eq!(g.power(1, 0), None);
    assert_eq!(g.power(1, 1), None);
    assert_eq!(g.link(0, 0), Some(Link::CursedLand));
}

#[test]
fn cursed_land_interrupts_sticky_bind_and_initialization_interrupts_cursed_land() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-7f42277826cf0886");
    g.seats[0].field[1] = cn("cn-42f96bbad8832f18");
    g.seats[1].field[1] = cn("cn-0b79150a478e4373");
    assert_eq!(g.power(0, 1), None);
    g.seats[1].field[1].damage = 10;
    assert_eq!(g.power(1, 1), None);
    assert_eq!(g.power(0, 1), Some(Power::Bomb));
    g.seats[1].field[0] = cn("cn-94fd8bd9dd33d426");
    assert_eq!(g.power(0, 0), None);
    assert_eq!(g.link(1, 1), Some(Link::BenchSilence));
    assert_eq!(g.power(0, 1), None);
    g.seats[1].promote = true;
    g.seats[1].field.remove(0);
    assert_eq!(g.link(0, 0), Some(Link::CursedLand));
    assert_eq!(g.power(0, 1), Some(Power::Bomb));
}

#[test]
fn flutter_does_not_disable_the_next_bench_slot_before_promotion() {
    let mut g = zh_fixture();
    g.seats[1].field[0] = cn("cn-74184b8913ab7595");
    g.seats[0].field[0] = cn("cn-f3a17bdfba1dc07b");
    g.seats[0].field[1] = cn("cn-42f96bbad8832f18");
    g.seats[0].promote = true;
    assert_eq!(g.power(0, 0), Some(Power::Damp));
    assert_eq!(g.power(0, 1), None);
    g.phase = Phase::Promote;
    choose(&mut g, |a| *a == Action::Promote { slot: 0 });
    assert_eq!(g.power(0, 0), None);
    assert_eq!(g.power(0, 1), Some(Power::Bomb));
}

#[test]
fn lunatones_live_partner_protects_pokemon_but_neither_tools_nor_bench_size() {
    let mut g = zh_fixture();
    g.seats[0].field = vec![
        cn("cn-337b39ce885f6a39"),
        cn("cn-3625265c9285e271"),
        cn("cn-8e5891c2d3fce94e"),
    ];
    g.seats[0].field[0].tool = Some(zh("勇气护符"));
    g.stadium = Some((0, zh("阻碍之塔")));
    assert!(g.venue_for(0).is_none());
    assert_eq!(g.hp(0, 0), 90);
    g.stadium = Some((0, zh("零之大空洞")));
    assert_eq!(g.capacity(0), 9);
    assert_eq!(g.hp(0, 0), 140);
    g.stadium = Some((0, zh("祭典会场")));
    g.seats[0].field[0].energy.push(zh("基本水能量"));
    g.seats[0].field[0].status.poisoned = true;
    g.cleanse();
    assert!(g.seats[0].field[0].status.poisoned);
    g.seats[1].field[0] = cn("cn-39c15ba775273eeb");
    g.cleanse();
    assert!(!g.seats[0].field[0].status.poisoned);
}

#[test]
fn ability_shields_stop_opponents_locks_but_not_own_locks_or_a_stadium() {
    let mut g = fixture();
    g.seats[0].field = vec![en("sv6-77"), en("me3-31")];
    g.seats[1].field = vec![en("me3-31"), en("me3-31")];
    // Iron Thorns ex disables our own Luminous Wing, but not the opponent's.
    assert_eq!(g.power(0, 1), None);
    for i in 0..2 {
        assert_eq!(g.link(1, i), Some(Link::LuminousWing));
        assert!(!g.ability_target(1, i));
    }
    g.seats[0].field[0] = en("sv5-78");
    assert_eq!(g.link(1, 0), Some(Link::LuminousWing));
    g.seats[1].field[0] = en("me5-34");
    assert_eq!(g.link(1, 0), Some(Link::HideSneak));
    g.stadium = Some((1, id("me6-94")));
    g.stadium_partner = Some(id("me6-95"));
    assert_eq!(g.power(1, 0), None);
    assert!(g.ability_target(1, 1));
    g.seats[1].field[0] = en("me5-33");
    assert_eq!(g.link(1, 0), Some(Link::HideSneak));

    let mut c = zh_fixture();
    c.seats[0].field = vec![cn("cn-39c15ba775273eeb"), cn("古老的秘密琥珀")];
    c.seats[1].field[1] = cn("古老的秘密琥珀");
    assert!(c.ability_target(0, 1));
    assert!(!c.ability_target(1, 1));
}

#[test]
fn cursed_blast_can_pay_the_self_knockout_even_if_its_target_is_immune() {
    for source in ["sv6pt5-19", "sv6pt5-20"] {
        for slot in [0, 1] {
            let mut g = fixture();
            g.seats[0].field.push(en(source));
            g.seats[1].field = vec![en("me3-31"), en("sv5-44")];
            g.stadium = Some((1, id("me2-85")));
            choose(
                &mut g,
                |a| matches!(a,Action::Power{slot:1,target,..} if *target==slot),
            );
            assert_eq!(g.seats[0].field.len(), 1);
            assert_eq!(g.seats[0].discard, [id(source)]);
            assert_eq!(g.seats[1].field[slot].damage, 0);
            assert_eq!(g.seats[1].prizes.len(), 5);
            assert_eq!(g.phase, Phase::Main);
        }
    }
}

#[test]
fn a_face_down_lock_never_changes_the_opponents_setup_view_or_choices() {
    for first in 0..2 {
        let mut g = zh_fixture();
        g.actor = 1 - first;
        g.first = first;
        g.turn = 0;
        g.phase = Phase::Setup;
        g.seats[first].field[0] = cn("cn-39c15ba775273eeb");
        g.seats[1 - first].field[0] = cn("cn-74184b8913ab7595");
        g.seats[1 - first].hand.push(zh("cn-0b566861f6f48e9c"));
        let mut h = g.clone();
        h.seats[first].field[0] = cn("cn-984053263ac7bde3");
        assert_eq!(g.power(first, 0), None);
        assert_eq!(h.power(1 - first, 0), None);
        assert_eq!(
            serde_json::to_value(g.observe()).unwrap(),
            serde_json::to_value(h.observe()).unwrap()
        );
        for game in [&mut g, &mut h] {
            choose(game, |a| *a == Action::Ready);
            assert_eq!((game.actor, game.turn), (first, 1));
        }
        assert_eq!(g.power(first, 0), Some(Power::Lock));
        assert_eq!(g.power(1 - first, 0), None);
        assert_eq!(h.power(1 - first, 0), Some(Power::Flutter));
    }
}

#[test]
fn simultaneous_poison_knockouts_give_priority_to_the_first_promoted_lock() {
    for (first, second, winner) in [
        ("cn-39c15ba775273eeb", "cn-74184b8913ab7595", Power::Lock),
        ("cn-74184b8913ab7595", "cn-39c15ba775273eeb", Power::Flutter),
    ] {
        let mut g = zh_fixture();
        for s in &mut g.seats {
            s.field[0].damage = 120;
            s.field[0].status.poisoned = true;
        }
        g.seats[1].field[1] = cn(first);
        g.seats[0].field[1] = cn(second);
        end(&mut g);
        assert_eq!((g.actor, g.phase), (1, Phase::Promote));
        assert!(g.seats.iter().all(|s| s.promote && s.prizes.len() == 5));
        choose(&mut g, |a| *a == Action::Promote { slot: 0 });
        assert_eq!((g.actor, g.phase), (0, Phase::Promote));
        choose(&mut g, |a| *a == Action::Promote { slot: 0 });
        assert_eq!((g.actor, g.turn), (1, 4));
        assert_eq!(g.power(1, 0), Some(winner));
        assert_eq!(g.power(0, 0), None);
    }
}

#[test]
fn promoted_klefki_removes_dark_power_before_next_checkup_and_causes_a_new_knockout() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-a0339c31c02e86f3");
    g.seats[0].field[0].energy = vec![zh("基本恶能量")];
    g.seats[0].field[0].damage = 130;
    g.seats[1].field[1] = cn("cn-39c15ba775273eeb");
    g.seats[1].field[0].damage = 130;
    assert_eq!(g.hp(0, 0), 230);
    g.finish_turn();
    assert_eq!((g.actor, g.phase), (1, Phase::Promote));
    assert_eq!(g.seats[0].prizes.len(), 5);
    let mut final_prize = g.clone();
    final_prize.seats[1].prizes.truncate(1);
    choose(&mut g, |a| *a == Action::Promote { slot: 0 });
    assert_eq!((g.actor, g.phase, g.turn), (0, Phase::Promote, 3));
    assert_eq!(g.seats[1].prizes.len(), 5);
    assert_eq!(g.seats[0].knockout_count, 1);
    assert!(g.seats[0].discard.contains(&zh("cn-a0339c31c02e86f3")));
    choose(&mut g, |a| *a == Action::Promote { slot: 0 });
    assert_eq!((g.actor, g.phase, g.turn), (1, Phase::Main, 4));
    choose(&mut final_prize, |a| *a == Action::Promote { slot: 0 });
    assert_eq!(
        final_prize.outcome,
        Some(Outcome {
            winner: Some(1),
            reason: Reason::Prizes
        })
    );
    assert_eq!(final_prize.turn, 3);
}
