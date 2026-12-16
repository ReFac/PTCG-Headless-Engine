//! Regression tests for effects that cross attack, prize and turn boundaries.
use super::*;

fn attack(g: &mut Game<'_>) {
    announce(g, 0)
}

#[test]
fn tower_also_suppresses_the_machine_discard_until_its_owners_next_end() {
    let mut g = zh_fixture();
    let machine = zh("招式学习器 退化");
    g.seats[0].field[0].tool = Some(machine);
    g.seats[0].field[0].energy.push(zh("基本火能量"));
    g.seats[0].hand = vec![zh("阻碍之塔")];
    assert!(g.legal().contains(&Action::Machine));
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
    assert!(!g.legal().contains(&Action::Machine));
    end(&mut g);
    assert_eq!(g.seats[0].field[0].tool, Some(machine));
    assert!(!g.seats[0].discard.contains(&machine));
    g.seats[1].hand = vec![zh("祭典会场")];
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
    end(&mut g);
    choose(&mut g, |a| *a == Action::Machine);
    assert_eq!(g.seats[0].field[0].tool, None);
    assert!(g.seats[0].discard.contains(&machine));
}

#[test]
fn erasure_ball_cannot_reattach_boomerang_to_a_benched_teammate() {
    let mut g = zh_fixture();
    let mewtwo = zh("cn-b962014b0f4c9779");
    let boomerang = zh("回力镖能量");
    g.seats[0].field = vec![Unit::new(mewtwo, 0); 4];
    g.seats[0].field[0].energy = vec![zh("基本超能量"); 3];
    g.seats[0].field[1].energy.push(boomerang);
    g.seats[1].field[0] = Unit::new(mewtwo, 0);
    attack(&mut g);
    resolve(&mut g, 1, 0);
    assert_eq!(g.seats[1].field[0].damage, 220);
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(g.seats[0].discard, [boomerang]);
}

#[test]
fn inferno_x_returns_only_the_attacking_fire_pokemons_nitro_energy() {
    let mut g = fixture();
    let nitro = id("me4-86");
    // Milotic cannot block recovery from the discard pile.
    g.seats[1].field.push(en("sv6-50"));
    g.seats[0].field = vec![en("me2-13"), en("sv9-30")];
    g.seats[0].field[0].energy = vec![nitro, id("sve-2")];
    g.seats[0].field[1].energy.push(nitro);
    attack(&mut g);
    resolve(&mut g, 0, 0);
    resolve(&mut g, 1, 0);
    skip(&mut g);
    assert_eq!(g.seats[1].field[0].damage, 180);
    assert_eq!(g.seats[0].field[0].energy, [id("sve-2")]);
    assert!(g.seats[0].field[1].energy.is_empty());
    assert_eq!(g.seats[0].hand, [nitro]);
    assert_eq!(g.seats[0].discard, [nitro]);
}

fn amarys(player: bool) -> Game<'static> {
    let mut g = zh_fixture();
    if player {
        g.enable_player(0, None).unwrap();
    }
    g.seats[0].field[0] = cn("cn-06bd7bb38ee8928f");
    g.seats[0].field[0].energy = vec![zh("基本水能量"); 2];
    g.seats[0].hand = vec![zh("纳莉")];
    g.seats[1].field[0].damage = g.hp(1, 0) - 10;
    choose(&mut g, |a| matches!(a, Action::Play { hand: 0, .. }));
    assert_eq!(g.seats[0].hand.len(), 4);
    g
}

