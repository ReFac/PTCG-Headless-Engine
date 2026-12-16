use super::super::tests::{no_play, pick, play, step};
use super::*;
use crate::game::tests::{fixture, id};

fn setup(name: &str) -> Game<'static> {
    let mut g = fixture();
    g.seats[0].hand = vec![id(name)];
    g
}
fn unit(name: &str) -> Unit {
    Unit::new(id(name), 0)
}

#[test]
fn anthea_requires_all_six_different_names_and_an_active_damage_ko() {
    let mut g = setup("me2pt5-182");
    g.seats[0].field = [
        "sv9-27",
        "sv9-98",
        "sv9-105",
        "sv9-116",
        "me2pt5-51",
        "sv9-27",
    ]
    .map(unit)
    .to_vec();
    no_play(&g);
    g.seats[0].field[5] = unit("me2pt5-155");
    play(&mut g);
    for (target, attack, belongs, awards) in [
        (0, true, true, 4),
        (1, true, true, 1),
        (0, false, true, 1),
        (0, true, false, 1),
    ] {
        let mut game = g.clone();
        if !belongs {
            game.seats[0].field[0] = unit("sv5-44")
        }
        game.seats[1].field = vec![unit("sv5-44"), unit("sv5-44")];
        game.seats[1].field[target].damage = 110;
        if attack {
            game.mark_attack_damage(1, target);
            if target == 0 {
                game.hit = Some((1, 0, false))
            } else {
                game.bench_hits = 1 << target
            }
        }
        game.resolve_knockouts();
        assert_eq!(game.seats[0].prizes.len(), 6 - awards);
    }
}

#[test]
fn surge_uses_opponent_consent_and_checks_for_simultaneous_wins() {
    let mut g = setup("me1-120");
    for p in &mut g.seats {
        p.prizes.truncate(1)
    }
    play(&mut g);
    assert_eq!(g.actor, 1);
    let mut decline = g.clone();
    step(&mut decline, Action::Skip);
    assert_eq!(decline.actor, 0);
    assert_eq!(decline.seats[0].hand.len(), 4);
    assert_eq!(decline.seats[1].prizes.len(), 1);
    pick(&mut g, 0, 0);
    assert!(g
        .seats
        .iter()
        .all(|p| p.prizes.is_empty() && p.hand.len() == 1));
    assert_eq!(g.outcome().unwrap().reason, Reason::Simultaneous)
}

#[test]
fn acerola_follows_the_chosen_pokemon_and_only_stops_opposing_ex_next_turn() {
    let mut g = setup("me1-113");
    no_play(&g);
    g.seats[1].prizes.truncate(2);
    g.seats[0].field.push(unit("sv5-44"));
    play(&mut g);
    pick(&mut g, 1, 0);
    assert!(!g.full_shield(0, 1));
    step(&mut g, Action::End);
    assert!(g.full_shield(0, 1) && g.protected(0, 1));
    assert!(!g.full_shield(0, 0));
    g.seats[0].switch(1);
    assert!(g.blocks_damage(1));
    g.seats[1].field[0] = unit("sv5-44");
    assert!(!g.full_shield(0, 0));
    g.seats[1].field[0] = unit("sv9-30");
    step(&mut g, Action::End);
    assert!(!g.full_shield(0, 0));
}

