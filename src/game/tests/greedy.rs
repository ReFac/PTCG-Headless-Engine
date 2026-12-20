//! Greedy decisions use real legal actions and the actor's normal view.
use super::*;
use crate::policy::Policy;

const DRAGAPULT: &str = "cn-8e5891c2d3fce94e";
const GHOLDENGO: &str = "cn-f6e2ca2ea245db46";

fn decision(g: &Game<'_>) -> Action {
    let obs = g.observe();
    let mut rng = ChaCha8Rng::seed_from_u64(17);
    obs.actions[Policy::Greedy.choose(g.catalog, &obs, &mut rng)].clone()
}

#[test]
fn take_the_last_prize_before_resetting_the_hand() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed_cn(DRAGAPULT, 1);
    g.seats[0].prizes.truncate(1);
    g.seats[0].hand = vec![zh("莉莉艾的决心"), zh("基本火能量")];
    assert!(matches!(decision(&g), Action::Attack { attack: 1, .. }));
}

#[test]
fn gust_for_a_knockout_and_save_boss_when_it_cannot_help() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed_cn(DRAGAPULT, 0);
    g.seats[0].hand = vec![zh("老大的指令")];
    // The first bench has less HP than the active, but still survives 70.
    g.seats[1].field[1].damage = 40;
    assert!(matches!(decision(&g), Action::Attack { .. }));
    let mut target = cn(GHOLDENGO);
    target.damage = 200;
    g.seats[1].field.push(target);
    assert!(matches!(decision(&g), Action::Play { target: 2, .. }));
}

#[test]
fn move_to_an_attacker_instead_of_passing_or_wasting_a_switch() {
    let mut g = zh_fixture();
    g.seats[0].field = vec![cn("含羞苞"), armed_cn(DRAGAPULT, 1)];
    assert!(matches!(decision(&g), Action::Retreat { slot: 1, .. }));
    g.seats[0].field.swap(0, 1);
    g.seats[0].hand = vec![zh("宝可梦交替")];
    assert!(matches!(decision(&g), Action::Attack { attack: 1, .. }));
}

#[test]
fn promote_the_prepared_attacker_over_a_bigger_unpowered_unit() {
    let mut g = zh_fixture();
    g.phase = Phase::Promote;
    g.seats[0].promote = true;
    g.seats[0].field = vec![cn(DRAGAPULT), armed_cn("cn-984053263ac7bde3", 1)];
    assert_eq!(decision(&g), Action::Promote { slot: 1 });
}

#[test]
fn complete_a_benched_attack_instead_of_overcharging_the_active() {
    let mut g = zh_fixture();
    let mut bench = armed_cn(DRAGAPULT, 1);
    g.seats[0].hand = vec![bench.energy.pop().unwrap()];
    g.seats[0].field = vec![armed_cn(DRAGAPULT, 1), bench];
    assert_eq!(decision(&g), Action::Attach { hand: 0, slot: 1 });
}

#[test]
fn finish_a_bench_target_then_stop_placing_counters_on_it() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed_cn(DRAGAPULT, 1);
    let mut target = cn(GHOLDENGO);
    target.damage = 250;
    g.seats[1].field.push(target);
    announce(&mut g, 1);
    assert_eq!(decision(&g), Action::Resolve { slot: 2, index: 0 });
    resolve(&mut g, 2, 0);
    assert_eq!(decision(&g), Action::Resolve { slot: 1, index: 0 });
}

#[test]
fn discard_only_enough_energy_to_secure_the_knockout() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = armed_cn(GHOLDENGO, 0);
    g.seats[0].hand = vec![zh("基本钢能量"); 4];
    g.seats[1].field[0].damage = 40;
    announce(&mut g, 0);
    resolve(&mut g, 0, 0);
    assert!(matches!(decision(&g), Action::Resolve { .. }));
    resolve(&mut g, 0, 0);
    assert_eq!(decision(&g), Action::Skip);
}

#[test]
fn leave_a_mandatory_draw_in_the_deck() {
    let mut g = zh_fixture();
    g.seats[0].hand = vec![zh("莉莉艾的决心")];
    g.seats[0].deck.truncate(3);
    assert!(g.legal().iter().any(|a| matches!(a, Action::Play { .. })));
    assert_eq!(decision(&g), Action::End);
}

#[test]
fn a_fixed_seed_ignores_hidden_card_identities() {
    let mut g = zh_fixture();
    g.seats[0].hand = vec![zh("基本火能量"), zh("基本水能量")];
    g.seats[1].hand = vec![zh("老大的指令")];
    let choice = decision(&g);
    g.seats[1].hand[0] = zh("基本钢能量");
    for side in &mut g.seats {
        side.deck.reverse();
        side.prizes.reverse();
    }
    assert_eq!(decision(&g), choice);
}
