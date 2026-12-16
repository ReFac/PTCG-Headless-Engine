//! End-to-end checks of versioned scenario JSON and the public step API.
use super::{attack_action as attack, *};
use crate::Environment;
use serde_json::{json, Value};

const KANGASKHAN: &str = "cn-984053263ac7bde3";
const TORKOAL: &str = "cn-5db91ce5fd5bab76";
const DUSKULL: &str = "cn-3977e0dae39a47d7";
const FIRE: &str = "cn-94510224c73d30c6";

fn environment(modifiers: Value) -> Environment {
    serde_json::from_value(json!({"version": 1, "label": "regression", "modifiers": modifiers}))
        .unwrap()
}

fn catalog(modifiers: Value) -> Catalog {
    Catalog::load_with_environment("data/zh-CN.jsonl", environment(modifiers)).unwrap()
}

// Modifiers alone leave the compiled card order unchanged.
fn game(catalog: &Catalog) -> Game<'_> {
    let mut g: Game<'_> = zh_fixture();
    assert!(g
        .catalog
        .cards
        .iter()
        .map(|c| &c.id)
        .eq(catalog.cards.iter().map(|c| &c.id)));
    g.catalog = catalog;
    g
}

fn act(g: &mut Game<'_>, action: Action) {
    let index = action_index(&g.observe().actions, action);
    g.step(index).unwrap();
}

fn play(hand: usize) -> Action {
    Action::Play {
        hand,
        target: 0,
        source: 0,
        energy: 0,
    }
}

#[test]
fn modifiers_require_all_filters_on_both_sides_and_cap_distinct_types() {
    let c = catalog(json!([
        {"key":"rainbow","op":"attack_bonus","amount":20,"cap":30,
         "when":[
            {"count":{"zone":"active","filter":{"category":"basic","element":"Colorless","ids":[KANGASKHAN],"tag":"基础"}}},
            {"count":{"zone":"bench","filter":{"element":"Fire","names":["煤炭龟"]}},"min":2},
            {"count":{"side":"opponent","zone":"bench","measure":"damage_counters"},"min":3,"max":3},
            {"count":{"side":"opponent","zone":"active","filter":{"has_power":false}}}
         ],
         "per":{"zone":"bench","measure":"distinct_types"}},
        {"key":"cover","op":"defense","amount":10,"per":{"zone":"field","measure":"damaged"}}
    ]));
    let mut g = game(&c);
    g.seats[0].field[0].energy.push(zh(FIRE));
    g.seats[0].field.push(cn(TORKOAL));
    g.seats[1].field[1].damage = 30;
    assert_eq!(g.modifier(0, Operation::AttackBonus), 20);
    g.seats[0].field.push(cn(DUSKULL));
    assert_eq!(g.modifier(0, Operation::AttackBonus), 30);
    assert_eq!(g.modifier(1, Operation::AttackBonus), 0);
    let mut outside = g.clone();
    outside.seats[1].field[1].damage = 40;
    assert_eq!(outside.modifier(0, Operation::AttackBonus), 0);
    outside.seats[1].field[1].damage = 30;
    outside.seats[0].field.remove(1);
    assert_eq!(outside.modifier(0, Operation::AttackBonus), 0);
    act(&mut g, attack(0));
    assert_eq!(g.seats[1].field[0].damage, 50); // 30 base + 30 capped - 10 defense
}

#[test]
fn attached_card_counts_differ_from_energy_units_and_distinct_names() {
    let c = catalog(json!([
        {"key":"active","op":"attack_bonus","amount":10,"per":{"zone":"active_energy"}},
        {"key":"units","op":"defense","amount":10,"per":{"zone":"active","measure":"energy_units"}},
        {"key":"names","op":"retreat_discount","amount":1,"per":{"zone":"attached","measure":"distinct_names"}},
        {"key":"special","op":"counter_on_hit","amount":1,"per":{"zone":"attached","filter":{"category":"special_energy"}}}
    ]));
    let mut g = game(&c);
    let mut dragon = cn("cn-de361ba85be18947");
    dragon.stack.push(zh("cn-394f7fffcb268e84")); // Drakloak
    dragon.energy = vec![zh("新冲天能量"), zh(FIRE)];
    g.seats[0].field[0] = dragon;
    g.seats[0].field[1].energy = vec![zh(FIRE), zh("薄雾能量")];
    g.seats[0].hand = vec![zh("cn-8e5891c2d3fce94e")]; // Dragapult ex
    assert_eq!(g.modifier(0, Operation::Defense), 20);
    act(&mut g, Action::Evolve { hand: 0, slot: 0 });
    assert_eq!(g.observe().played_this_turn, &[zh("cn-8e5891c2d3fce94e")]);
    assert_eq!(g.modifier(0, Operation::Defense), 30);
    assert_eq!(g.modifier(0, Operation::AttackBonus), 20);
    assert_eq!(g.modifier(0, Operation::RetreatDiscount), 3);
    assert_eq!(g.modifier(0, Operation::CounterOnHit), 2);
}