#[test]
fn modifiers_stack_and_check_current_type_rule_box_and_turn() {
    let mut g = setup("me1-124");
    g.seats[0].hand.extend([id("me1-124"), id("me5-77")]);
    play(&mut g);
    play(&mut g);
    assert_eq!(g.bonus_damage(0), 0);
    g.seats[0].field[0] = unit("sv9-105");
    play(&mut g);
    assert_eq!(g.bonus_damage(0), 80);
    let fighter = g
        .catalog
        .cards
        .iter()
        .position(|c| {
            c.basic()
                && c.stats().element == Element::Fighting
                && !c.stats().has_rule_box
                && c.stats().power.is_none()
        })
        .unwrap();
    g.seats[0].field[0] = Unit::new(fighter, 0);
    assert_eq!(g.bonus_damage(0), 140);
    g.seats[0].field[0] = unit("sv9-30");
    assert_eq!(g.bonus_damage(0), 0);

    let mut g = setup("me1-118");
    g.seats[0].hand.push(id("me1-118"));
    play(&mut g);
    play(&mut g);
    g.seats[0].field.push(unit("sv9-105"));
    assert_eq!(g.armor(0, 1), 0);
    step(&mut g, Action::End);
    assert_eq!(g.armor(0, 1), 60);
    assert_eq!(g.armor(0, 0), 0);
    step(&mut g, Action::End);
    assert_eq!(g.armor(0, 1), 0)
}

#[test]
fn roxie_covers_new_poison_only_during_the_affected_turn() {
    let mut g = setup("me4-81");
    g.seats[1].field = vec![unit("sv5-44"), unit("sv9-30")];
    g.seats[1].field[0].energy = vec![id("sve-3"); 4];
    play(&mut g);
    step(&mut g, Action::End);
    let can_retreat = |g: &Game<'_>| {
        g.legal()
            .iter()
            .any(|a| matches!(a, Action::Retreat { .. }))
    };
    assert!(can_retreat(&g));
    g.seats[1].field[0].status.poisoned = true;
    assert!(!can_retreat(&g));
    step(&mut g, Action::End);
    step(&mut g, Action::End);
    assert!(can_retreat(&g))
}

#[test]
fn switching_selects_the_correct_player_and_preserves_the_source_slot() {
    let mut g = setup("me1-126");
    no_play(&g);
    g.seats[1].field.push(unit("sv5-44"));
    play(&mut g);
    assert_eq!(g.actor, 1);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[1].field[0].top(), id("sv5-44"));
    assert_eq!(g.actor, 0);

    for case in ["me4-76", "me6-103"] {
        let mut g = setup(case);
        g.seats[0].field = vec![unit("sv9-30"), unit("sv5-44"), unit("sv5-44")];
        g.seats[0].field[0].energy = vec![id("sve-3"), id("sve-2")];
        g.seats[0].field[0].damage = 100;
        play(&mut g);
        pick(&mut g, 2, 0);
        if case == "me4-76" {
            assert_eq!(g.seats[0].field[2].damage, 20)
        } else {
            assert!(!g.legal().contains(&Action::Skip));
            pick(&mut g, 2, 1);
            assert_eq!(g.seats[0].field[0].energy, [id("sve-2")]);
            assert_eq!(g.seats[0].field[2].energy, [id("sve-3")])
        }
    }
}

#[test]
fn tome_uses_two_cards_at_once_and_swaps_the_card_only() {
    let mut g = setup("me4-83");
    g.seats[0].discard.push(id("sv9-30"));
    no_play(&g);
    g.seats[0].hand.push(id("me4-83"));
    let u = &mut g.seats[0].field[0];
    u.energy.push(id("sve-2"));
    u.damage = 50;
    u.entered = 2;
    u.status.poisoned = true;
    u.used = true;
    let mut cancelled = g.clone();
    cancelled.seats[0].locks.trainer_toss = g.turn;
    cancelled.seats[0].locks.tails = g.turn;
    play(&mut cancelled);
    assert!(cancelled.seats[0].hand.is_empty());
    assert_eq!(
        cancelled.seats[0].discard,
        [id("sv9-30"), id("me4-83"), id("me4-83")]
    );
    play(&mut g);
    assert_eq!(g.seats[0].played, [id("me4-83"); 2]);
    pick(&mut g, 0, 0);
    let u = &g.seats[0].field[0];
    assert_eq!((u.top(), u.damage, u.entered), (id("sv9-30"), 50, 2));
    assert!(u.status.poisoned && u.used);
    assert_eq!(u.energy, [id("sve-2")]);
    assert_eq!(
        g.seats[0].discard,
        [id("me4-83"), id("me4-83"), id("sv5-44")]
    )
}

