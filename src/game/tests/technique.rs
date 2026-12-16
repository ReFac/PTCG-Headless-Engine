use super::{announce as attack, *};

fn target(g: &mut Game<'_>, which: usize) {
    choose(g, |a| matches!(a,Action::Resolve{slot,..} if *slot==which));
}

#[test]
fn cooldown_blocks_only_named_move_for_one_turn() {
    let mut g = battle("sv5-1", 1);
    attack(&mut g, 1);
    end(&mut g);
    assert_eq!(g.actor, 0);
    assert!(g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 0, .. })));
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Attack { attack: 1, .. })));
    for _ in 0..2 {
        end(&mut g);
    }
    attack(&mut g, 1);
    assert_eq!(g.seats[1].field[0].damage, 120);
}

#[test]
fn attack_switch_keeps_reaction_on_attacker_then_clears_status() {
    let mut g = battle("sv5-40", 0);
    g.seats[0].field[0].status.poisoned = true;
    g.seats[0].field.push(en("sv5-3"));
    g.seats[1].field[0].status.counter_stance = Some((1, 3));
    attack(&mut g, 0);
    assert_eq!(g.actor, 0);
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Skip)));
    target(&mut g, 1);
    assert_eq!(g.seats[0].field[1].top(), id("sv5-40"));
    assert_eq!(g.seats[0].field[1].damage, 10);
    assert_eq!(g.seats[0].field[1].status, Status::default());
    assert_eq!(g.seats[0].field[0].damage, 0);
}

#[test]
fn defending_bot_chooses_own_replacement_and_discard() {
    let mut g = battle("sv5-106", 0);
    g.seats[1].field.push(en("sv5-3"));
    attack(&mut g, 0);
    assert_eq!((g.actor, g.turn), (1, 3));
    target(&mut g, 1);
    assert_eq!((g.actor, g.turn), (1, 4));
    assert_eq!(g.seats[1].field[1].damage, 50);
    assert_eq!(g.seats[1].field[0].damage, 0);
    let mut g = battle("zsv10pt5-57", 0);
    g.seats[1].hand = vec![id("sve-2"), id("sve-3")];
    attack(&mut g, 0);
    assert_eq!(g.actor, 1);
    choose(&mut g, |a| matches!(a, Action::Resolve { index: 1, .. }));
    assert_eq!(g.seats[1].discard, [id("sve-3")]);
    assert_eq!(g.seats[1].hand[0], id("sve-2"));
    assert_eq!((g.actor, g.turn), (1, 4));
}

#[test]
fn selected_bench_is_damaged_only_after_switch() {
    let mut g = battle("sv5-112", 0);
    g.seats[1].field.push(en("sv5-44"));
    attack(&mut g, 0);
    assert_eq!(g.actor, 0);
    target(&mut g, 1);
    assert_eq!(g.seats[1].field[0].top(), id("sv5-44"));
    assert_eq!(g.seats[1].field[0].damage, 30);
    assert_eq!(g.seats[1].field[1].damage, 0);
    assert_eq!((g.actor, g.turn), (1, 4));
}

#[test]
fn private_hand_only_visible_during_committed_inspection() {
    let mut g = battle("sv5-126", 0);
    g.seats[1].hand = vec![id("sve-3"), id("sve-2")];
    assert!(g.observe().inspected_hand.is_empty());
    attack(&mut g, 0);
    assert_eq!(g.observe().inspected_hand, [id("sve-2"), id("sve-3")]);
    target(&mut g, 0);
    assert!(g.observe().inspected_hand.is_empty());
}

#[test]
fn wounded_and_switched_quotes_match_damage_before_weakness() {
    let mut g = battle("sv6-2", 0);
    g.seats[0].field[0].damage = 60;
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(90));
    attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 90);
    let mut g = battle("rsv10pt5-30", 0);
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(30));
    g.seats[0].field.push(en("sv5-3"));
    g.seats[0].switch(1);
    g.seats[0].switch(1);
    assert_eq!(g.observe().attack_info[0].scaled_damage, Some(120));
    g.seats[1].field[0] = en("rsv10pt5-30");
    attack(&mut g, 0);
    assert_eq!(g.seats[1].field[0].damage, 120);
    assert!(!g.seats[0].field[0].moved_active);
}

