use super::{owned as all_cards, resolve as select, *};
use Link::*;

fn activate(g: &mut Game<'_>, slot: usize, target: usize) {
    choose(
        g,
        |a| matches!(a,Action::Power{slot:s,target:t,..} if (*s,*t)==(slot,target)),
    )
}
fn attack(g: &mut Game<'_>) {
    choose(g, |a| matches!(a, Action::Attack { .. }))
}
fn retreat(g: &mut Game<'_>, slot: usize) {
    choose(g, |a| matches!(a,Action::Retreat{slot:i,..} if *i==slot))
}

#[test]
fn energy_charge_removes_only_a_basic_energy_and_preserves_manual_attachment() {
    for (mut g, card, energy) in [
        (zh_fixture(), zh("cn-b9d3875b7452a85e"), zh("基本火能量")),
        (fixture(), id("sv10-20"), id("sve-2")),
    ] {
        g.seats[0].field[0] = Unit::new(card, 0);
        g.seats[0].discard = vec![card, energy];
        activate(&mut g, 0, 0);
        assert_eq!(g.seats[0].field[0].energy, [energy]);
        assert_eq!(g.seats[0].discard, [card]);
        assert!(!g.attached);
        assert!(!g
            .legal()
            .iter()
            .any(|a| matches!(a, Action::Power { slot: 0, .. })));
    }
}
#[test]
fn bench_and_energy_counts_change_cost_and_hp_immediately() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-660bd75ee4d8f2e0");
    let initial = g.quotes()[0].cost.len();
    g.seats[1].field.push(cn("cn-984053263ac7bde3"));
    assert_eq!(initial - 1, g.quotes()[0].cost.len());
    g.seats[1].field[0] = cn("cn-ef43586288e62667");
    assert_eq!(initial, g.quotes()[0].cost.len());
    g.seats[0].field[1] = cn("cn-a26778a47bc034e3");
    let hp = g.hp(0, 1);
    g.seats[0].field[1].energy = vec![zh("薄雾能量"); 2];
    assert_eq!(g.hp(0, 1), hp + 100);
    g.seats[1].field[0] = cn("cn-94fd8bd9dd33d426");
    assert_eq!(g.hp(0, 1), hp);
    assert_eq!(g.link(0, 1), None);
}
#[test]
fn damage_prevention_differs_from_effect_and_counter_immunity() {
    let mut g = zh_fixture();
    g.seats[1].field.push(cn("cn-6e13f4af7744d8bd"));
    assert!(!g.protected(1, 1));
    assert!(g.counter_protected(1, 1));
    g.hit_bench(1, 1, 30);
    assert_eq!(g.seats[1].field[1].damage, 30);
    g.seats[1].field[2] = cn("cn-363a7cdf882d2e30");
    assert!(g.protected(1, 1));
    g.hit_bench(1, 1, 30);
    assert_eq!(g.seats[1].field[1].damage, 30);
    g.seats[1].field[1] = cn("cn-82861c863ca1c7f0");
    g.hit_bench(1, 1, 50);
    assert!(g.audit_coins().is_empty());
    g.seats[1].field.pop();
    g.hit_bench(1, 1, 50);
    assert_eq!(g.audit_coins().len(), 1);
    assert_eq!(
        g.seats[1].field[1].damage,
        if g.audit_coins()[0] { 0 } else { 50 }
    )
}
#[test]
fn sturdy_only_prevents_a_damage_knockout_from_full_health() {
    let mut g = zh_fixture();
    g.seats[1].field[0] = cn("cn-cfbd2879ac292227");
    let hp = g.hp(1, 0);
    g.strike_damage(0, 600, false);
    assert_eq!(g.seats[1].field[0].damage, hp - 10);
    g.strike_damage(0, 100, false);
    assert!(g.seats[1].field[0].damage >= hp);
    g.seats[1].field[0] = cn("cn-06f29d41924b4447");
    g.strike_damage(0, 200, true);
    assert_eq!(g.seats[1].field[0].damage, 0);
    g.strike_damage(0, 190, true);
    assert_eq!(g.seats[1].field[0].damage, 190)
}
#[test]
fn checkup_counts_poison_burn_and_healing_then_handles_sleep() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-07e239abebd7a697");
    g.seats[0].field[1] = cn("cn-853705ae3d1d393c");
    g.seats[1].field[0] = cn("cn-7a32feee2992d401");
    g.seats[1].field[1] = cn("cn-d32eb73bfd1590f1");
    let s = &mut g.seats[1].field[0].status;
    s.apply(Condition::Poisoned);
    s.apply(Condition::Burned);
    s.apply(Condition::Asleep);
    end(&mut g);
    assert_eq!(g.audit_coins().len(), 3);
    assert_eq!(g.seats[1].field[0].damage, 60 + 50 - 20);
    let awake = g.audit_coins()[1] && g.audit_coins()[2];
    assert_eq!(g.seats[1].field[0].status.special.is_none(), awake);
}
#[test]
fn healing_and_curse_observe_only_hand_attachments() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-054ee34a956e9fb9");
    g.seats[0].field[1] = cn("cn-b9d3875b7452a85e");
    g.seats[0].field[1].damage = 100;
    g.seats[1].field[1] = cn("cn-1401576234229e77");
    g.seats[0].hand = vec![zh("基本火能量")];
    g.seats[0].discard = g.seats[0].hand.clone();
    activate(&mut g, 1, 1);
    assert_eq!(g.seats[0].field[1].damage, 100);
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 1, .. }));
    assert_eq!(g.seats[0].field[1].damage, 30);
    assert_eq!(g.seats[0].field[1].history.healed, g.turn);
}
#[test]
fn charged_counterattack_and_recovery_resolve_before_ko() {
    let mut g = zh_fixture();
    g.seats[1].field[0] = cn("cn-8811783ea8c45366");
    g.seats[1].field[0].energy = vec![zh("基本钢能量"); 2];
    g.strike_damage(0, 600, false);
    g.finish_turn();
    assert_eq!(g.seats[0].field[0].damage, 40);
    assert_eq!(g.seats[0].prizes.len(), 4);
    let mut g = zh_fixture();
    g.seats[1].field[0] = cn("cn-06fa35ef68abd6ad");
    g.seats[1].field[0].energy = vec![zh("基本水能量"); 2];
    g.strike_damage(0, 600, false);
    g.finish_turn();
    assert_eq!(
        (g.actor, g.pending),
        (1, Some(Pending::Ability(EmergencyCarry, 0)))
    );
    assert_eq!(g.seats[0].prizes.len(), 6);
    assert!(!g.legal().contains(&Action::Skip));
    select(&mut g, 1, 1);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[1].field[0].energy.len(), 2);
}
#[test]
fn switched_active_can_place_counters_and_lava_zone_burns_once() {
    let mut g = zh_fixture();
    g.seats[0].field[0].energy = vec![zh("基本火能量"); 2];
    g.seats[0].field[1] = cn("cn-a212d93fd44eddd5");
    g.seats[1].field[1] = cn("cn-5549f60cf734d30a");
    retreat(&mut g, 1);
    assert!(g.seats[0].field[0].status.burned);
    assert_eq!(g.pending, Some(Pending::Ability(Tachyon, 0)));
    select(&mut g, 1, 0);
    assert_eq!(g.seats[1].field[1].damage, 20);
    assert!(g.hit.is_none());
    assert_eq!((g.phase, g.actor), (Phase::Main, 0));
}
#[test]
fn hero_form_cannot_be_played_directly_and_swaps_only_the_top_card() {
    let mut g = zh_fixture();
    let base = zh("cn-c0945d6dd38209b9");
    let hero = zh("cn-6fcb089db54f965c");
    let card = &g.catalog.cards[hero];
    assert!(!g.hand_mon_allowed(0, card));
    let mut u = Unit::new(base, 0);
    u.tool = Some(zh("气球"));
    u.damage = 30;
    u.energy = vec![zh("基本水能量")];
    g.seats[0].field[0] = u;
    g.seats[0].deck.push(hero);
    retreat(&mut g, 1);
    assert_eq!(g.pending, Some(Pending::Ability(ZeroToHero, 1)));
    assert!(g.observe().searchable.is_empty());
    select(&mut g, 0, 0);
    assert!(g.observe().searchable.contains(&hero));
    select(&mut g, 0, hero);
    let unit = &g.seats[0].field[1];
    assert_eq!(
        (unit.top(), unit.damage, unit.tool),
        (hero, 30, Some(zh("气球")))
    );
    assert_eq!(unit.energy, [zh("基本水能量")]);
    assert!(g.seats[0].deck.contains(&base));
}
#[test]
fn private_window_is_invisible_until_commit_and_cannot_expand() {
    let mut g = zh_fixture();
    let e = zh("基本草能量");
    g.seats[0].deck = vec![e; 10];
    g.seats[0].field[1] = cn("cn-2bc953b61bb4f2a5");
    assert!(g.trigger_link(0, 1, true));
    assert!(g.observe().visible_top.is_empty());
    select(&mut g, 0, 0);
    for n in (1..=8).rev() {
        assert_eq!(g.observe().visible_top.len(), n);
        select(&mut g, 0, 0)
    }
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].deck.len(), 2);
    assert_eq!(g.seats[0].field[0].energy, [e; 8]);
}
#[test]
fn festival_followup_waits_for_promotion_and_disallows_main_actions() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-8196d0417f9f7d48");
    g.seats[0].field[0].energy.push(zh("基本草能量"));
    g.stadium = Some((0, zh("祭典会场")));
    g.seats[1].field[0].damage = 120;
    g.seats[0].hand.push(zh("基本火能量"));
    attack(&mut g);
    assert_eq!(g.phase, Phase::Promote);
    choose(&mut g, |a| matches!(a, Action::Promote { .. }));
    assert_eq!((g.actor, g.turn), (0, 3));
    assert!(g
        .legal()
        .iter()
        .all(|a| matches!(a, Action::Attack { .. } | Action::End)));
    attack(&mut g);
    assert_eq!((g.actor, g.turn), (1, 4));
    assert!(g.seats[1].field[0].damage > 0);
}
#[test]
fn lucky_prize_only_interrupts_on_a_hidden_prize_during_own_turn() {
    let mut g = zh_fixture();
    g.seats[0].prizes[5] = zh("cn-91ac4640e59f4c79");
    g.seats[1].field[1].damage = 130;
    let mut revealed = g.clone();
    revealed.seats[0].face_up = 1 << 5;
    revealed.settle_main();
    assert_eq!(revealed.pending, None);
    g.settle_main();
    assert!(matches!(g.pending, Some(Pending::Ability(LuckyPrize, _))));
    let lucky = zh("cn-91ac4640e59f4c79");
    assert_eq!(g.unclaimed_prizes(0).collect::<Vec<_>>(), [lucky]);
    assert!(!g.observe().hand.contains(&lucky));
    let mut declined = g.clone();
    skip(&mut declined);
    assert!(declined.seats[0].hand.contains(&lucky));
    assert_eq!(declined.seats[0].prizes.len(), 5);
    select(&mut g, 0, 0);
    assert_eq!(g.seats[0].field[2].top(), zh("cn-91ac4640e59f4c79"));
    assert_eq!(g.seats[0].prizes.len(), 5 - usize::from(g.audit_coins()[0]));
}
#[test]
fn tool_capacity_stacking_and_suppression_preserve_all_cards() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-4f691650d9f38559");
    g.seats[0].hand = vec![zh("活力头带"); 5];
    let bonus = g.bonus_damage(0);
    for _ in 0..4 {
        choose(&mut g, |a| matches!(a, Action::Equip { slot: 0, .. }))
    }
    assert_eq!(g.bonus_damage(0), bonus + 40);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Equip { slot: 0, .. })));
    assert_eq!(g.seats[0].field[0].tools().count(), 4);
    g.seats[1].field[0] = cn("cn-94fd8bd9dd33d426");
    g.settle_main();
    assert_eq!(g.pending, Some(Pending::Ability(ToolRack, 1)));
    select(&mut g, 0, 0);
    assert_eq!(g.seats[0].field[0].tools().count(), 1);
    assert_eq!(g.seats[0].discard.len(), 3);
    assert_eq!(g.bonus_damage(0), bonus + 10);
}
#[test]
fn hand_attachment_switch_and_active_dust_require_opponent_to_trim() {
    let mut g = zh_fixture();
    g.seats[0].field[1] = cn("cn-04a882f5ef99bc03");
    g.seats[0].hand = vec![zh("基本火能量")];
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 1, .. }));
    assert_eq!(g.pending, Some(Pending::Ability(FarFlying, 1)));
    select(&mut g, 1, 0);
    assert_eq!(g.seats[0].field[0].top(), zh("cn-04a882f5ef99bc03"));
    g.seats[0].field[0] = cn("cn-0954d7fff50b094e");
    g.seats[1].field.resize(6, cn("cn-984053263ac7bde3"));
    g.settle_main();
    assert_eq!(g.actor, 1);
    for _ in 0..2 {
        select(&mut g, 1, 0)
    }
    assert_eq!(g.seats[1].field.len(), 4);
    assert_eq!(g.actor, 0);
}