#[test]
fn timepiece_offers_every_depth_and_prevents_same_turn_re_evolution() {
    let mut g = setup("me1-128");
    g.seats[0].field[0].stack = ["sv6pt5-18", "sv6pt5-19", "sv6pt5-20"].map(id).to_vec();
    play(&mut g);
    assert_eq!(g.legal(), [resolve(0, 1), resolve(0, 2)]);
    pick(&mut g, 0, 2);
    assert_eq!(g.seats[0].field[0].top(), id("sv6pt5-18"));
    assert_eq!(g.seats[0].hand, [id("sv6pt5-20"), id("sv6pt5-19")]);
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Evolve { .. })))
}

#[test]
fn dawn_search_has_exactly_one_slot_per_stage() {
    let mut g = setup("me2-87");
    let line = ["sv6pt5-18", "sv6pt5-19", "sv6pt5-20"].map(id);
    g.seats[0].deck = line.repeat(2);
    play(&mut g);
    for card in line {
        assert_eq!(g.legal(), [resolve(0, card), Action::Skip]);
        pick(&mut g, 0, card);
    }
    assert_eq!(g.seats[0].hand, line);
    assert_eq!(g.seats[0].public_picks, line);
    assert_eq!(g.seats[0].deck.len(), 3)
}

#[test]
fn narrow_searches_filter_the_deck_and_respect_their_counts() {
    for (trainer, allowed, denied, max) in [
        ("me1-116", "sve-6", "sve-2", 1),
        ("me1-121", "me1-100", "sv9-30", 1),
        ("me2-89", "sve-2", "sve-3", 7),
        ("me2pt5-185", "sv9-49", "sve-4", 4),
        ("me6-89", "me2-85", "me1-121", 3),
        ("me6-89", "me1-120", "me1-121", 3),
    ] {
        let mut g = setup(trainer);
        let good = id(allowed);
        g.seats[0].deck = vec![good; max + 1];
        g.seats[0].deck.push(id(denied));
        if trainer == "me2pt5-185" {
            no_play(&g);
            g.seats[0].hand.push(id("sve-1"));
        }
        play(&mut g);
        if trainer == "me2pt5-185" {
            pick(&mut g, 0, 0);
            assert!(g.seats[0].discard.contains(&id("sve-1")));
        }
        for _ in 0..max {
            assert_eq!(g.legal(), [resolve(0, good), Action::Skip], "{trainer}");
            pick(&mut g, 0, good);
        }
        assert_eq!(g.phase, Phase::Main);
        assert_eq!(g.seats[0].public_picks, vec![good; max]);
        assert_eq!(g.seats[0].hand, vec![good; max])
    }
}

#[test]
fn grimsley_reveals_only_seven_allows_evolutions_and_keeps_the_unseen_top() {
    let mut g = setup("me2-90");
    g.turn = 1;
    no_play(&g);
    g.turn = 3;
    g.seats[0].deck = vec![id("sve-2"), id("sve-3")];
    g.seats[0].deck.extend([id("sve-1"); 6]);
    g.seats[0].deck.push(id("sv9-98"));
    play(&mut g);
    assert_eq!(g.observe().visible_top.len(), 7);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].field[1].top(), id("sv9-98"));
    assert_eq!(&g.seats[0].deck[6..], &[id("sve-2"), id("sve-3")])
}

#[test]
fn misty_attaches_to_a_single_target_then_ends_the_turn_even_if_no_card_is_found() {
    let mut g = setup("me5-80");
    g.seats[0].deck = vec![id("sve-3"); 6];
    g.seats[0].field.push(unit("sv9-30"));
    play(&mut g);
    let mut skip = g.clone();
    step(&mut skip, Action::Skip);
    assert_eq!(skip.actor, 1);
    pick(&mut g, 1, id("sve-3"));
    for _ in 0..3 {
        assert_eq!(g.legal(), [resolve(1, id("sve-3")), Action::Skip]);
        pick(&mut g, 1, id("sve-3"));
    }
    assert_eq!(g.actor, 1);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-3"); 4]);
    assert!(!g.seats[0].trainer.geeta)
}