#[test]
fn simultaneous_status_respects_effect_immunity_but_damage_barrier_does_not_stop_status() {
    for shield in [true, false] {
        let mut g = battle("sv6-27", 0);
        if shield {
            g.seats[1].field[0].status.shield_until = 3;
        } else {
            g.seats[1].field[0].status.damage_shield_until = 3;
        }
        attack(&mut g, 0);
        let u = &g.seats[1].field[0];
        assert_eq!(u.status.special, (!shield).then_some(Condition::Confused));
        assert_eq!(u.damage, if shield { 0 } else { 20 });
    }
}

#[test]
fn damage_bypass_still_applies_weakness_and_ignores_barrier() {
    let mut g = battle("sv5-119", 1);
    g.seats[1].field[0].status.shield_until = 3;
    g.seats[1].field[0].status.reduce_until = 3;
    g.seats[1].field[0].status.reduction = 50;
    attack(&mut g, 1);
    assert_eq!(g.seats[1].field[0].damage, 130);
}

#[test]
fn optional_recovery_stays_optional_after_first_pick() {
    let mut g = battle("sv6-19", 0);
    g.seats[0].discard = vec![id("sv5-3"), id("sv5-44")];
    attack(&mut g, 0);
    target(&mut g, 0);
    skip(&mut g);
    assert_eq!(g.seats[0].discard, [id("sv5-44")]);
    assert_eq!(g.seats[0].hand, [id("sv5-3")]);
    assert_eq!(g.seats[0].public_picks, [id("sv5-3")]);
}

#[test]
fn deck_evolution_filters_by_parent_and_preserves_damage() {
    let mut g = battle("sv6-135", 0);
    let selected = id("sv8pt5-14");
    g.seats[0].deck = vec![id("sv5-4"), selected];
    g.seats[0].field[0].damage = 10;
    g.seats[0].field[0].status.poisoned = true;
    assert!(g.observe().searchable.is_empty());
    attack(&mut g, 0);
    assert_eq!(g.legal().len(), 2);
    choose(
        &mut g,
        |a| matches!(a,Action::Resolve{index,..} if *index==selected),
    );
    let u = &g.seats[0].field[0];
    assert_eq!(u.stack, [id("sv6-135"), selected]);
    assert_eq!(u.damage, 10);
    assert_eq!(u.status, Status::default());
    assert_eq!(g.seats[0].deck, [id("sv5-4")]);
}

#[test]
fn distributed_deck_energy_never_duplicates_cards() {
    let mut g = battle("sv8-134", 0);
    g.seats[0].deck = vec![id("sv5-4"), id("sve-1"), id("sve-1")];
    g.seats[0].field.push(en("sv5-44"));
    attack(&mut g, 0);
    assert_eq!(g.legal().len(), 3);
    target(&mut g, 1);
    target(&mut g, 0);
    assert_eq!(g.seats[0].field[1].energy, [id("sve-1")]);
    assert_eq!(g.seats[0].field[0].energy, [id("sve-3"), id("sve-1")]);
    assert_eq!(g.seats[0].deck, [id("sv5-4")]);
    assert_eq!((g.actor, g.turn), (1, 4));
}

#[test]
fn eight_counters_bypass_damage_reduction_and_are_assigned_individually() {
    let mut g = zh_fixture();
    let mut u = cn("cn-8fa0823f11a8e2c9");
    u.energy = vec![zh("基本超能量"); 3];
    g.seats[0].field[0] = u;
    g.seats[1].field[0].status.damage_shield_until = 3;
    attack(&mut g, 1);
    for i in 0..8 {
        assert_eq!(g.turn, 3);
        target(&mut g, i % 2);
    }
    assert_eq!(g.turn, 4);
    assert_eq!(g.seats[1].field[0].damage, 40);
    assert_eq!(g.seats[1].field[1].damage, 40);
}