#[test]
fn fossil_immunity_is_specific_to_opposing_abilities() {
    let mut g = zh_fixture();
    let fossil = cn("古老的秘密琥珀");
    g.seats[1].field.push(fossil);
    g.seats[0].field[1] = cn("cn-828edd65b770cf7d");
    assert_eq!(g.power(1, 2), Some(Power::AmberFossil));
    assert!(g.trigger_link(0, 1, true));
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Resolve { slot: 2, .. })));
    select(&mut g, 1, 0);
    g.seats[0].field[0] = cn("cn-07bff0343cac25f5");
    g.seats[0].field[1] = cn("cn-1401576234229e77");
    end(&mut g);
    assert_eq!(g.seats[1].field[2].damage, 0);
    assert_eq!(g.seats[1].field[0].damage, 20);
    g.seats[1].hand = vec![zh("基本水能量")];
    choose(&mut g, |a| matches!(a, Action::Attach { slot: 2, .. }));
    assert_eq!(g.seats[1].field[2].damage, 0);
    g.hit_bench(1, 2, 30);
    assert_eq!(g.seats[1].field[2].damage, 30);
}
#[test]
fn activation_choices_use_public_information_and_continue_with_the_correct_actor() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = cn("cn-6ddeb9400e444457");
    g.seats[1].hand = vec![zh("基本水能量"), zh("基本钢能量")];
    let mut other = g.clone();
    other.seats[1].hand = vec![zh("基本火能量"); 2];
    assert!(g.observe().inspected_hand.is_empty());
    assert_eq!(g.legal(), other.legal());
    activate(&mut g, 0, 0);
    assert_eq!(g.observe().inspected_hand.len(), 2);
    skip(&mut g);
    assert!(g.observe().inspected_hand.is_empty());
    g.seats[0].field[1] = cn("cn-5a07d629523fc9f2");
    for p in &mut g.seats {
        p.discard = vec![zh("cn-984053263ac7bde3")]
    }
    assert!(g.trigger_link(0, 1, true));
    select(&mut g, 0, 0);
    assert_eq!(g.actor, 1);
    select(&mut g, 0, 0);
    assert_eq!(g.actor, 0);
    assert_eq!(g.seats[1].field.len(), 3);
    select(&mut g, 0, 0);
    assert_eq!(g.seats[0].field.len(), 3);
    assert_eq!(g.phase, Phase::Main);
}