#[test]
fn recovery_limits_water_categories_independently_and_returns_fighting_cards_to_hand() {
    let mut g = setup("me4-78");
    g.seats[0].discard = vec![id("sv5-44"); 4];
    g.seats[0].discard.extend([id("sve-3"); 4]);
    play(&mut g);
    for _ in 0..3 {
        pick(&mut g, 0, 0)
    }
    for _ in 0..3 {
        assert_eq!(g.legal(), [resolve(0, 1), Action::Skip]);
        pick(&mut g, 0, 1)
    }
    assert_eq!(
        g.seats[0].discard,
        [id("sv5-44"), id("sve-3"), id("me4-78")]
    );
    assert_eq!(g.seats[0].revealed_returns.len(), 6);
    assert!(g.seats[0].hand.is_empty());

    let mut g = setup("me3-85");
    g.seats[0].discard = vec![id("sve-6"); 5];
    play(&mut g);
    for _ in 0..4 {
        pick(&mut g, 0, 0)
    }
    assert_eq!(g.seats[0].hand, [id("sve-6"); 4])
}

#[test]
fn attachment_recovery_filters_targets_and_keeps_a_pair_together() {
    let mut g = setup("me2-94");
    g.seats[0].field = vec![unit("sv6-95"), unit("sv5-44"), unit("sv6-95")];
    g.seats[0].discard = vec![id("sve-2"), id("sve-5")];
    play(&mut g);
    assert_eq!(g.legal(), [resolve(2, 1)]);
    pick(&mut g, 2, 1);
    assert_eq!(g.seats[0].field[2].energy, [id("sve-5")]);

    for trainer in ["me3-84", "me4-79"] {
        let mut g = setup(trainer);
        g.seats[0].field.extend([unit("sv9-105"), unit("sv9-105")]);
        g.seats[0].discard = vec![id("sve-8"), id("sve-8"), id("sve-2")];
        if trainer == "me3-84" {
            no_play(&g);
            g.seats[1].prizes.pop();
        }
        play(&mut g);
        pick(&mut g, 2, 0);
        assert!(!g.legal().contains(&resolve(1, 0)));
        assert!(g.legal().contains(&Action::Skip));
        assert_eq!(g.legal().contains(&resolve(2, 1)), trainer == "me3-84");
        pick(&mut g, 2, 0);
        assert_eq!(g.seats[0].field[2].energy, [id("sve-8"); 2])
    }
}

#[test]
fn blowtorch_requires_payment_and_distinguishes_tools_special_energy_and_stadium() {
    let mut g = setup("me2-86");
    g.stadium = Some((0, id("me2-85")));
    g.seats[1].field[0].energy = vec![id("sve-3"), id("sv5-161")];
    g.seats[1].field[0].tool = Some(id("zsv10pt5-79"));
    no_play(&g);
    g.seats[0].hand.push(id("sve-2"));
    play(&mut g);
    assert_eq!(g.seats[0].discard, [id("me2-86"), id("sve-2")]);
    assert_eq!(g.legal(), [resolve(0, 1), resolve(0, 2), resolve(1, 0)]);
    let mut stadium = g.clone();
    pick(&mut stadium, 1, 0);
    assert!(stadium.stadium.is_none());
    assert_eq!(stadium.seats[0].discard.last(), Some(&id("me2-85")));
    pick(&mut g, 0, 2);
    assert_eq!(g.seats[1].discard, [id("zsv10pt5-79")]);
    assert_eq!(g.seats[1].field[0].energy.len(), 2);

    let mut g = setup("me5-81");
    g.seats[1].field[0].energy = vec![id("sve-3"), id("sv5-161")];
    no_play(&g);
    g.seats[0].last_ko = g.turn - 1;
    play(&mut g);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[1].discard, [id("sve-3")]);
}