#[test]
fn templates_reject_mismatched_names_operators_and_unknown_tails() {
    let t = crate::attacks::technique;
    let only = "During your next turn, this Pokémon can't use Only.";
    assert_eq!(
        t("Only", only, "30"),
        Some(Effect::Process(Technique::Cooldown))
    );
    assert_eq!(t("Other", only, "30"), None);
    assert_eq!(t("Only", only, "30+"), None);
    assert_eq!(t("Only", &format!("{only} Draw a card."), "30"), None);
    assert_eq!(
        t("A", "将对手牌库上方2张卡牌放于弃牌区。额外效果。", ""),
        None
    );
}

#[test]
fn bait_discloses_only_after_commitment_and_allows_zero_one_or_two_basics() {
    for count in 0..=2 {
        let mut g = battle("sv5-124", 0);
        let basic = id("sv5-3");
        let mut initial = vec![id("sve-1"), basic, id("sv5-4"), basic];
        g.seats[1].hand = initial.clone();
        initial.sort_unstable();
        assert!(g.observe().inspected_hand.is_empty());
        attack(&mut g, 0);
        assert_eq!(g.observe().inspected_hand, initial);
        for _ in 0..count {
            let a = g.legal();
            assert_eq!(a.len(), 2);
            assert!(matches!(a[0],Action::Resolve{slot:0,index} if index==basic));
            g.step(0).unwrap();
        }
        if count < 2 {
            skip(&mut g);
        }
        assert_eq!((g.actor, g.turn), (1, 4));
        assert_eq!(g.seats[1].field.len(), count + 1);
        assert_eq!(g.seats[1].hand.len(), 5 - count);
        assert!(g.seats[1].field[1..]
            .iter()
            .all(|u| u.top() == basic && u.entered == 3));
        assert!(g.observe().inspected_hand.is_empty());
    }
}

#[test]
fn bait_respects_capacity_and_reveals_even_when_cannot_place() {
    let mut g = battle("sv5-124", 0);
    g.seats[1].field.extend((0..5).map(|_| en("sv5-3")));
    g.seats[1].hand = vec![id("sv5-44")];
    attack(&mut g, 0);
    assert_eq!(g.observe().inspected_hand, [id("sv5-44")]);
    assert!(matches!(g.legal()[..], [Action::Skip]));
    g.step(0).unwrap();
    assert_eq!(g.seats[1].field.len(), 6);
}

#[test]
fn rest_prevents_paid_retreat_only_during_next_own_turn() {
    let mut g = battle("sv8-145", 0);
    g.seats[0].field[0].energy.push(id("sve-1"));
    g.seats[0].field[0].damage = 50;
    g.seats[0].field.push(en("sv5-3"));
    assert!(g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Retreat { .. })));
    attack(&mut g, 0);
    assert_eq!(g.seats[0].field[0].damage, 0);
    end(&mut g);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Retreat { .. })));
    for _ in 0..2 {
        end(&mut g);
    }
    choose(&mut g, |a| matches!(a, Action::Retreat { .. }));
    assert_eq!(g.seats[0].field[1].status, Status::default());
}

#[test]
fn screech_applies_after_weakness_only_to_original_defender() {
    for (mist, switch, expected) in [(false, false, 70), (true, false, 40), (false, true, 40)] {
        let mut g = battle("me55-110", 0);
        if mist {
            g.seats[1].field[0].energy.push(id("sv5-161"));
        }
        attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, 0);
        if switch {
            g.seats[1].field.push(en("sv5-44"));
            g.seats[1].switch(1);
            g.seats[1].switch(1);
        }
        end(&mut g);
        let mut attacker = en("sv5-44");
        attacker.energy.push(id("sve-3"));
        g.seats[0].field.push(attacker);
        choose(&mut g, |a| matches!(a, Action::Retreat { .. }));
        attack(&mut g, 0);
        assert_eq!(g.seats[1].field[0].damage, expected);
    }
}

