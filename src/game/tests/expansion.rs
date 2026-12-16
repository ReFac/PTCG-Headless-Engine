use super::{announce as start, armed_cn as armed, resolve as pick, *};

#[test]
fn opening_and_in_play_rules_for_item_pokemon_are_distinct() {
    let mut g = zh_fixture();
    let fossil = zh("古老的背盖化石");
    let doll = zh("卡比兽娃娃");
    g.seats[0].hand = vec![fossil, doll, zh("原盖海龟")];
    assert!(!g.catalog.cards[fossil].basic());
    assert!(!Trainer::NestBall.accepts(&g.catalog.cards[fossil]));
    g.phase = Phase::Setup;
    g.turn = 0;
    assert!(!g.legal().contains(&Action::Place { hand: 0 }));
    assert!(g.legal().contains(&Action::Place { hand: 1 }));
    g.phase = Phase::Main;
    g.turn = 3;
    assert!(!g.legal().contains(&Action::Place { hand: 1 }));
    choose(&mut g, |x| *x == Action::Place { hand: 0 });
    assert!(g.protected(0, 2));
    assert!(!g
        .legal()
        .iter()
        .any(|x| matches!(x, Action::Evolve { slot: 2, .. })));
    end(&mut g);
    end(&mut g);
    choose(&mut g, |x| matches!(x, Action::Evolve { slot: 2, .. }));
    assert_eq!(g.seats[0].field[2].stack, [fossil, zh("原盖海龟")]);
    assert!(!g.legal().contains(&Action::Dismiss { slot: 2 }));
    g.seats[1].field[0] = Unit::new(doll, 0);
    g.seats[1].field[0].damage = 120;
    g.resolve_knockouts();
    assert_eq!(g.seats[0].prizes.len(), 6);
    assert!(g.seats[1].discard.contains(&doll));
}

#[test]
fn damage_history_does_not_count_counters_and_stays_with_the_unit() {
    let mut g = zh_fixture();
    let mut u = armed("cn-fb12c6f733453e03", 0);
    u.damage = 70;
    g.seats[0].field[0] = u;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(10));
    g.seats[0].field[0].record_hit(40, 2);
    g.seats[0].switch(1);
    g.seats[0].switch(1);
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(50));
    g.turn = 5;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(10));
}

#[test]
fn a_returning_energy_cannot_be_selected_twice_and_may_be_declined() {
    let mut g = zh_fixture();
    let which = 1;
    g.seats[0].field[0] = armed("cn-7f48ef7a2344f461", which);
    // Active defender is weak to Fighting. Pay one physical card.
    let boomerang = zh("回力镖能量");
    g.seats[0].field[0].energy[2] = boomerang;
    g.seats[0].field[1].energy = vec![boomerang];
    start(&mut g, which);
    let mut declined = g.clone();
    skip(&mut declined);
    assert_eq!(declined.seats[1].field[0].damage, 0);
    let mut own = g.clone();
    pick(&mut own, 0, 2);
    assert!(!own.legal().contains(&Action::Resolve { slot: 0, index: 2 }));
    skip(&mut own);
    assert_eq!(own.seats[0].field[0].energy[2], boomerang);
    assert!(own.seats[0].discard.is_empty());
    pick(&mut g, 1, 0);
    assert!(!g.legal().contains(&Action::Resolve { slot: 1, index: 0 }));
    skip(&mut g);
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(g.seats[0].discard, [boomerang]);
    assert_eq!(g.seats[1].field[0].damage, 120);
}

#[test]
fn prize_information_is_limited_to_the_selected_position() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed("cn-98c7abbdf9a55655", 1);
    let visible = g.seats[0].prizes[0];
    start(&mut g, 1);
    assert!(g.observe().boards[0].face_up_prizes.is_empty());
    let mut pass = g.clone();
    skip(&mut pass);
    assert_eq!(pass.seats[1].field[0].damage, 80);
    pick(&mut g, 0, 0);
    assert_eq!(g.observe().boards[0].face_up_prizes, [(0, visible)]);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert!(g.seats[1].promote);
    choose(&mut g, |x| matches!(x, Action::Promote { .. }));
    assert_eq!(g.actor, 1);
    assert_eq!(g.observe().boards[0].face_up_prizes, [(0, visible)]);
}

