//! Card-specific choices spanning an attack, a search or a switch.
use super::{power_action as power, *};
use crate::game::extra::Follow;

const GIMMIGHOUL: &str = "cn-6377e967eecb73bf";
const GHOLDENGO: &str = "cn-f6e2ca2ea245db46";
const BOLT: &str = "cn-69d944837089b91f";
const CHANSEY: &str = "cn-0ab09b1374f1432e";
const BLISSEY: &str = "cn-0b7ee5f769587d02";
const DUNSPARCE: &str = "cn-66ee6fd56a231972";
const DUDUNSPARCE: &str = "cn-3930f3d058b82692";
const EEVEE: &str = "cn-4f6bd6a305065228";
const DITTO: &str = "cn-6f3614878082f252";
const IRON_LEAVES: &str = "cn-7edb51effe43c544";
const KLEFKI: &str = "cn-39c15ba775273eeb";
const CORNERSTONE: &str = "cn-10cc93b40ccb47e5";
const WELLSPRING: &str = "cn-0fa80709deb4896a";

fn unit(stack: &[&str], energy: &[&str]) -> Unit {
    let mut u = zh_stack(stack);
    u.energy.extend(energy.iter().map(|k| zh(k)));
    u
}

fn attack(g: &mut Game<'_>, attack: usize) {
    act(g, attack_action(attack));
}

fn resolve(slot: usize, index: usize) -> Action {
    Action::Resolve { slot, index }
}

#[test]
fn make_it_rain_discards_only_basic_energy_from_hand_and_ends_on_commitment() {
    let mut g = zh_fixture();
    let fire = zh("基本火能量");
    let mist = zh("薄雾能量");
    let steel = zh("基本钢能量");
    g.seats[0].field[0] = unit(&[GIMMIGHOUL, GHOLDENGO], &["基本钢能量"]);
    g.seats[0].hand = vec![mist, fire, fire, steel];
    attack(&mut g, 0);
    assert_eq!(g.legal(), [resolve(0, 1), resolve(0, 3), Action::Skip]);
    act(&mut g, resolve(0, 1));
    act(&mut g, resolve(0, 1));
    assert_eq!(g.pending, Some(Pending::Follow(Follow::HandFuel(50, 100))));
    assert_eq!(g.seats[1].field[0].damage, 0);
    let mut stop = g.clone();
    act(&mut stop, Action::Skip);
    assert_eq!(stop.seats[1].field[0].damage, 100);
    assert_eq!(stop.seats[0].hand, [mist, steel]);
    assert_eq!(stop.seats[0].field[0].energy, [steel]);
    act(&mut g, resolve(0, 1));
    assert_eq!(g.legal(), [Action::Skip]);
    act(&mut g, Action::Skip);
    assert_eq!(g.seats[0].discard, [fire, fire, steel]);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!((g.actor, g.phase), (1, Phase::Promote));
}

#[test]
fn bellowing_thunder_combines_active_and_bench_basics_but_never_special_energy() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[BOLT], &["基本雷能量", "基本斗能量"]);
    g.seats[0].field[1].energy = vec![zh("夜光能量"), zh("基本草能量")];
    attack(&mut g, 1);
    assert!(!g.legal().contains(&resolve(1, 0)));
    act(&mut g, resolve(1, 1));
    act(&mut g, resolve(0, 0));
    assert_eq!(g.pending, Some(Pending::Follow(Follow::BoardFuel(70, 140))));
    act(&mut g, Action::Skip);
    assert_eq!(g.seats[0].field[1].energy, [zh("夜光能量")]);
    assert_eq!(g.seats[0].field[0].energy, [zh("基本斗能量")]);
    assert_eq!(g.seats[0].discard, [zh("基本草能量"), zh("基本雷能量")]);
    assert_eq!(g.seats[0].prizes.len(), 5);
    assert_eq!(g.seats[1].last_damage_ko, 3);
}

