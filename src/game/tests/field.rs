use super::*;

#[test]
fn tower_suppresses_charm_then_knockout_interrupts_the_stadium_players_turn() {
    let mut g = zh_fixture();
    let charm = zh("勇气护符");
    let tower = zh("阻碍之塔");
    let active = g.seats[0].field[0].top();
    g.seats[0].hand = vec![charm, zh("气球")];
    choose(&mut g, |a| matches!(a, Action::Equip { hand: 0, slot: 0 }));
    assert_eq!(g.seats[0].field[0].tool, Some(charm));
    assert_eq!(g.hp(0, 0), 180);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Equip { slot: 0, .. })));
    g.seats[0].field[0].damage = 140;
    choose(&mut g, |a| matches!(a, Action::End));
    assert_eq!(g.seats[0].field.len(), 2);
    g.seats[1].hand = vec![tower];
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
    assert_eq!(g.stadium, Some((1, tower)));
    assert_eq!((g.actor, g.phase), (0, Phase::Promote));
    assert!(g.seats[0].discard.contains(&active));
    assert!(g.seats[0].discard.contains(&charm));
    assert_eq!(g.seats[1].prizes.len(), 5);
    choose(&mut g, |a| matches!(a, Action::Promote { .. }));
    assert_eq!((g.actor, g.phase, g.turn), (1, Phase::Main, 4));
}

#[test]
fn gravity_hits_only_stage_two_and_checks_the_bench_immediately() {
    let mut g = zh_fixture();
    let mut sheep = Unit::new(zh("cn-27eed4b8af4863a3"), 0);
    sheep.stack.push(zh("cn-2b15788d5ae10acd"));
    g.seats[0].field.push(sheep.clone());
    sheep.stack.push(zh("cn-68543eaba4bc6a3e"));
    g.seats[0].field.push(sheep.clone());
    sheep.damage = 130;
    g.seats[1].field.push(sheep);
    assert_eq!(g.hp(1, 2), 160);
    g.seats[0].hand = vec![zh("重力山")];
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
    assert_eq!(g.hp(0, 0), 130);
    assert_eq!(g.hp(0, 2), 90);
    assert_eq!(g.hp(0, 3), 130);
    assert_eq!(g.seats[1].field.len(), 2);
    assert_eq!(g.seats[1].discard.len(), 3);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!((g.actor, g.phase), (0, Phase::Main));
}

#[test]
fn balloon_reduces_retreat_by_two_but_tower_keeps_tool_attached_and_inactive() {
    let mut g = zh_fixture();
    let balloon = zh("气球");
    g.seats[0].hand = vec![balloon, zh("阻碍之塔")];
    choose(&mut g, |a| matches!(a, Action::Equip { hand: 0, slot: 0 }));
    let mut blocked = g.clone();
    choose(
        &mut g,
        |a| matches!(a, Action::Retreat { slot: 1, pay } if pay.is_empty()),
    );
    assert!(g.retreated);
    assert_eq!(g.seats[0].field[1].tool, Some(balloon));
    assert!(g.seats[0].discard.is_empty());
    choose(&mut blocked, |a| matches!(a, Action::Stadium { hand: 0 }));
    assert_eq!(blocked.seats[0].field[0].tool, Some(balloon));
    assert!(!blocked
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Retreat { .. })));
}

#[test]
fn replacing_stadium_discards_to_original_owner_and_rejects_same_name() {
    let mut g = zh_fixture();
    let tower = zh("阻碍之塔");
    let mountain = zh("重力山");
    g.seats[0].hand = vec![tower, mountain];
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Stadium { .. })));
    choose(&mut g, |a| matches!(a, Action::End));
    g.seats[1].hand = vec![tower, mountain];
    assert!(!g.legal().contains(&Action::Stadium { hand: 0 }));
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 1 }));
    assert_eq!(g.stadium, Some((1, mountain)));
    assert_eq!(g.seats[0].discard, [tower]);
    assert!(g.seats[1].discard.is_empty());
    assert_eq!(g.seats[1].hand, [tower]);
}