#[test]
fn draw_search_play_and_end_draw_are_separate_and_reset_before_the_next_actor() {
    let c = catalog(json!([
        {"key":"draw","op":"attack_bonus","amount":10,"per":{"zone":"drawn","filter":{"category":"basic_energy","element":"Fire"}}},
        {"key":"played","op":"colorless_discount","amount":1,"per":{"zone":"played"}},
        {"key":"refill","op":"end_draw","amount":2,"when":[
            {"count":{"zone":"played","filter":{"category":"item"}}},
            {"count":{"zone":"drawn"},"min":3,"max":3},
            {"count":{"zone":"hand","filter":{"category":"special_energy"}}}
        ]}
    ]));
    let mut g = game(&c);
    let supporter = zh("cn-0d7517be632c10b4");
    let item = zh("cn-cba5fbaf9a0a2ed4");
    let energy = zh(FIRE);
    let jet = zh("喷射能量");
    let turtle = zh(TORKOAL);
    g.seats[0].hand = vec![supporter, item];
    g.seats[0].deck = vec![energy, energy, energy, turtle, energy, energy, jet];
    g.seats[1].deck.push(zh("基本水能量"));
    act(&mut g, play(0));
    assert_eq!(g.observe().drawn_this_turn, &[jet, energy, energy]);
    assert_eq!(g.modifier(0, Operation::AttackBonus), 20);
    act(&mut g, play(0));
    act(&mut g, Action::Pick { card: turtle });
    assert_eq!(g.observe().drawn_this_turn, &[jet, energy, energy]);
    assert_eq!(g.observe().played_this_turn, &[supporter, item]);
    act(&mut g, Action::Attach { hand: 1, slot: 0 });
    act(&mut g, Action::Place { hand: 2 });
    assert_eq!(
        g.observe().played_this_turn,
        &[supporter, item, energy, turtle]
    );
    assert_eq!(g.modifier(0, Operation::ColorlessDiscount), 4);
    assert_eq!(g.modifier(0, Operation::AttackBonus), 20);
    assert_eq!(g.modifier(0, Operation::EndDraw), 2);
    let before = g.seats[0].hand.len();
    act(&mut g, Action::End);
    assert_eq!(g.seats[0].hand.len(), before + 2);
    assert_eq!(g.seats[0].draw_count, 5);
    assert!(g.seats[0].drawn.is_empty() && g.seats[0].played.is_empty());
    assert_eq!(g.observe().drawn_this_turn, &[zh("基本水能量")]);
    assert!(g.observe().played_this_turn.is_empty());
    assert_eq!(g.modifier(0, Operation::AttackBonus), 0);
    assert_eq!(g.modifier(0, Operation::EndDraw), 0);
    let mut hidden = g.clone();
    hidden.seats[0].drawn.push(zh(FIRE));
    hidden.seats[0].hand.fill(zh(DUSKULL));
    assert_eq!(
        serde_json::to_value(g.observe()).unwrap(),
        serde_json::to_value(hidden.observe()).unwrap()
    );
}

#[test]
fn discount_removes_only_colorless_symbols_even_when_it_exceeds_the_entire_cost() {
    let c = catalog(json!([{"key":"waive","op":"colorless_discount","amount":5}]));
    let mut g = game(&c);
    assert!(g.legal().contains(&attack(1))); // Two Colorless with no Energy.
    g.seats[0].field.swap(0, 1);
    g.seats[0].field[0].energy = vec![zh(FIRE), zh("基本水能量")];
    assert!(g.legal().contains(&attack(0)));
    assert!(!g.legal().contains(&attack(1))); // Fire + Fire + Colorless.
    g.seats[0].field[0].energy[1] = zh(FIRE);
    act(&mut g, attack(1));
    assert_eq!(g.seats[1].field[0].damage, 110);
}