#[test]
fn chansey_charges_from_hand_then_blissey_moves_one_basic_and_refills_before_prizes() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[CHANSEY], &["基本火能量", "基本火能量"]);
    g.seats[0].field[1].energy = vec![zh("薄雾能量")];
    g.seats[0].hand = vec![zh(BLISSEY), zh("基本草能量"), zh("夜光能量")];
    attack(&mut g, 0);
    assert_eq!(g.legal(), [resolve(0, 1), resolve(1, 1)]);
    act(&mut g, resolve(1, 1));
    act(&mut g, Action::End);
    act(&mut g, Action::Evolve { hand: 0, slot: 0 });
    let transfer = |index| Action::Power {
        slot: 0,
        source: 1,
        target: 0,
        index,
        count: 0,
    };
    assert!(!g.legal().contains(&transfer(0)));
    act(&mut g, transfer(1));
    assert_eq!(g.seats[0].field[1].energy, [zh("薄雾能量")]);
    assert!(!g.attached);
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Power { slot: 0, .. })));
    let n = g.seats[0].hand.len();
    assert!(n < 6);
    attack(&mut g, 0);
    assert_eq!(g.pending, Some(Pending::Follow(Follow::Refill(6))));
    assert_eq!(g.seats[0].prizes.len(), 6);
    let mut decline = g.clone();
    act(&mut decline, Action::Skip);
    assert_eq!(decline.seats[0].hand.len(), n + 1);
    act(&mut g, resolve(0, 0));
    assert_eq!(g.seats[0].hand.len(), 7);
    assert_eq!(g.seats[0].prizes.len(), 5);
}

#[test]
fn chi_yu_must_recycle_basic_fire_to_a_single_recipient() {
    let mut g = zh_fixture();
    let fire = zh("基本火能量");
    g.seats[0].field[0] = unit(&["cn-fab9fd51bc94954e"], &["基本火能量"]);
    g.seats[0].discard = vec![zh("夜光能量"), fire, zh("基本雷能量"), fire, fire];
    attack(&mut g, 0);
    assert_eq!(g.legal(), [resolve(0, 1), resolve(1, 1)]);
    act(&mut g, resolve(1, 1));
    assert_eq!(g.legal(), [resolve(1, 2), Action::Skip]);
    act(&mut g, resolve(1, 2));
    assert_eq!(g.seats[0].field[1].energy, [fire, fire]);
    assert_eq!(g.seats[0].discard, [zh("夜光能量"), zh("基本雷能量"), fire]);
    assert_eq!((g.actor, g.phase), (1, Phase::Main));
}

#[test]
fn ditto_reveals_candidates_only_after_commitment_and_discards_its_whole_stack() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[DITTO], &["基本雷能量"]);
    g.seats[0].field[0].tool = Some(zh("气球"));
    g.seats[0].deck = vec![zh(DITTO), zh(DUDUNSPARCE), zh(BOLT), zh("基本火能量")];
    assert!(!g.legal().contains(&power(0))); // Already the third turn.
    g.turn = 1;
    let mut benched = g.clone();
    benched.seats[0].field.swap(0, 1);
    assert!(!benched.legal().contains(&power(1)));
    let mut miss = g.clone();
    miss.seats[0].deck[2] = zh(DITTO);
    assert_eq!(g.legal(), miss.legal());
    assert!(g.observe().searchable.is_empty());
    act(&mut miss, power(0));
    assert_eq!(miss.legal(), [Action::Skip]);
    act(&mut miss, Action::Skip);
    assert_eq!(miss.seats[0].field[0].top(), zh(DITTO));
    assert!(!miss.legal().contains(&power(0)));
    act(&mut g, power(0));
    assert_eq!(g.observe().searchable.len(), 4);
    assert_eq!(g.legal(), [resolve(0, zh(BOLT)), Action::Skip]);
    act(&mut g, resolve(0, zh(BOLT)));
    let fresh = &g.seats[0].field[0];
    assert_eq!(fresh.top(), zh(BOLT));
    assert!(fresh.energy.is_empty() && fresh.tool.is_none());
    assert_eq!(
        g.seats[0].discard,
        [zh(DITTO), zh("基本雷能量"), zh("气球")]
    );
    assert_eq!(g.seats[1].prizes.len(), 6);
    assert!(g.observe().searchable.is_empty());
}