#[test]
fn amarys_counts_attack_prizes_and_resumes_after_lucky_prize_and_promotion() {
    let mut g = amarys(true);
    let lucky = zh("cn-91ac4640e59f4c79");
    g.seats[0].prizes[2] = lucky;
    attack(&mut g);
    assert!(matches!(
        g.pending,
        Some(Pending::Claim { remaining: 1, .. })
    ));
    assert_eq!(g.seats[0].hand.len(), 4);
    resolve(&mut g, 0, 2);
    assert!(matches!(
        g.pending,
        Some(Pending::Ability(Link::LuckyPrize, _))
    ));
    assert_eq!(g.seats[0].hand.len(), 4);
    skip(&mut g);
    assert_eq!(g.seats[0].hand.len(), 5);
    choose(&mut g, |a| matches!(a, Action::Promote { .. }));
    assert_eq!((g.actor, g.turn), (1, 4));
    assert!(g.seats[0].hand.is_empty());
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[0].discard.len(), 6);
    assert!(g.seats[0].discard.contains(&lucky));
}

#[test]
fn the_last_prize_ends_the_game_before_amarys_or_powerglass() {
    let mut g = amarys(false);
    g.seats[0].prizes = vec![zh("基本水能量")];
    g.seats[0].field[0].tool = Some(zh("力之沙漏"));
    attack(&mut g);
    assert_eq!(g.outcome.unwrap().reason, Reason::Prizes);
    assert_eq!(g.seats[0].hand.len(), 5);
    assert_eq!(g.pending, None);
}

#[test]
fn the_owner_can_resolve_amarys_before_or_after_powerglass() {
    let mut g = amarys(false);
    let water = zh("基本水能量");
    let fire = zh("基本火能量");
    g.seats[0].field[0].tool = Some(zh("力之沙漏"));
    g.seats[0].discard.push(fire);
    g.seats[0].prizes[5] = water;
    attack(&mut g);
    choose(&mut g, |a| matches!(a, Action::Promote { .. }));
    assert_eq!(g.actor, 0);
    assert_eq!(
        g.pending,
        Some(Pending::Equipment(equipment::Event::EndOrder(1)))
    );
    let mut glass_first = g.clone();
    resolve(&mut glass_first, 0, 1);
    assert_eq!(glass_first.seats[0].hand.len(), 5);
    resolve(&mut glass_first, 0, 1);
    assert!(glass_first.seats[0].hand.is_empty());
    assert_eq!(glass_first.seats[0].field[0].energy, [water, water, fire]);
    resolve(&mut g, 0, 0);
    assert!(g.seats[0].hand.is_empty());
    let i = g.seats[0]
        .discard
        .iter()
        .position(|&id| id == water)
        .unwrap();
    resolve(&mut g, 0, i);
    assert_eq!(g.seats[0].field[0].energy, [water; 3]);
    assert_eq!((g.actor, g.turn), (1, 4));
}

#[test]
fn checkup_prizes_arrive_after_amarys_has_expired() {
    let mut g = amarys(false);
    g.seats[1].field[0].damage = g.hp(1, 0) - 70;
    g.seats[1].field[0].status.poisoned = true;
    attack(&mut g);
    choose(&mut g, |a| matches!(a, Action::Promote { .. }));
    assert_eq!((g.actor, g.turn), (1, 4));
    assert_eq!(g.seats[0].hand.len(), 5);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[0].discard, [zh("纳莉")]);
}

#[test]
fn fragile_husk_uses_the_attacker_even_when_it_leaves_before_prizes() {
    for (attacker, bench, index, cost, prizes) in [
        ("sv6-43", "sv9-30", 1, 2, 5), // Poliwrath shuffles itself into the deck.
        ("me3-62", "sv5-44", 0, 3, 6), // Meowth ex returns to hand.
    ] {
        let mut g = fixture();
        g.seats[0].field = vec![en(attacker), en(bench)];
        g.seats[0].field[0].energy = vec![id("sve-3"); cost];
        g.seats[1].field.insert(0, en("me1-61"));
        choose(
            &mut g,
            |a| matches!(a, Action::Attack { attack, .. } if *attack == index),
        );
        if index == 1 {
            resolve(&mut g, 0, 0);
        }
        assert_eq!(g.seats[0].prizes.len(), prizes, "{attacker}");
        assert!(g.seats[0].promote && g.seats[1].promote);
    }
}