#[test]
fn checkup_heals_and_counter_conditions_use_the_same_two_seat_snapshot() {
    let c = catalog(json!([
        {"key":"heal","op":"checkup_heal","amount":20},
        {"key":"echo","op":"checkup_counters","amount":1,
         "when":[{"count":{"side":"opponent","zone":"active","measure":"damaged"}}]}
    ]));
    let mut g = game(&c);
    g.seats[0].field[0].damage = 10;
    act(&mut g, Action::End);
    assert_eq!(g.seats[0].field[0].damage, 0);
    assert_eq!(g.seats[1].field[0].damage, 10);
    act(&mut g, Action::End);
    assert_eq!(g.seats[0].field[0].damage, 10);
    assert_eq!(g.seats[1].field[0].damage, 0);
}

#[test]
fn counter_on_hit_uses_defender_conditions_and_can_cause_a_double_knockout() {
    let c = catalog(json!([
        {"key":"reflect","op":"counter_on_hit","amount":2,
         "when":[{"count":{"zone":"active","filter":{"element":"Fire"}}}]},
        {"key":"shield","op":"defense","amount":30,
         "when":[{"count":{"zone":"active_tool"}}]}
    ]));
    let mut g = game(&c);
    g.seats[0].field[0].energy.push(zh(FIRE));
    g.seats[1].field.swap(0, 1); // Torkoal only reflects while Active.
    let mut blocked = g.clone();
    blocked.seats[1].field[0].tool = Some(zh("气球"));
    act(&mut blocked, attack(0));
    assert_eq!(blocked.seats[1].field[0].damage, 0);
    assert_eq!(blocked.seats[0].field[0].damage, 0);
    let mut normal = g.clone();
    act(&mut normal, attack(0));
    assert_eq!(normal.seats[1].field[0].damage, 30);
    assert_eq!(normal.seats[0].field[0].damage, 20);
    g.seats[0].field[0].damage = 110;
    g.seats[1].field[0].damage = 100;
    act(&mut g, attack(0));
    for p in &g.seats {
        assert_eq!(p.prizes.len(), 5);
        assert_eq!(p.hand.len(), 1);
        assert!(p.drawn.is_empty()); // Taking a prize isn't a draw.
        assert!(p.promote);
    }
    for seat in [1, 0] {
        assert_eq!((g.actor, g.phase), (seat, Phase::Promote));
        act(&mut g, Action::Promote { slot: 0 });
    }
    assert_eq!((g.actor, g.turn), (1, 4));
}

#[test]
fn stadium_is_shared_and_only_unsuppressed_tools_grant_modifiers() {
    let c = catalog(json!([
        {"key":"gear","op":"attack_bonus","amount":10,"per":{"zone":"tools","filter":{"category":"tool"}}},
        {"key":"active","op":"retreat_discount","amount":1,"per":{"zone":"active_tool"}},
        {"key":"venue","op":"defense","amount":20,"when":[{"count":{"zone":"stadium","filter":{"names":["重力山"]}}}]},
        {"key":"removed","op":"end_draw","amount":1,"per":{"zone":"discard","filter":{"category":"stadium"}}}
    ]));
    let mut g = game(&c);
    let balloon = zh("气球");
    let charm = zh("勇气护符");
    let mountain = zh("重力山");
    g.seats[0].hand = vec![balloon, charm, mountain];
    act(&mut g, Action::Equip { hand: 0, slot: 1 });
    assert_eq!(g.retreat(0), 2);
    act(&mut g, Action::Equip { hand: 0, slot: 0 });
    assert_eq!(g.retreat(0), 1);
    assert_eq!(g.modifier(0, Operation::AttackBonus), 20);
    assert_eq!(g.modifier(1, Operation::AttackBonus), 0);
    act(&mut g, Action::Stadium { hand: 0 });
    assert_eq!(g.observe().played_this_turn, &[balloon, charm, mountain]);
    for seat in 0..2 {
        assert_eq!(g.modifier(seat, Operation::Defense), 20);
    }
    act(&mut g, Action::End);
    g.seats[1].hand = vec![zh("阻碍之塔")];
    act(&mut g, Action::Stadium { hand: 0 });
    assert_eq!(g.seats[0].field[0].tool, Some(charm));
    assert_eq!(g.retreat(0), 2);
    assert_eq!(g.modifier(0, Operation::AttackBonus), 0);
    assert_eq!(g.modifier(0, Operation::Defense), 0);
    assert_eq!(g.modifier(0, Operation::EndDraw), 1);
    assert_eq!(g.modifier(1, Operation::EndDraw), 0);
}