#[test]
fn bench_replacement_does_not_inherit_tera_prize_bonus() {
    let mut g = battle("sv5-40", 0);
    g.briar = true;
    g.seats[0].field.push(en("sv8pt5-14"));
    g.seats[1].field[0].damage = 200;
    g.seats[1].field.push(en("sv5-44"));
    attack(&mut g, 0);
    target(&mut g, 1);
    assert_eq!(g.seats[0].prizes.len(), 4);
    assert_eq!(g.seats[0].field[0].top(), id("sv8pt5-14"));
}

#[test]
fn attack_for_an_item_does_not_chain_a_tool_search_or_count_as_drawing() {
    let mut g = battle("sv5-47", 0);
    let item = id("sv5-144");
    let tool = id("sv5-154");
    g.seats[0].deck = vec![item, tool];
    let before = g.seats[0].draw_count;
    assert!(g.observe().searchable.is_empty());
    attack(&mut g, 0);
    assert_eq!(g.search, Some((Trainer::FindItem, 1)));
    assert_eq!(g.legal().len(), 2);
    choose(&mut g, |a| matches!(a,Action::Pick{card} if *card==item));
    assert_eq!(g.seats[0].deck, [tool]);
    assert_eq!(g.seats[0].hand, [item]);
    assert_eq!(g.seats[0].public_picks, [item]);
    assert_eq!(g.seats[0].draw_count, before);
    assert_eq!((g.actor, g.turn, g.phase), (1, 4, Phase::Main));
    assert!(g.observe().searchable.is_empty());
}

#[test]
fn special_energy_is_searchable_only_for_unrestricted_energy_search() {
    let special = id("sv5-161");
    let grass = id("sve-1");
    let water = id("sve-3");
    let mut g = battle("sv8-155", 0);
    g.seats[0].deck = vec![special, grass, water, id("sv5-144")];
    attack(&mut g, 0);
    choose(&mut g, |a| matches!(a,Action::Pick{card} if *card==special));
    assert_eq!(g.search, Some((Trainer::FindEnergy, 3)));
    choose(&mut g, |a| matches!(a, Action::StopSearch));
    assert_eq!(g.seats[0].public_picks, [special]);

    let mut g = battle("me55-48", 0);
    g.seats[0].discard = vec![special, grass, water];
    attack(&mut g, 0);
    assert_eq!(g.legal().len(), 3);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Resolve { index: 0, .. })));
    choose(&mut g, |a| matches!(a, Action::Resolve { index: 2, .. }));
    skip(&mut g);
    assert_eq!(g.seats[0].discard, [special, grass]);
    assert_eq!(g.seats[0].hand, [water]);

    let mut g = battle("sv9-32", 0);
    g.seats[0].field.push(en("sv5-44"));
    g.seats[0].deck = vec![special, grass, water, water];
    attack(&mut g, 0);
    assert_eq!(g.legal().len(), 2);
    choose(
        &mut g,
        |a| matches!(a,Action::Resolve{slot:0,index} if *index==water),
    );
    skip(&mut g);
    assert_eq!(g.seats[0].field[0].energy.last(), Some(&water));
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(g.seats[0].deck.len(), 3);
}