#[test]
fn eevee_reveals_three_distinct_types_including_evolutions_without_leaking_deck_order() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[EEVEE], &["基本雷能量"]);
    g.seats[0].deck = vec![
        zh(BLISSEY),
        zh(DUNSPARCE),
        zh(BOLT),
        zh(GHOLDENGO),
        zh(KLEFKI),
    ];
    assert!(g.observe().searchable.is_empty());
    attack(&mut g, 0);
    let visible = g.observe().searchable;
    assert_eq!(visible.len(), 5);
    g.seats[0].deck.reverse();
    assert_eq!(visible, g.observe().searchable);
    act(&mut g, resolve(0, zh(BLISSEY)));
    assert!(!g.legal().contains(&resolve(0, zh(DUNSPARCE))));
    act(&mut g, resolve(0, zh(BOLT)));
    act(&mut g, resolve(0, zh(GHOLDENGO)));
    let selected = [zh(BLISSEY), zh(BOLT), zh(GHOLDENGO)];
    assert_eq!(g.seats[0].hand, selected);
    assert_eq!(g.observe().boards[0].public_picks, selected);
    assert!(g.observe().searchable.is_empty());
    assert_eq!((g.actor, g.turn, g.phase), (1, 4, Phase::Main));
}

#[test]
fn dudunsparce_draws_before_recycling_tools_and_both_stages_then_promotes() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[DUNSPARCE, DUDUNSPARCE], &["薄雾能量"]);
    g.seats[0].field[0].tool = Some(zh("气球"));
    g.seats[0].deck = vec![zh("基本火能量"); 3];
    act(&mut g, power(0));
    assert_eq!(g.seats[0].hand, [zh("基本火能量"); 3]);
    let mut expected = [zh(DUNSPARCE), zh(DUDUNSPARCE), zh("薄雾能量"), zh("气球")];
    expected.sort_unstable();
    let mut actual = g.seats[0].deck.clone();
    actual.sort_unstable();
    assert_eq!(actual, expected);
    assert!(g.seats[0].discard.is_empty());
    assert_eq!(g.seats[1].prizes.len(), 6);
    assert_eq!((g.actor, g.phase), (0, Phase::Promote));
    act(&mut g, Action::Promote { slot: 0 });
    assert_eq!((g.actor, g.turn, g.phase), (0, 3, Phase::Main));
}

#[test]
fn klefki_suppresses_both_sides_basics_until_retreat_and_cornerstone_blocks_damage_from_attackers_with_abilities(
) {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[KLEFKI], &[]);
    g.seats[0].field[0].tool = Some(zh("气球"));
    g.seats[0].field[1] = unit(&[GIMMIGHOUL, GHOLDENGO], &["基本钢能量"]);
    g.seats[0].field.push(unit(
        &[CORNERSTONE],
        &["基本斗能量", "基本火能量", "基本火能量"],
    ));
    g.seats[0].hand = vec![zh("基本雷能量")];
    g.seats[1].field[0] = unit(&[CORNERSTONE], &[]);
    assert_eq!(g.power(0, 0), Some(Power::Lock));
    assert_eq!(g.power(0, 1), Some(Power::Coin)); // Evolution.
    assert_eq!(g.power(0, 2), None);
    assert_eq!(g.power(1, 0), None);
    let mut pierce = g.clone();
    act(
        &mut pierce,
        Action::Retreat {
            slot: 2,
            pay: vec![],
        },
    );
    attack(&mut pierce, 0);
    assert_eq!(pierce.seats[1].field[0].damage, 140); // Cornerstone ignores Guard.
    act(
        &mut g,
        Action::Retreat {
            slot: 1,
            pay: vec![],
        },
    );
    assert_eq!(g.power(0, 2), Some(Power::Guard));
    assert_eq!(g.power(1, 0), Some(Power::Guard));
    attack(&mut g, 0);
    act(&mut g, resolve(0, 0));
    act(&mut g, Action::Skip);
    assert_eq!(g.seats[0].discard, [zh("基本雷能量")]);
    assert_eq!(g.seats[1].field[0].damage, 0);
}