#[test]
fn next_turn_coin_and_trainer_locks_expire() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed("cn-c066826afa730c5f", 0);
    g.seats[1].field[0] = armed("cn-9dea69091fc18871", 0);
    start(&mut g, 0);
    start(&mut g, 0);
    assert_eq!(g.audit_coins(), [false, false]);
    assert_eq!(g.seats[0].field[0].damage, 10);
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed("cn-f86b899bc8e9c2e0", 0);
    start(&mut g, 0);
    assert_eq!(g.seats[1].locks.trainer_toss, 4);
    g.seats[1].locks.tails = 4;
    let id = zh("气球");
    g.seats[1].hand = vec![id];
    choose(&mut g, |x| matches!(x, Action::Equip { .. }));
    assert!(g.seats[1].played.is_empty());
    assert_eq!(g.seats[1].discard, [id]);
    end(&mut g);
    end(&mut g);
    g.seats[1].hand = vec![id];
    choose(&mut g, |x| matches!(x, Action::Equip { .. }));
    assert_eq!(g.seats[1].field[0].tool, Some(id));
    assert!(g.audit_coins().is_empty());
}

#[test]
fn energy_ends_turn_only_on_the_affected_defender() {
    for slot in [0, 1] {
        let mut g = zh_fixture();
        g.seats[0].field[0] = armed("cn-5f55d8d43a2e175d", 0);
        start(&mut g, 0);
        assert_eq!(g.actor, 1);
        g.seats[1].hand = vec![zh("基本火能量")];
        choose(&mut g, |x| *x == Action::Attach { slot, hand: 0 });
        assert_eq!(g.actor, usize::from(slot == 1));
    }
}

#[test]
fn copied_move_from_deck_uses_the_revealed_source_without_repeat_confusion() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed("cn-bb19d20f789e5b55", 0);
    let karp = zh("cn-9dea69091fc18871");
    g.seats[0].deck.push(karp);
    start(&mut g, 0);
    assert_eq!(g.seats[0].discard.last(), Some(&karp));
    assert_eq!(
        g.legal(),
        [Action::Resolve {
            slot: karp,
            index: 0
        }]
    );
    pick(&mut g, karp, 0);
    assert_eq!(g.audit_coins().len(), 2);
    assert_eq!(
        g.seats[1].field[0].damage,
        if g.audit_coins() == [true, true] {
            30
        } else {
            10
        }
    );
    assert_eq!(g.turn, 4);
}

#[test]
fn paying_for_an_ally_attack_and_attacking_from_bench_are_distinct() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-65cdf5a322ef50f8");
    let move_owner = armed("cn-8735d34410a3de28", 1);
    g.seats[0].field[1] = move_owner.clone();
    assert!(!g.legal().iter().any(|x| matches!(
        x,
        Action::Borrow {
            slot: 0,
            attack: 1,
            ..
        }
    )));
    g.seats[0].field[0].energy = move_owner.energy.clone();
    assert!(g.legal().iter().any(|x| matches!(
        x,
        Action::Borrow {
            slot: 0,
            attack: 1,
            ..
        }
    )));
    g.seats[1].field[0].tool = Some(zh("凸凸头盔"));
    choose(&mut g, |x| {
        matches!(
            x,
            Action::Borrow {
                slot: 1,
                attack: 1,
                ..
            }
        )
    });
    assert_eq!(g.seats[1].field[0].damage, 120);
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert_eq!(g.seats[0].field[1].damage, 20);
    assert_eq!(g.seats[0].field[1].top(), move_owner.top());
}

#[test]
fn one_shot_berry_full_hp_survival_and_regional_resistance() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed("cn-5f55d8d43a2e175d", 0);
    g.seats[1].field[0].tool = Some(zh("福禄果"));
    g.strike_damage(0, 80, false);
    assert_eq!(g.seats[1].field[0].damage, 20);
    assert_eq!(g.seats[1].discard, [zh("福禄果")]);
    g.seats[1].field[0].damage = 0;
    g.seats[1].field[0].tool = Some(zh("幸存锻炼器"));
    g.strike_damage(0, 200, false);
    assert_eq!(g.seats[1].field[0].damage, 120);
    assert_eq!(g.seats[1].field[0].tool, None);
    g.seats[0].field[0] = armed("cn-170b75ad62573575", 1);
    g.seats[1].field[0] = cn("cn-c1a976cb977ff100");
    g.strike_damage(0, 50, false);
    assert_eq!(g.seats[1].field[0].damage, 30);
}