#[test]
fn opponent_hand_inspection_is_private_and_starts_after_commitment() {
    let mut g = setup("me3-73");
    let hand = vec![id("sv9-30"), id("sv5-161"), id("sve-3"), id("sv9-30")];
    g.seats[1].hand = hand.clone();
    assert!(g.observe().inspected_hand.is_empty());
    let mut other = g.clone();
    other.seats[1].hand = vec![id("sv9-30"); 4];
    assert_eq!(g.legal(), other.legal());
    play(&mut g);
    assert_eq!(g.observe().inspected_hand.len(), 4);
    assert!(!g.legal().contains(&Action::Skip));
    pick(&mut g, 0, id("sv5-161"));
    assert_eq!(g.seats[1].deck[0], id("sv5-161"));
    assert!(g.observe().inspected_hand.is_empty());
    play(&mut other);
    assert_eq!(other.legal(), [Action::Skip]);
    step(&mut other, Action::Skip);
    assert_eq!(other.seats[1].hand.len(), 4);

    let mut g = setup("me4-77");
    g.seats[1].hand = hand.clone();
    play(&mut g);
    step(&mut g, Action::Skip);
    assert_eq!(g.seats[0].hand.len(), 2);
    assert_eq!(g.seats[1].hand, hand)
}

#[test]
fn healing_uses_the_right_amount_and_only_wally_returns_energy() {
    let mut g = setup("me1-132");
    g.seats[0].field.push(unit("me1-100"));
    let energy = [id("sve-2"), id("sv5-161")];
    g.seats[0].field[1].energy = energy.to_vec();
    no_play(&g);
    g.seats[0].field[1].damage = 230;
    play(&mut g);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[0].hand, energy);
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(g.seats[0].field[1].damage, 0);
    let mut g = setup("me2-91");
    g.seats[0].field[0].damage = 100;
    g.seats[0].field[0].energy = vec![id("sve-2"); 2];
    no_play(&g);
    g.seats[0].field[0].energy.push(id("sve-2"));
    play(&mut g);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].field[0].damage, 20);
    assert_eq!(g.seats[0].field[0].energy.len(), 3);

    let mut g = setup("me3-75");
    g.seats[0].field.push(unit("sv9-56"));
    g.seats[0].field[0].damage = 30;
    g.seats[0].field[1].damage = 160;
    play(&mut g);
    assert_eq!(g.legal(), [resolve(1, 0)]);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[0].field[1].damage, 10);

    let mut g = setup("me6-101");
    g.seats[0].discard = vec![id("me6-101"); 2];
    g.seats[0].field[0].damage = 100;
    play(&mut g);
    pick(&mut g, 0, 0);
    assert_eq!(g.seats[0].field[0].damage, 10);
}

#[test]
fn bell_respects_darkness_galette_removes_one_condition_and_grisham_heals_both_sides() {
    let mut g = setup("me5-75");
    g.seats[1].field[0] = unit("sv9-98");
    play(&mut g);
    assert_eq!(
        g.seats[0].field[0].status.special,
        Some(Condition::Confused)
    );
    assert_eq!(g.seats[1].field[0].status.special, None);
    let u = &mut g.seats[0].field[0];
    u.damage = 80;
    u.status.poisoned = true;
    u.status.poison_extra = 30;
    u.status.burned = true;
    g.seats[0].hand.push(id("me3-78"));
    play(&mut g);
    assert_eq!(g.legal(), [resolve(0, 1), resolve(0, 2), resolve(0, 3)]);
    pick(&mut g, 0, 1);
    let u = &g.seats[0].field[0];
    assert_eq!(u.damage, 60);
    assert!(u.status.burned && !u.status.poisoned && u.status.poison_extra == 0);
    assert_eq!(u.status.special, Some(Condition::Confused));
    g.seats[1].field[0].damage = 80;
    g.seats[1].field.push(unit("sv5-44"));
    g.seats[1].field[1].damage = 30;
    g.seats[0].hand.push(id("me6-93"));
    play(&mut g);
    assert_eq!(g.seats[0].field[0].damage, 10);
    assert_eq!(g.seats[1].field[0].damage, 30);
    assert_eq!(g.seats[1].field[1].damage, 0);
}