#[test]
fn either_half_identifies_one_shared_stadium_and_two_physical_discards() {
    let env = environment(json!([
        {"key":"right","op":"defense","amount":10,
         "per":{"zone":"stadium","filter":{"ids":["me6-95"]}}},
        {"key":"both","op":"attack_bonus","amount":20,
         "per":{"zone":"stadium","filter":{"ids":["me6-94","me6-95"]}}},
        {"key":"used","op":"end_draw","amount":1,
         "per":{"zone":"discard","filter":{"category":"stadium"}}}
    ]));
    let c = Catalog::load_with_environment("data/en.jsonl", env).unwrap();
    let mut g: Game<'_> = fixture();
    g.catalog = &c;
    g.seats[0].hand = vec![id("me6-94"), id("me6-95")];
    act(&mut g, Action::PairStadium { left: 0, right: 1 });
    for seat in 0..2 {
        assert_eq!(g.modifier(seat, Operation::Defense), 10);
        assert_eq!(g.modifier(seat, Operation::AttackBonus), 20);
    }
    g.remove_stadium();
    assert_eq!(g.modifier(0, Operation::Defense), 0);
    assert_eq!(g.modifier(0, Operation::EndDraw), 2);
}

// Keep negative parser cases independent of the size of the full snapshot.
fn small_source() -> String {
    let g = zh_fixture();
    [KANGASKHAN, TORKOAL, FIRE]
        .map(|id| g.catalog.source(id).unwrap().to_string())
        .join("\n")
}

#[test]
fn marks_bans_and_copy_limits_restrict_deck_validation_but_basic_energy_is_mark_exempt() {
    let src = small_source();
    let env = serde_json::from_value(json!({
        "version":1,"label":"G only","marks":["G"],"limits":{(KANGASKHAN):2}
    }))
    .unwrap();
    let c = Catalog::with_environment(&src, env).unwrap();
    assert!(c.lookup(KANGASKHAN).is_some());
    assert!(c.lookup(FIRE).is_some()); // H
    assert_eq!(c.exclusion(TORKOAL), Some("outside_environment")); // H
    let deck = |copies| {
        Deck::from([
            (KANGASKHAN.to_string(), copies),
            (FIRE.to_string(), 60 - copies),
        ])
    };
    assert!(c.validate(&deck(2)).is_ok());
    assert!(c.validate(&deck(3)).is_err());
    let mut ban = Environment::default();
    ban.banned_ids.insert(FIRE.into());
    let c = Catalog::with_environment(&src, ban).unwrap();
    assert_eq!(c.exclusion(FIRE), Some("outside_environment"));
    assert!(c.validate(&deck(2)).is_err());
}

#[test]
fn reject_private_queries_in_both_triggers_and_counters() {
    let src = small_source();
    for zone in ["hand", "drawn"] {
        for (side, op) in [
            ("opponent", "attack_bonus"),
            ("opponent", "end_draw"),
            ("opponent", "colorless_discount"),
            ("own", "defense"),
            ("own", "retreat_discount"),
            ("own", "counter_on_hit"),
            ("own", "checkup_heal"),
            ("own", "checkup_counters"),
        ] {
            let query = json!({"zone":zone,"side":side});
            for rule in [
                json!({"key":"unsafe","op":op,"amount":10,"per":query}),
                json!({"key":"unsafe","op":op,"amount":10,"when":[{"count":query}]}),
            ] {
                let err = Catalog::with_environment(&src, environment(json!([rule])))
                    .err()
                    .expect("private query must fail");
                assert!(
                    err.contains("private"),
                    "{rule:?} failed for another reason: {err}"
                );
            }
        }
    }
}

