//! Trainer costs, public targets and searches with hidden information.
use super::{act as step_choice, zh as id, *};

fn setup() -> Game<'static> {
    active_game(zh_catalog(), &zh_fire(), 42, [id("cn-27eed4b8af4863a3"); 2])
}

fn plays(g: &Game<'_>) -> Vec<Action> {
    g.legal()
        .into_iter()
        .filter(|a| matches!(a, Action::Play { .. }))
        .collect()
}

#[test]
fn prime_requires_opponent_bench_and_switches_own_when_present() {
    let mut g = setup();
    g.seats[0].hand = vec![id("顶尖捕捉器")];
    assert!(plays(&g).is_empty());
    g.seats[1].field.push(cn("cn-984053263ac7bde3"));
    assert!(matches!(
        plays(&g)[0],
        Action::Play {
            target: 1,
            source: 0,
            ..
        }
    ));
    g.seats[0].field.push(cn("cn-5db91ce5fd5bab76"));
    let actions = plays(&g);
    assert_eq!(actions.len(), 1);
    g.apply(actions[0].clone());
    assert_eq!(g.seats[0].field[0].top(), id("cn-5db91ce5fd5bab76"));
    assert_eq!(g.seats[1].field[0].top(), id("cn-984053263ac7bde3"));
    assert!(!g.retreated);
}

#[test]
fn candy_uses_the_stage_two_after_removing_the_item() {
    let mut g = setup();
    let base = g.seats[0].field[0].top();
    let final_stage = id("cn-68543eaba4bc6a3e");
    let candy = id("神奇糖果");
    g.seats[0].hand = vec![candy, final_stage, final_stage];
    g.turn = 2;
    assert!(plays(&g).is_empty());
    g.turn = 3;
    g.seats[0].field[0].entered = 3;
    assert!(plays(&g).is_empty());
    g.seats[0].field[0].entered = 0;
    let actions = plays(&g);
    assert_eq!(actions.len(), 1);
    g.apply(actions[0].clone());
    assert_eq!(g.seats[0].field[0].stack, [base, final_stage]);
    assert_eq!(g.seats[0].hand, [final_stage]);
    assert_eq!(g.seats[0].discard, [candy]);
}

#[test]
fn generator_and_rod_require_eligible_public_targets() {
    let mut g = setup();
    g.seats[0].hand = vec![id("电气发生器"), id("厉害钓竿")];
    g.seats[0].discard = vec![id("神奇糖果")];
    assert!(plays(&g).is_empty());
    g.seats[0].field.push(cn("cn-27eed4b8af4863a3"));
    g.seats[0].discard.push(id("基本雷能量"));
    let actions = plays(&g);
    assert_eq!(actions.len(), 2);
    let mut rod = g.clone();
    rod.apply(actions[1].clone());
    assert!(matches!(rod.pending, Some(Pending::Rod(3))));
    g.apply(actions[0].clone());
    assert!(matches!(g.pending, Some(Pending::Generator(2))));
}

#[test]
fn lillie_counts_remaining_prizes_and_hilda_searches_both_types() {
    let mut g = setup();
    g.seats[0].hand = vec![id("莉莉艾的决心"), id("斗子")];
    let actions = plays(&g);
    let mut hilda = g.clone();
    hilda.apply(actions[1].clone());
    assert_eq!(hilda.search, Some((Trainer::FindEvolution, 1)));
    hilda.apply(Action::StopSearch);
    assert_eq!(hilda.search, Some((Trainer::FindEnergy, 1)));
    for (remaining, expected) in [(6, 8), (5, 6)] {
        let mut lillie = g.clone();
        lillie.seats[0].prizes.truncate(remaining);
        lillie.apply(actions[0].clone());
        assert_eq!(lillie.seats[0].hand.len(), expected);
        assert_eq!(lillie.seats[0].discard, [id("莉莉艾的决心")]);
        assert!(lillie.supported);
    }
}

#[test]
fn arven_can_skip_item_then_take_tool_and_uses_supporter_allowance() {
    let mut g = setup();
    let item = id("伤药");
    let tool = id("气球");
    g.seats[0].hand = vec![id("派帕"), id("裁判")];
    g.seats[0].deck = vec![item, tool, id("基本火能量")];
    let arven = plays(&g)[0].clone();
    step_choice(&mut g, arven);
    assert!(g.supported);
    assert_eq!(g.legal(), [Action::Pick { card: item }, Action::StopSearch]);
    step_choice(&mut g, Action::StopSearch);
    assert_eq!(g.legal(), [Action::Pick { card: tool }, Action::StopSearch]);
    step_choice(&mut g, Action::Pick { card: tool });
    assert_eq!(g.phase, Phase::Main);
    assert!(plays(&g).is_empty());
    assert_eq!(g.seats[0].public_picks, [tool]);
}

#[test]
fn secret_box_discards_three_distinct_indices_then_searches_each_category() {
    let mut g = setup();
    let secret = id("秘密箱");
    let fire = id("基本火能量");
    let water = id("基本水能量");
    let grass = id("基本草能量");
    let picks = [id("伤药"), id("气球"), id("裁判"), id("阻碍之塔")];
    g.seats[0].deck = picks.to_vec();
    g.seats[0].deck.push(fire);
    g.seats[0].hand = vec![fire, secret, water];
    assert!(plays(&g).is_empty());
    g.seats[0].hand.extend([fire, grass]);
    assert_eq!(plays(&g).len(), 3);
    step_choice(
        &mut g,
        Action::Play {
            hand: 1,
            target: 0,
            source: 1,
            energy: 3,
        },
    );
    assert_eq!(g.seats[0].hand, [fire]);
    assert_eq!(g.seats[0].discard, [grass, water, fire, secret]);
    assert!(!g.supported);
    for card in picks {
        assert_eq!(g.legal(), [Action::Pick { card }, Action::StopSearch]);
        step_choice(&mut g, Action::Pick { card });
    }
    assert_eq!(g.phase, Phase::Main);
    assert!(!g.box_search);
    assert_eq!(g.seats[0].public_picks, picks);
}