#[test]
fn naveen_and_gwynn_require_the_right_discards_before_drawing() {
    let mut g = setup("me3-79");
    g.seats[0].hand.extend([id("sve-2"); 6]);
    play(&mut g);
    for _ in 0..2 {
        assert!(!g.legal().contains(&Action::Skip));
        pick(&mut g, 0, 0);
    }
    step(&mut g, Action::Skip);
    assert_eq!(g.seats[0].hand.len(), 5);
    assert_eq!(g.seats[0].discard.len(), 3);
    let mut g = setup("me5-78");
    g.seats[0].hand.push(id("sv9-30"));
    no_play(&g);
    g.seats[0].hand.extend([id("sv5-44"); 3]);
    play(&mut g);
    assert_eq!(g.legal(), [resolve(0, 1)]);
    pick(&mut g, 0, 1);
    assert_eq!(g.seats[0].hand.len(), 3);
    let mut one = g.clone();
    step(&mut one, Action::Skip);
    assert_eq!(one.seats[0].hand.len(), 6);
    pick(&mut g, 0, 1);
    assert_eq!(g.seats[0].hand.len(), 8)
}

#[test]
fn red_card_bottoms_the_old_hand_while_shovel_mills_from_the_top() {
    let mut g = setup("me4-82");
    g.seats[1].hand = vec![id("sve-1"); 4];
    g.seats[1].deck = vec![id("sve-2"); 6];
    no_play(&g);
    g.seats[1].prizes.truncate(3);
    play(&mut g);
    assert_eq!(g.seats[1].hand, [id("sve-2"); 3]);
    assert_eq!(&g.seats[1].deck[..4], &[id("sve-1"); 4]);
    g.seats[0].hand.push(id("me3-74"));
    g.seats[0].deck = vec![id("sve-1"), id("sve-2"), id("sve-3")];
    play(&mut g);
    assert_eq!(g.seats[0].deck, [id("sve-1")]);
    assert_eq!(&g.seats[0].discard[2..], &[id("sve-3"), id("sve-2")])
}

#[test]
fn jett_counts_mega_only_and_tate_returns_only_under_a_legendary_stadium() {
    let mut g = setup("me5-79");
    no_play(&g);
    g.seats[1].field.extend([unit("me1-100"), unit("me1-100")]);
    play(&mut g);
    assert_eq!(g.seats[0].hand.len(), 2);
    for (stadium, returns) in [("me2-85", false), ("me6-94", true)] {
        let mut g = setup("me6-102");
        g.stadium = Some((1, id(stadium)));
        g.stadium_partner = returns.then(|| id("me6-95"));
        g.seats[0].deck = vec![id("sve-3")];
        play(&mut g);
        assert_eq!(g.seats[0].hand.len(), 1 + usize::from(returns));
        assert_eq!(g.seats[0].hand.contains(&id("me6-102")), returns);
        assert_eq!(g.seats[0].discard.is_empty(), returns);
        assert!(g.supported);
    }
}

#[test]
fn lifeboat_blocks_timepiece_but_preserves_wally_healing() {
    let mut g = setup("me1-128");
    g.seats[1].field.push(unit("sv6-50"));
    g.seats[0].field[0].stack = ["sv6pt5-18", "sv6pt5-19"].map(id).to_vec();
    no_play(&g);
    g.seats[0].hand.push(id("me1-132"));
    let mut mega = unit("me1-100");
    mega.damage = 180;
    mega.energy.push(id("sve-3"));
    g.seats[0].field.push(mega);
    play(&mut g);
    pick(&mut g, 1, 0);
    assert_eq!(g.seats[0].field[1].damage, 0);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-3")]);
    assert_eq!(g.seats[0].hand, [id("me1-128")]);
}