#[test]
fn ace_spec_limit_counts_copies_across_tools_trainers_and_energy() {
    let c = zh_catalog();
    let key = |name| c.cards[zh(name)].id.clone();
    let mut d = zh_fire();
    *d.get_mut(&key("基本火能量")).unwrap() -= 1;
    d.insert(key("富裕能量"), 1);
    c.validate(&d).unwrap();
    for second in [
        "富裕能量",
        "新冲天能量",
        "极限腰带",
        "璀璨结晶",
        "顶尖捕捉器",
    ] {
        let mut illegal = d.clone();
        *illegal.get_mut(&key("基本火能量")).unwrap() -= 1;
        *illegal.entry(key(second)).or_default() += 1;
        assert!(c.validate(&illegal).unwrap_err().contains("ACE SPEC"));
    }
}

#[test]
fn jet_switch_only_when_attached_from_hand_to_bench() {
    let mut g = zh_fixture();
    let jet = zh("喷射能量");
    let active = g.seats[0].field[0].top();
    let bench = g.seats[0].field[1].top();
    g.seats[0].field[0].status.poisoned = true;
    g.seats[0].hand = vec![jet];
    let mut direct = g.clone();
    choose(&mut g, |a| matches!(a, Action::Attach { hand: 0, slot: 1 }));
    assert_eq!(g.seats[0].field[0].top(), bench);
    assert_eq!(g.seats[0].field[0].energy, [jet]);
    assert_eq!(g.seats[0].field[1].top(), active);
    assert!(!g.seats[0].field[1].status.poisoned);
    assert!(g.attached && !g.retreated);
    choose(&mut direct, |a| {
        matches!(a, Action::Attach { hand: 0, slot: 0 })
    });
    assert_eq!(direct.seats[0].field[0].top(), active);
    assert!(direct.seats[0].field[0].status.poisoned);
}

#[test]
fn enriching_draws_four_in_addition_to_existing_hand_and_stays_attached() {
    let mut g = fixture();
    let energy = id("sv8-191");
    g.seats[0].hand = vec![energy, id("sve-2")];
    let mut expected = vec![id("sve-2")];
    expected.extend(g.seats[0].deck.iter().rev().take(4).copied());
    choose(&mut g, |a| matches!(a, Action::Attach { hand: 0, slot: 0 }));
    assert_eq!(g.seats[0].hand, expected);
    assert_eq!(g.seats[0].field[0].energy, [energy]);
    assert!(g.attached);
}

#[test]
fn mist_prevents_new_poison_but_not_damage_or_existing_poison() {
    let mut g = fixture();
    let rattata = id("sv10-147");
    assert_eq!(catalog().cards[rattata].stats().attacks[0].damage, 10);
    let mut attacker = Unit::new(rattata, 0);
    attacker.energy.push(id("sve-7"));
    g.seats[0].field[0] = attacker;
    for (mist, poisoned_before, expected_damage) in
        [(false, false, 20), (true, false, 10), (true, true, 20)]
    {
        let mut game = g.clone();
        let target = &mut game.seats[1].field[0];
        target.status.poisoned = poisoned_before;
        if mist {
            target.energy.push(id("sv5-161"));
        }
        choose(&mut game, |a| matches!(a, Action::Attack { attack: 0, .. }));
        let target = &game.seats[1].field[0];
        assert_eq!(target.status.poisoned, poisoned_before || !mist);
        assert_eq!(target.damage, expected_damage);
    }
}

#[test]
fn capacity_shrink_is_ordered_by_owner_and_trims_without_awarding_prizes() {
    let mut g = zh_fixture();
    g.stadium = Some((1, zh("零之大空洞")));
    for p in &mut g.seats {
        p.field.push(Unit::new(zh("cn-0fa80709deb4896a"), 1));
        p.field.resize(9, p.field[1].clone());
    }
    assert_eq!(g.observe().boards[0].field_limit, 9);
    g.seats[0].hand.push(zh("阻碍之塔"));
    choose(&mut g, |a| matches!(a, Action::Stadium { .. }));
    for owner in [1, 0] {
        for _ in 0..3 {
            assert_eq!(g.actor, owner);
            assert_eq!(g.pending, Some(Pending::Trim(owner)));
            assert!(!g.legal().contains(&Action::Skip));
            choose(&mut g, |a| matches!(a, Action::Resolve { slot: 4, .. }));
        }
        assert_eq!(g.seats[owner].field.len(), 6);
        assert_eq!(g.seats[owner].prizes.len(), 6);
    }
    assert_eq!((g.actor, g.phase, g.turn), (0, Phase::Main, 3));
    assert_eq!(g.observe().boards[1].field_limit, 6);
    assert_eq!(g.seats[1].discard.len(), 4);
}