#[test]
fn reject_unknown_marks_tags_card_ids_invalid_metrics_ranges_and_typos() {
    let src = small_source();
    for metadata in [
        json!({"marks":["UNKNOWN"]}),
        json!({"banned_ids":["cn-unknown"]}),
        json!({"limits":{(FIRE):0}}),
        json!({"limits":{(FIRE):3},"banned_ids":[FIRE]}),
    ] {
        let mut value = json!({"version":1,"label":"invalid"});
        value
            .as_object_mut()
            .unwrap()
            .extend(metadata.as_object().unwrap().clone());
        let env = serde_json::from_value(value).unwrap();
        assert!(Catalog::with_environment(&src, env).is_err());
    }
    for query in [
        json!({"zone":"active","filter":{"tag":"never-seen"}}),
        json!({"zone":"field","filter":{"ids":["cn-missing"]}}),
        json!({"zone":"bench","filter":{"names":["unknown"]}}),
        json!({"zone":"stadium","side":"opponent"}),
        json!({"zone":"discard","filter":{"has_power":true}}),
        json!({"zone":"discard","measure":"energy_units"}),
        json!({"zone":"attached","measure":"distinct_types"}),
    ] {
        let env = environment(json!([{"key":"bad","op":"attack_bonus","amount":10,"per":query}]));
        assert!(
            Catalog::with_environment(&src, env).is_err(),
            "accepted {query}"
        );
    }
    for mods in [
        json!([{"key":"bad","op":"attack_bonus","amount":15}]),
        json!([{"key":"bad","op":"defense","amount":20,"cap":15}]),
        json!([{"key":"bad","op":"end_draw","amount":21}]),
        json!([{"key":"bad","op":"defense","amount":20,"when":[{"count":{"zone":"field"},"min":3,"max":2}]}]),
        json!([{"key":"dup","op":"end_draw","amount":1},{"key":"dup","op":"attack_bonus","amount":10}]),
    ] {
        assert!(Catalog::with_environment(&src, environment(mods)).is_err());
    }
    assert!(serde_json::from_value::<Environment>(json!({
        "version":1,"label":"bad field","modifiers":[
            {"key":"test","op":"attack_bonus","amount":10,"per":{"zone":"drawn","sied":"opponent"}}
        ]
    }))
    .is_err());
}

#[test]
fn formation_gate_checks_two_independent_requirements_before_exposing_an_action() {
    let env: Environment =
        serde_json::from_str(include_str!("../../../configs/formation.json")).unwrap();
    let c = Catalog::load_with_environment("data/zh-CN.jsonl", env).unwrap();
    let mut g = game(&c);
    let source = cn("cn-483294932e2f25ed");
    g.seats[0].field = vec![source.clone(), source];
    let usable = |g: &Game<'_>| {
        g.legal()
            .iter()
            .any(|a| matches!(a, Action::Power { slot: 0, .. }))
    };
    assert!(!usable(&g));
    g.seats[0].field[1] = cn(TORKOAL);
    assert!(!usable(&g));
    g.seats[0].field[1] = cn("cn-d7fda419bf5b1df1");
    assert!(usable(&g));
    g.seats[1].field[0] = cn("cn-39c15ba775273eeb");
    assert!(!usable(&g));
}

#[test]
fn a_gate_cannot_invent_an_ability_or_query_opponent_draws() {
    let mut env: Environment =
        serde_json::from_str(include_str!("../../../configs/formation.json")).unwrap();
    let mut requirements = env.ability_gates.remove("cn-483294932e2f25ed").unwrap();
    env.ability_gates
        .insert(KANGASKHAN.into(), requirements.clone());
    assert!(Catalog::load_with_environment("data/zh-CN.jsonl", env.clone()).is_err());
    env.ability_gates.clear();
    requirements[0].count.zone = crate::environment::Zone::Drawn;
    requirements[0].count.side = crate::environment::Side::Opponent;
    env.ability_gates
        .insert("cn-483294932e2f25ed".into(), requirements);
    assert!(Catalog::load_with_environment("data/zh-CN.jsonl", env).is_err());
}