#[test]
fn iron_leaves_can_decline_switch_or_gather_special_and_basic_energy_after_switching() {
    let mut g = zh_fixture();
    g.seats[0].field[0].status.poisoned = true;
    g.seats[0].field[0].energy = vec![zh("喷射能量")];
    g.seats[0].field[1].energy = vec![zh("基本草能量"); 2];
    g.seats[0].hand = vec![zh(IRON_LEAVES)];
    let mut locked = g.clone();
    locked.seats[1].field[0] = unit(&[KLEFKI], &[]);
    act(&mut locked, Action::Place { hand: 0 });
    assert_eq!(locked.phase, Phase::Main);
    assert_eq!(locked.seats[0].field[2].top(), zh(IRON_LEAVES));
    act(&mut g, Action::Place { hand: 0 });
    assert_eq!(g.pending, Some(Pending::Follow(Follow::SwitchIn(2))));
    let mut decline = g.clone();
    act(&mut decline, Action::Skip);
    assert!(decline.seats[0].field[0].status.poisoned);
    assert_eq!(decline.phase, Phase::Main);
    act(&mut g, resolve(0, 0));
    assert_eq!(g.seats[0].field[0].top(), zh(IRON_LEAVES));
    assert!(!g.seats[0].field[2].status.poisoned);
    act(&mut g, resolve(2, 0));
    act(&mut g, resolve(1, 0));
    act(&mut g, resolve(1, 0));
    assert_eq!(g.legal(), [Action::Skip]);
    act(&mut g, Action::Skip);
    assert!(!g.attached);
    assert_eq!(
        g.seats[0].field[0].energy,
        [zh("喷射能量"), zh("基本草能量"), zh("基本草能量")]
    );
    attack(&mut g, 0);
    assert_eq!(g.seats[0].field[0].status.no_attack_until, 5);
}

#[test]
fn wellspring_wave_returns_three_energy_and_briar_only_adds_to_the_active_knockout() {
    let mut g = zh_fixture();
    g.seats[0].field[0] = unit(&[WELLSPRING], &["基本水能量", "基本水能量", "薄雾能量"]);
    g.seats[0].hand = vec![zh("白蕾雅")];
    g.seats[1].prizes.truncate(2);
    g.seats[1].field[0].damage = 30;
    g.seats[1].field[1].damage = 10;
    g.seats[1].field.push(unit(&[CORNERSTONE], &[]));
    let before = g.seats[0].deck.len();
    act(
        &mut g,
        Action::Play {
            hand: 0,
            target: 0,
            source: 0,
            energy: 0,
        },
    );
    attack(&mut g, 1);
    assert_eq!(g.pending, Some(Pending::Follow(Follow::Wave)));
    assert_eq!(g.seats[0].prizes.len(), 6);
    let mut skip = g.clone();
    act(&mut skip, Action::Skip);
    assert_eq!(skip.seats[0].prizes.len(), 4);
    assert_eq!(skip.seats[0].field[0].energy.len(), 3);
    let mut protected = g.clone();
    act(&mut protected, resolve(2, 0));
    assert_eq!(protected.seats[1].field[1].damage, 0);
    assert_eq!(protected.seats[0].prizes.len(), 4);
    act(&mut g, resolve(1, 0));
    assert_eq!(g.seats[0].prizes.len(), 3);
    assert_eq!(g.seats[0].deck.len(), before + 3);
    assert!(g.seats[0].field[0].energy.is_empty());
    assert_eq!(g.seats[1].field.len(), 1);
    assert_eq!((g.actor, g.phase), (1, Phase::Promote));
}