#[test]
fn public_stadium_search_restricts_candidates_only_after_commitment() {
    for (venue, want, avoid) in [
        ("城镇百货", "勇气护符", "基本火能量"),
        ("尖钉镇道馆", "玛俐的长毛巨魔ex", "吉雉鸡ex"),
        ("深钵镇", "cn-66ee6fd56a231972", "吉雉鸡ex"),
    ] {
        let mut g = zh_fixture();
        g.stadium = Some((1, zh(venue)));
        g.seats[0].deck = vec![zh(want), zh(avoid)];
        let mut alternate = g.clone();
        alternate.seats[0].deck[0] = zh(avoid);
        assert_eq!(
            serde_json::to_value(g.observe()).unwrap(),
            serde_json::to_value(alternate.observe()).unwrap()
        );
        choose(&mut g, |a| *a == Action::UseStadium);
        assert!(g.legal().contains(&Action::Pick { card: zh(want) }));
        assert!(!g.legal().contains(&Action::Pick { card: zh(avoid) }));
        choose(&mut g, |a| matches!(a, Action::Pick { .. }));
        assert!(!g.legal().contains(&Action::UseStadium));
        assert!(g.observe().searchable.is_empty());
    }
}

#[test]
fn blocked_tool_stays_visible_but_its_action_and_bonuses_are_off() {
    let mut g = zh_fixture();
    g.seats[0].field[0].tool = Some(zh("招式学习器 能量涡轮"));
    g.seats[0].field[0].energy.push(zh("基本水能量"));
    g.seats[0].deck = vec![zh("基本火能量"); 4];
    let mut blocked = g.clone();
    blocked.stadium = Some((1, zh("阻碍之塔")));
    assert_eq!(blocked.observe().boards[0].active_tools[0], None);
    assert!(blocked.observe().boards[0].field[0].tool.is_some());
    assert!(!blocked.legal().contains(&Action::Machine));
    assert!(g.observe().searchable.is_empty());
    choose(&mut g, |a| *a == Action::Machine);
    assert_eq!(g.observe().searchable.len(), 4);
    for _ in 0..2 {
        choose(&mut g, |a| matches!(a, Action::Resolve { slot: 1, .. }));
    }
    assert_eq!(g.seats[0].field[1].energy, vec![zh("基本火能量"); 2]);
    assert_eq!(g.seats[0].discard, vec![zh("招式学习器 能量涡轮")]);
    assert_eq!(g.turn, 4);
}

#[test]
fn shared_energy_choice_occurs_before_promotion_and_leaves_special_in_discard() {
    let mut g = zh_fixture();
    let basic = zh("基本火能量");
    let special = zh("喷射能量");
    g.seats[0].field[0] = Unit::new(zh("吉雉鸡ex"), 0);
    g.seats[0].field[0].energy = vec![basic; 3];
    g.seats[1].field[0].damage = 50;
    g.seats[1].field[0].energy = vec![basic, special];
    g.seats[1].field[1].tool = Some(zh("学习装置"));
    choose(&mut g, |a| matches!(a, Action::Attack { .. }));
    choose(&mut g, |a| matches!(a, Action::Resolve { slot: 0, .. }));
    assert_eq!((g.actor, g.pending), (1, Some(Pending::Share(1))));
    assert!(!g.legal().contains(&Action::Resolve { slot: 1, index: 1 }));
    choose(&mut g, |a| {
        matches!(a, Action::Resolve { slot: 1, index: 0 })
    });
    assert_eq!(g.phase, Phase::Promote);
    assert_eq!(g.seats[1].field[0].energy, [basic]);
    assert!(g.seats[1].discard.contains(&special));
    assert_eq!(g.seats[0].prizes.len(), 5);
}

#[test]
fn stage_one_defense_reduces_bench_damage_but_not_counters() {
    let mut g = zh_fixture();
    let mut u = Unit::new(zh("cn-de361ba85be18947"), 0);
    u.stack.push(zh("cn-394f7fffcb268e84"));
    u.tool = Some(zh("坚硬束带"));
    g.seats[1].field[1] = u;
    g.hit_bench(1, 1, 30);
    assert_eq!(g.seats[1].field[1].damage, 0);
    assert_eq!(g.bench_hits, 0);
    g.defer(Pending::Spread(1));
    choose(&mut g, |a| matches!(a, Action::Resolve { slot: 1, .. }));
    assert_eq!(g.seats[1].field[1].damage, 10);
}