#[test]
fn physical_energy_returns_to_hand_and_opponent_payments_are_explicit() {
    let mut g = battle("sv10-17", 0);
    let boomerang = id("sv6-166");
    g.seats[0].field[0].energy.push(boomerang);
    choose(
        &mut g,
        |a| matches!(a,Action::Attack{attack:0,discard} if discard==&[1]),
    );
    assert_eq!(g.seats[0].hand, [boomerang]);
    assert_eq!(g.seats[0].field[0].energy, [id("sve-1")]);
    assert!(g.seats[0].discard.is_empty());
    let mut g = battle("sv10-58", 0);
    g.seats[1].field[0].energy = vec![id("sve-1"), boomerang, id("sve-1")];
    attack(&mut g, 0);
    let combinations = g.observe().energy_choices;
    assert_eq!(combinations.len(), 2);
    let pay = combinations.iter().position(|e| e == &[1]).unwrap();
    choose(
        &mut g,
        |a| matches!(a,Action::Resolve{index,..} if *index==pay),
    );
    assert_eq!(g.seats[1].discard, [boomerang]);
    assert_eq!(g.seats[1].field[0].energy, [id("sve-1"); 2]);
    assert!(g.observe().energy_choices.is_empty());
}

#[test]
fn both_draw_and_draw_to_do_not_count_search_or_exceed_available_cards() {
    let mut g = battle("sv7-63", 0);
    g.seats[0].deck = vec![id("sve-1"), id("sve-3")];
    g.seats[1].deck = vec![id("sve-1"); 5];
    let before = g.audit_counts();
    attack(&mut g, 0);
    assert_eq!(g.seats[0].hand, [id("sve-3"), id("sve-1")]);
    assert_eq!(g.seats[1].hand.len(), 4); // includes the next turn's draw
    assert_eq!(g.audit_counts()[0].0, before[0].0 + 2);
    assert_eq!(g.audit_counts()[1].0, before[1].0 + 4);

    for n in [2, 7, 9] {
        let mut g = zh_fixture();
        g.seats[0].field[0] = cn("cn-713f3b788c45aab9");
        g.seats[0].hand = vec![zh("基本火能量"); n];
        let before = g.seats[0].draw_count;
        attack(&mut g, 0);
        assert_eq!(g.seats[0].hand.len(), n.max(7));
        assert_eq!(
            g.seats[0].draw_count - before,
            7u32.saturating_sub(n as u32)
        );
    }
}

#[test]
fn self_cooldown_and_opponent_disabling_effect_do_not_overwrite_each_other() {
    let mut g = battle("sv9-99", 0);
    g.seats[1].field[0] = en("sv5-1");
    g.seats[1].field[0].energy = vec![id("sve-1"); 2];
    g.seats[1].field[0].status.cooldown = Some((1, 4));
    attack(&mut g, 0);
    choose(&mut g, |a| matches!(a, Action::Resolve { index: 0, .. }));
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Attack { .. })));
    for _ in 0..2 {
        end(&mut g);
    }
    assert_eq!(
        g.legal()
            .iter()
            .filter(|a| matches!(a, Action::Attack { .. }))
            .count(),
        2
    );
}

#[test]
fn language_variants_compile_to_same_choices_and_effects() {
    let cn = zh_fixture();
    let en = fixture();
    for (zh_id, en_id) in [
        ("cn-e9e2d6d2bb80a5ba", "sv5-124"),
        ("cn-e032b83b3953a4b8", "sv8-145"),
        ("cn-3ef619a4938d5f86", "me55-110"),
        ("cn-0b72f41133ac6f0b", "me55-48"),
        ("cn-f7744afd18a55bff", "sv8-155"),
        ("cn-03f7394ca5cfd475", "sv7-93"),
        ("cn-0789f4f19dd80292", "sv8-151"),
        ("cn-088afa5725afd0fb", "sv8-134"),
        ("cn-8f593c52060bc3ef", "sv9-12"),
        ("cn-6fcddc2cddc9a00d", "rsv10pt5-30"),
    ] {
        let z = &cn.catalog.cards[zh(zh_id)].stats().attacks;
        let e = &en.catalog.cards[id(en_id)].stats().attacks;
        assert_eq!(z.len(), e.len());
        for (left, right) in z.iter().zip(e) {
            assert_eq!(
                (left.effect, left.damage, &left.cost),
                (right.effect, right.damage, &right.cost),
                "{zh_id} and {en_id}"
            );
        }
    }
}