#[test]
fn changed_text_denies_regional_exception_and_move_fingerprints() {
    let g = zh_fixture();
    let mut original = g.catalog.source("cn-c1a976cb977ff100").unwrap().clone();
    assert!(crate::bindings::regionally_checked(&original));
    original["resistances"][0]["value"] = serde_json::json!("-10");
    assert!(!crate::bindings::regionally_checked(&original));
    let mut m = g.catalog.source("cn-9dea69091fc18871").unwrap()["attacks"][0].clone();
    assert!(calculation::registered(&m).is_some());
    m["cost"] = serde_json::json!([]);
    assert!(calculation::registered(&m).is_none());
}

#[test]
fn all_calculation_bindings_point_to_the_reviewed_moves() {
    use std::collections::HashSet;
    let mut keys = HashSet::new();
    let mut count = [0; 2];
    for (i, g) in [zh_fixture(), fixture()].into_iter().enumerate() {
        for line in include_str!("../../../data/effects/calculations.tsv").lines() {
            let mut fields = line.split('\t');
            let key = fields.next().unwrap();
            if key.starts_with("cn-") != (i == 0) {
                continue;
            }
            let j = fields.next().unwrap().parse::<usize>().unwrap();
            let fingerprint = fields.next().unwrap();
            assert!(keys.insert(fingerprint));
            let expected: calculation::Rule = serde_json::from_str(fields.next().unwrap()).unwrap();
            let m = &g.catalog.source(key).unwrap()["attacks"][j];
            let hash = serde_json::to_vec(m)
                .unwrap()
                .into_iter()
                .fold(0xcbf29ce484222325u64, |h, b| {
                    (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
            assert_eq!(
                format!("{hash:016x}"),
                fingerprint,
                "outdated rule for {key}/{j}"
            );
            let effect = Effect::Calculated(expected);
            assert_eq!(calculation::registered(m), Some(effect));
            if let Some(card) = g.catalog.lookup(key) {
                assert_eq!(
                    card.stats().attacks[j].effect,
                    effect,
                    "different rule took precedence for {key}/{j}"
                );
            } else {
                assert_ne!(i, 0, "missing Chinese card {key}");
            }
            count[i] += 1;
        }
    }
    assert!(count[0] >= 132 && count[1] >= 81);
}

#[test]
fn advertised_payment_selects_exactly_the_two_discarded_cards() {
    let mut g = zh_fixture();
    let mut u = armed("cn-338257b24908d34f", 1);
    u.energy.push(zh("基本火能量"));
    let before = u.energy.clone();
    g.seats[0].field[0] = u;
    start(&mut g, 1);
    let payments = g.observe().energy_choices;
    assert!(payments.len() >= 2);
    for (index, indices) in payments.iter().enumerate() {
        let mut game = g.clone();
        let mut expected: Vec<_> = indices.iter().map(|&i| before[i]).collect();
        expected.sort_unstable();
        pick(&mut game, 0, index);
        let mut actual = game.seats[0].discard.clone();
        actual.sort_unstable();
        assert_eq!(actual, expected);
        assert_eq!(game.seats[0].field[0].energy.len() + 2, before.len());
    }
}

fn dimensional_hand(opponent: &str) -> Game<'static> {
    let mut g = zh_fixture();
    g.seats[0].field[1] = armed("cn-8735d34410a3de28", 1);
    g.seats[1].field[0] = cn(opponent);
    g
}
fn fire_from_bench(g: &mut Game<'_>) {
    choose(g, |x| {
        matches!(
            x,
            Action::Borrow {
                slot: 1,
                attack: 1,
                ..
            }
        )
    });
}
#[test]
fn benched_attacker_is_not_active_even_while_defender_responds() {
    let mut g = dimensional_hand("cn-0d9eb19436f6138f"); // Klawf ex
    g.seats[1].field[0].tool = Some(zh("手持循环扇"));
    let active = g.seats[0].field[0].top();
    g.seats[0].field[0].energy.push(zh("基本火能量"));
    g.seats[0].field.push(cn("cn-984053263ac7bde3"));
    fire_from_bench(&mut g);
    assert_eq!(g.actor, 1);
    assert_eq!(g.observe().boards[0].field[0].top(), active);
    assert!(matches!(
        g.pending,
        Some(Pending::Equipment(equipment::Event::Fan(_)))
    ));
    assert!(g
        .legal()
        .iter()
        .all(|a| matches!(a, Action::Resolve { slot: 2, .. })));
    pick(&mut g, 2, 0);
    assert_eq!(g.pending, Some(Pending::Ability(Link::ClawCounter, 0)));
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[0].field[0].energy, [zh("基本火能量")]);
    assert_eq!(g.seats[0].field[2].energy, [zh("基本超能量")]);
    assert_eq!(g.seats[0].discard, [zh("基本超能量")]);
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(g.bench_attacker, None);
}

#[test]
fn dimensional_hand_keeps_active_passives_and_does_not_transfer_special_conditions() {
    let mut g = dimensional_hand("cn-e75a2c3022fa713e"); // Poison Point
    g.seats[1].field[0].tool = Some(zh("凸凸头盔"));
    fire_from_bench(&mut g);
    assert!(g.seats[0].field.iter().all(|u| !u.status.poisoned));
    assert_eq!(g.seats[0].field[1].damage, 20);
    let mut g = dimensional_hand("cn-1039e62c99059059"); // weak to Psychic
    g.seats[0].field[0] = cn("cn-74184b8913ab7595"); // Flutter Mane
    g.seats[1].field[0].tool = Some(zh("勇气护符"));
    fire_from_bench(&mut g);
    assert!(g.seats[1].promote); // 120 x 2 beats the boosted 170 HP
    assert_eq!(g.seats[0].field[1].damage, 0);
}

#[test]
fn benched_attacker_takes_all_ko_and_on_hit_reactions_not_the_active() {
    let mut g = dimensional_hand("cn-f5d6c505c0049d6d"); // Exploding Needles
    g.seats[1].field[0].tool = Some(zh("复仇拳箱"));
    g.seats[1].field[0].energy.push(zh("尖钉能量"));
    fire_from_bench(&mut g);
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert_eq!(g.seats[0].field[1].damage, 60 + 40 + 20);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert!(g.seats[1].promote);
}

#[test]
fn benched_attacker_uses_its_own_tools_and_rule_box() {
    let mut g = dimensional_hand("cn-0d9eb19436f6138f");
    g.seats[0].field[1].tool = Some(zh("极限腰带"));
    fire_from_bench(&mut g);
    assert_eq!(g.seats[1].field[0].damage, 170);
    let mut g = dimensional_hand("cn-984053263ac7bde3");
    g.stadium = Some((1, zh("中立中心")));
    fire_from_bench(&mut g);
    assert_eq!(g.seats[1].field[0].damage, 0);
}

#[test]
fn psyduck_does_not_force_the_defenders_damage_or_ko_flips() {
    for fighter in ["cn-82861c863ca1c7f0", "cn-55c86a77b92fb303"] {
        let mut events = [false; 2];
        for seed in 0..32 {
            let mut g = dimensional_hand(fighter);
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            g.seats[0].locks.tails = g.turn;
            fire_from_bench(&mut g);
            let heads = g.audit_coins()[0];
            events[usize::from(heads)] = true;
            if fighter == "cn-55c86a77b92fb303" {
                assert_eq!(g.seats[0].field.len(), if heads { 1 } else { 2 });
            } else {
                assert_eq!(g.seats[0].prizes.len(), if heads { 6 } else { 5 });
            }
        }
        assert_eq!(events, [true, true]);
    }
}

#[test]
fn survival_brace_order_is_the_holders_choice_in_either_slot() {
    use equipment::Event;
    let brace = id("sv6-164");
    for (attacked, defender, flip) in [
        (0, "sv8-57", false),
        (0, "me5-41", true),
        (1, "me5-41", true),
    ] {
        let mut seen = [false; 2];
        for seed in 0..12 {
            let mut g = fixture();
            g.rng = ChaCha8Rng::seed_from_u64(seed);
            if attacked == 1 {
                g.seats[1].field.push(en(defender));
            }
            g.seats[1].field[attacked] = en(defender);
            g.seats[1].field[attacked].tool = Some(brace);
            let hp = g.hp(1, attacked);
            g.strike_damage(attacked, 400, false);
            g.finish_turn();
            assert_eq!(g.actor, 1);
            assert_eq!(
                g.pending,
                Some(Pending::Equipment(Event::SurvivalOrder(attacked)))
            );
            assert!(g.audit_coins().is_empty());
            assert_eq!(g.legal().len(), 2);
            let mut tool_first = g.clone();
            pick(&mut tool_first, attacked, 1);
            assert!(tool_first.audit_coins().is_empty());
            assert_eq!(tool_first.seats[1].discard, [brace]);
            assert!(tool_first.seats[1].field[attacked].tool.is_none());
            pick(&mut g, attacked, 0);
            assert_eq!(g.audit_coins().len(), usize::from(flip));
            let saved = !flip || g.audit_coins()[0];
            seen[usize::from(saved)] = true;
            assert_eq!(g.seats[1].field[attacked].tool, saved.then_some(brace));
            assert_eq!(g.seats[1].discard.contains(&brace), !saved);
            for game in [g, tool_first] {
                assert_eq!(game.seats[1].field[attacked].damage, hp - 10);
                assert_eq!(game.seats[0].prizes.len(), 6);
                assert_eq!(game.turn, 4);
            }
        }
        assert_eq!(seen, [flip, true]);
    }
}

#[test]
fn berry_reduces_damage_before_ko_and_damage_threshold_checks() {
    let mut g = dimensional_hand("cn-06f29d41924b4447"); // Drednaw
    g.seats[0].field[0] = armed("cn-8735d34410a3de28", 1);
    g.seats[1].field[0].tool = Some(zh("福禄果"));
    g.strike_damage(0, 200, false);
    assert_eq!(g.seats[1].field[0].damage, 140);
    assert_eq!(g.seats[1].discard, [zh("福禄果")]);
    let mut g = dimensional_hand("cn-cfbd2879ac292227"); // Pikachu ex
    g.seats[0].field[0] = armed("cn-8735d34410a3de28", 1);
    g.seats[1].field[0].tool = Some(zh("福禄果"));
    let hp = g.hp(1, 0);
    g.strike_damage(0, hp, false);
    assert_eq!(g.seats[1].field[0].damage, hp - 60);
    assert_eq!(g.seats[1].discard, [zh("福禄果")]);
}

#[test]
fn survival_is_a_knockout_replacement_and_keeps_damage_for_tremendous_bomb() {
    let mut g = fixture();
    g.seats[0].field[0] = en("me1-3");
    g.seats[1].field[0] = en("sv8-57");
    let bomb = id("me5-82");
    g.seats[1].field[0].tool = Some(bomb);
    g.strike_damage(0, 240, false);
    assert_eq!(g.seats[1].field[0].damage, g.hp(1, 0) - 10);
    assert_eq!(g.seats[1].field[0].history.hit_damage, 240);
    g.finish_turn();
    assert_eq!(g.seats[0].field[0].damage, 120);
    assert_eq!(g.seats[1].discard, [bomb]);
    assert_eq!(g.seats[0].prizes.len(), 6);
}

#[test]
fn survival_order_preserves_phantom_dive_targets_and_ends_turn_once() {
    let mut g = fixture();
    g.seats[0].field[0] = en("sv6-130");
    g.seats[0].field[0].energy = vec![id("sve-2"), id("sve-5")];
    g.seats[1].field[0] = en("me5-41");
    g.seats[1].field[0].tool = Some(id("sv6-164"));
    g.seats[1].field.extend([en("sv8-57"), en("sv8-57")]);
    start(&mut g, 1);
    for n in (1..=6).rev() {
        assert_eq!(g.actor, 0);
        assert_eq!(g.pending, Some(Pending::Spread(n)));
        pick(&mut g, if n > 2 { 1 } else { 2 }, 0);
    }
    assert_eq!(g.actor, 1);
    assert_eq!(
        g.pending,
        Some(Pending::Equipment(equipment::Event::SurvivalOrder(0)))
    );
    pick(&mut g, 0, 1);
    assert_eq!(g.seats[1].field[1].damage, 40);
    assert_eq!(g.seats[1].field[2].damage, 20);
    assert_eq!(g.seats[1].field[0].damage, g.hp(1, 0) - 10);
    assert_eq!(g.turn, 4);
    assert_eq!(g.actor, 1);
    assert!(g.pending.is_none());
}