#[test]
fn earthen_vessel_discards_one_and_finds_only_basic_energy() {
    let mut g = setup();
    let fire = id("基本火能量");
    let water = id("基本水能量");
    let vessel = id("大地容器");
    g.seats[0].deck = vec![water, water, id("薄雾能量")];
    g.seats[0].hand = vec![vessel];
    assert!(plays(&g).is_empty());
    g.seats[0].hand = vec![fire, vessel, fire, water];
    assert_eq!(plays(&g).len(), 2);
    step_choice(
        &mut g,
        Action::Play {
            hand: 1,
            target: 2,
            source: 0,
            energy: 0,
        },
    );
    assert_eq!(g.seats[0].discard, [water, vessel]);
    for _ in 0..2 {
        assert_eq!(
            g.legal(),
            [Action::Pick { card: water }, Action::StopSearch]
        );
        step_choice(&mut g, Action::Pick { card: water });
    }
    assert_eq!(g.seats[0].deck, [id("薄雾能量")]);
    assert_eq!(g.seats[0].hand, [fire, fire, water, water]);
}

#[test]
fn mentally_calm_stops_the_return_but_not_the_supporter_play() {
    for (name, locked) in [("弗图博士的剧本", 0), ("坂木的领导力", 1)] {
        let mut g = setup();
        let supporter = id(name);
        let energy = id("基本火能量");
        g.seats[1 - locked].field.push(cn("cn-b1498d4092287b37"));
        g.seats[0].hand = vec![supporter, energy];
        if locked == 1 {
            // Giovanni still needs an Energy on the opposing Active.
            assert!(plays(&g).is_empty());
        }
        g.seats[locked].field[0].energy.push(energy);
        let before = g.seats[locked].field[0].top();
        choose(&mut g, |a| matches!(a, Action::Play { .. }));
        assert!(g.supported);
        assert_eq!(g.phase, Phase::Main);
        assert_eq!(g.seats[0].discard, [supporter]);
        assert_eq!(g.seats[0].hand, [energy]);
        assert!(g.seats[1].hand.is_empty());
        assert_eq!(g.seats[locked].field[0].top(), before);
        assert_eq!(g.seats[locked].field[0].energy, [energy]);
    }
}

#[test]
fn turo_returns_the_entire_stack_and_discards_attachments_without_a_knockout() {
    let mut g = setup();
    let turo = id("弗图博士的剧本");
    let p = &mut g.seats[0];
    p.hand = vec![turo];
    p.field[0].stack.push(id("cn-2b15788d5ae10acd"));
    let returned = p.field[0].stack.clone();
    p.field[0].tool = Some(id("气球"));
    p.field[0].energy.push(id("基本雷能量"));
    p.field.push(cn("梦幻ex"));
    let mut alone = g.clone();
    alone.seats[0].field.pop();
    let action = plays(&g)[0].clone();
    step_choice(&mut g, action.clone());
    assert_eq!(g.phase, Phase::Promote);
    step_choice(&mut g, Action::Promote { slot: 0 });
    assert_eq!(g.seats[0].hand, returned);
    assert_eq!(g.seats[0].discard, [id("基本雷能量"), id("气球"), turo]);
    assert_eq!(g.seats[1].prizes.len(), 6);
    assert_eq!(g.seats[0].last_ko, 0);
    assert!(g.supported);
    step_choice(&mut alone, action);
    assert_eq!(alone.outcome().unwrap().winner, Some(1));
}

#[test]
fn sacred_ash_needs_a_pokemon_and_cannot_return_energy() {
    let mut g = setup();
    let ash = id("圣灰");
    let mon = id("梦幻ex");
    g.seats[0].hand.push(ash);
    g.seats[0].discard.push(id("基本草能量"));
    assert!(plays(&g).is_empty());
    g.seats[0].discard.push(mon);
    let ash_action = plays(&g)[0].clone();
    step_choice(&mut g, ash_action);
    assert_eq!(g.legal(), [Action::Resolve { slot: 0, index: 1 }]);
    g.step(0).unwrap();
    if g.phase == Phase::Resolve {
        step_choice(&mut g, Action::Skip);
    }
    assert!(g.seats[0].deck.contains(&mon));
    assert_eq!(g.seats[0].discard, [id("基本草能量"), ash]);
}

#[test]
fn paid_search_has_no_information_about_hidden_targets_until_commitment() {
    let mut g = setup();
    let fire = id("基本火能量");
    g.seats[0].hand = vec![id("秘密箱"), id("大地容器"), id("派帕"), fire];
    g.seats[0].deck = vec![fire, id("气球"), id("伤药")];
    let mut miss = g.clone();
    miss.seats[0].deck.fill(id("梦幻ex"));
    assert_eq!(plays(&g), plays(&miss));
    let action = plays(&miss)[0].clone();
    step_choice(&mut miss, action);
    for _ in 0..4 {
        assert_eq!(miss.legal(), [Action::StopSearch]);
        miss.step(0).unwrap();
    }
    assert_eq!(miss.phase, Phase::Main);
    assert_eq!(miss.seats[0].discard.len(), 4);
    assert!(miss.seats[0].hand.is_empty());
    assert!(!miss.box_search);
    g.seats[0].deck.clear();
    assert!(plays(&g).is_empty());
}