fn resolve_to_main(g: &mut Game<'_>, skip: bool, key: &str) {
    for _ in 0..40 {
        if matches!(g.phase, Phase::Main | Phase::Finished) {
            return;
        }
        let actions = g.legal();
        assert!(!actions.is_empty(), "{key} empty {:?}", g.pending);
        let index = if skip {
            actions
                .iter()
                .position(|a| matches!(a, Action::Skip | Action::StopSearch))
                .unwrap_or(0)
        } else {
            0
        };
        g.step(index).unwrap();
    }
    panic!("{key} stuck in {:?}", g.pending);
}

#[test]
fn link_choices_conserve_each_players_cards_for_accept_and_decline() {
    let mut exercised = 0;
    for base in [fixture(), zh_fixture()] {
        let cards = &base.catalog.cards;
        let basic = cards.iter().position(Card::basic).unwrap();
        let energies: Vec<_> = cards
            .iter()
            .enumerate()
            .filter_map(|(i, c)| matches!(c.kind, Kind::Energy(_)).then_some(i))
            .collect();
        let special: Vec<_> = cards
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                matches!(
                    c.kind,
                    Kind::Special(Special::Spiky | Special::Mist | Special::Legacy)
                )
                .then_some(i)
            })
            .collect();
        let cards_to_find: Vec<_> = cards
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                matches!(
                    c.kind,
                    Kind::Tool(Tool::Leftovers) | Kind::Trainer(Trainer::Boss)
                )
                .then_some(i)
            })
            .collect();
        for (card_id, card) in cards.iter().enumerate() {
            let Kind::Pokemon(s) = &card.kind else {
                continue;
            };
            let Some(Power::Link(link)) = s.power else {
                continue;
            };
            for source in [0, 1] {
                let mut initial = base.clone();
                for p in &mut initial.seats {
                    p.field = vec![Unit::new(basic, 0); 3];
                    p.hand = energies.clone();
                    p.hand.push(basic);
                    p.discard = energies.clone();
                    p.discard.extend([basic, card_id]);
                    p.discard.extend(&cards_to_find);
                    p.discard.extend(&special);
                    p.deck.extend([basic, card_id]);
                    p.deck.extend(&cards_to_find);
                    p.deck.extend(&energies);
                    for u in &mut p.field {
                        u.energy = energies.clone();
                        u.energy.extend(&special);
                        u.damage = 10;
                    }
                }
                initial.seats[0].field[source].stack = vec![card_id];
                initial.seats[0].field[0].status.poisoned = true;
                let before = [all_cards(&initial, 0), all_cards(&initial, 1)];
                let actions = initial.legal();
                let mut cases = Vec::new();
                if link.activated() {
                    for (index, action) in actions.iter().enumerate() {
                        if matches!(action,Action::Power{slot,..} if *slot==source) {
                            let mut g = initial.clone();
                            g.step(index).unwrap();
                            cases.push(g);
                        }
                    }
                } else if initial.trigger_link(0, source, !card.basic()) {
                    cases.push(initial);
                }
                if !cases.is_empty() {
                    exercised += 1
                }
                for initial in cases {
                    for skip in [false, true] {
                        let mut g = initial.clone();
                        resolve_to_main(&mut g, skip, &card.id);
                        assert_eq!(
                            [all_cards(&g, 0), all_cards(&g, 1)],
                            before,
                            "{} {link:?}",
                            card.id
                        )
                    }
                }
            }
        }
    }
    assert!(
        exercised >= 120,
        "insufficient triggered and active scenarios: {exercised}"
    );
}