#[test]
fn every_compiled_technique_resolves_with_conserved_inventory() {
    // Use a controlled board representing a point mid-game. Resolve once
    // taking the first target and once skipping all optional decisions.
    for base in [fixture(), zh_fixture()] {
        let cards = &base.catalog.cards;
        let mut exercised = 0;
        for (card_id, card) in cards.iter().enumerate() {
            let Kind::Pokemon(stats) = &card.kind else {
                continue;
            };
            for (which, m) in stats.attacks.iter().enumerate() {
                if !matches!(m.effect, Effect::Process(_) | Effect::Calculated(_)) {
                    continue;
                }
                let mut initial = base.clone();
                initial.seats[0].field[0] = armed(base.catalog, card_id, which);
                for p in &mut initial.seats {
                    let backup = p.field[0].top();
                    p.field.push(Unit::new(backup, 0));
                    p.field[1].damage = 10;
                    p.hand.push(cards.iter().position(Card::basic).unwrap());
                    p.discard.push(backup);
                    p.discard.push(
                        cards
                            .iter()
                            .position(|c| matches!(c.kind, Kind::Energy(_)))
                            .unwrap(),
                    );
                }
                initial.seats[1].field[0]
                    .energy
                    .push(initial.seats[1].discard[1]);
                // Exercise the action with its required teammates in play.
                if initial.link(0, 0) == Some(Link::PowerSaver) {
                    let ally = cards
                        .iter()
                        .position(|c| c.basic() && c.affiliation("火箭队的", "Team Rocket"))
                        .unwrap();
                    initial.seats[0].field.truncate(1);
                    for _ in 0..3 {
                        let mut ally = Unit::new(ally, 0);
                        ally.energy.push(initial.seats[0].discard[1]);
                        initial.seats[0].field.push(ally);
                    }
                }
                if initial.link(0, 0) == Some(Link::Lazy) {
                    let ex = cards
                        .iter()
                        .position(|c| c.basic() && c.stats().prizes > 1)
                        .unwrap();
                    initial.seats[1].field.push(Unit::new(ex, 0));
                }
                // Some moves can only be announced on turn two or after
                // another named move. Exercise them on a legal board too.
                use techniques::commands::{Command::OngoingRule, Ongoing::*};
                if let Effect::Process(Technique::Execute(OngoingRule(rule))) = m.effect {
                    match rule {
                        SecondSupporter | SecondShuffle => {
                            initial.first = 1;
                            initial.turn = 2;
                        }
                        Combo => initial.seats[0].field[0].previous_move = Some((1, 0, card_id)),
                        _ => {}
                    }
                }
                let Some(action) = initial
                    .legal()
                    .iter()
                    .position(|a| matches!(a,Action::Attack{attack,..} if *attack==which))
                else {
                    panic!("unusable attack on {}: {:?}", card.id, m.effect)
                };
                let before = initial.inventory();
                for skip in [false, true] {
                    let mut g = initial.clone();
                    g.step(action).unwrap();
                    for _ in 0..24 {
                        if g.turn != initial.turn || g.outcome.is_some() {
                            break;
                        }
                        assert!(
                            matches!(g.phase, Phase::Resolve | Phase::Search | Phase::Promote),
                            "unexpected main phase after {} {:?}",
                            card.id,
                            m.effect
                        );
                        let actions = g.legal();
                        assert!(!actions.is_empty(), "{} {:?}", card.id, m.effect);
                        let i = if skip {
                            actions
                                .iter()
                                .position(|a| matches!(a, Action::Skip | Action::StopSearch))
                                .unwrap_or(0)
                        } else {
                            0
                        };
                        g.step(i).unwrap();
                    }
                    assert!(
                        g.turn != initial.turn || g.outcome.is_some(),
                        "stuck after {} {:?}",
                        card.id,
                        m.effect
                    );
                    assert_eq!(g.inventory(), before, "{} {:?}", card.id, m.effect);
                }
                exercised += 1;
            }
        }
        assert!(exercised > 100, "missing compiled attack fixtures");
    }
}
