use super::{en as unit, *};

#[test]
fn all_reviewed_english_revisions_compile_and_are_unique() {
    let other: std::collections::HashSet<_> = include_str!("../../../data/effects/bindings.tsv")
        .lines()
        .chain(include_str!("../../../data/effects/abilities.tsv").lines())
        .map(|row| row.split_once('\t').unwrap().0)
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut missing = vec![];
    for row in include_str!("../../../data/effects/english.tsv").lines() {
        let key = row.split_once('\t').unwrap().0;
        assert!(!other.contains(key) && seen.insert(key), "{key}");
        if catalog().lookup(key).is_none() {
            missing.push((key, catalog().exclusion(key)));
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn new_revision_of_named_power_tool_or_attack_does_not_reuse_the_alias() {
    for key in ["sv6-25", "sv7-142", "sv7-131", "sv5-123", "me1-125"] {
        let mut card = catalog().source(key).unwrap().clone();
        assert!(crate::bindings::translated(&card));
        card["flavor"] = "Unrelated information".into();
        assert!(crate::bindings::translated(&card));
        if key == "sv6-25" {
            card["abilities"][0]["text"] = "A different effect.".into()
        } else if key == "sv5-123" {
            card["attacks"][1]["text"] = "A different effect.".into()
        } else {
            card["rules"][0] = "A different rule.".into()
        }
        assert!(!crate::bindings::translated(&card));
        assert!(Catalog::parse(&card.to_string())
            .unwrap()
            .lookup(key)
            .is_none());
    }
}

#[test]
fn teal_dance_and_crystal_interact_with_jamming_tower_and_energy_cost() {
    let mut g = fixture();
    g.seats[0].field[0] = unit("sv6-25");
    g.seats[0].hand = vec![id("sve-1"), id("sve-1"), id("sv7-142"), id("sv6-153")];
    let before = g.seats[0].deck.len();
    choose(&mut g, |a| matches!(a, Action::Power { slot: 0, .. }));
    assert!(g.seats[0].field[0].used);
    assert!(!g.attached);
    assert_eq!(g.seats[0].deck.len(), before - 1);
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Power { .. })));
    choose(&mut g, |a| matches!(a, Action::Attach { hand: 0, slot: 0 }));
    assert_eq!(g.observe().attack_info[0].missing, 1);
    choose(&mut g, |a| matches!(a, Action::Equip { hand: 0, slot: 0 }));
    assert!(g.legal().iter().any(|a| matches!(a, Action::Attack { .. })));
    choose(&mut g, |a| matches!(a, Action::Stadium { hand: 0 }));
    assert_eq!(g.seats[0].field[0].tool, Some(id("sv7-142")));
    assert_eq!(g.tool(0, 0), None);
    assert_eq!(g.observe().attack_info[0].missing, 1);
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Attack { .. })));
}

#[test]
fn candy_evolves_into_punk_up_and_only_allows_darkness_on_its_own_group() {
    let mut g = fixture();
    let dark = id("sve-7");
    g.seats[0]
        .field
        .extend([unit("sv10-134"), unit("sv10-134")]);
    g.seats[0].deck = vec![dark, dark, id("sve-5")];
    g.seats[0].hand = vec![id("me1-125"), id("sv10-136")];
    choose(&mut g, |a| {
        matches!(
            a,
            Action::Play {
                hand: 0,
                target: 1,
                ..
            }
        )
    });
    assert_eq!(g.seats[0].field[1].stack, [id("sv10-134"), id("sv10-136")]);
    assert!(matches!(g.pending, Some(Pending::PumpStart(true))));
    choose(&mut g, |a| matches!(a, Action::Resolve { .. }));
    assert_eq!(
        g.legal(),
        [
            Action::Resolve {
                slot: 1,
                index: dark
            },
            Action::Resolve {
                slot: 2,
                index: dark
            },
            Action::Skip
        ]
    );
    choose(&mut g, |a| matches!(a, Action::Resolve { slot: 2, .. }));
    choose(&mut g, |a| matches!(a, Action::Resolve { slot: 1, .. }));
    skip(&mut g);
    assert_eq!(g.seats[0].field[2].energy, [dark]);
    assert_eq!(g.seats[0].field[1].energy, [dark]);
    assert_eq!(g.seats[0].deck, [id("sve-5")]);
}

#[test]
fn damp_blocks_both_cursed_blast_stages_until_its_source_loses_its_power() {
    let mut g = fixture();
    g.seats[0]
        .field
        .extend([unit("sv6pt5-19"), unit("sv6pt5-20")]);
    g.seats[1].field[0] = unit("me2pt5-39");
    g.seats[1].field.push(unit("sv6-25"));
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Power { .. })));
    g.seats[0].field[0] = unit("sv5-78");
    for (slot, expected) in [(1, 50), (2, 130)] {
        let mut trial = g.clone();
        choose(
            &mut trial,
            |a| matches!(a, Action::Power {slot: i,target: 1,..} if *i == slot),
        );
        assert_eq!(trial.seats[1].field[1].damage, expected);
        assert_eq!(trial.seats[1].prizes.len(), 5);
        assert_eq!(trial.seats[0].field.len(), 2);
    }
}

#[test]
fn rainbow_dna_allows_only_eligible_evolutions_while_skyliner_applies_to_basics() {
    let mut g = fixture();
    g.seats[0].field = vec![unit("sv8pt5-75"), unit("sv8-76")];
    g.seats[0].hand = vec![id("sv8pt5-6"), id("sv6-53")];
    assert_eq!(g.retreat(0), 0);
    g.seats[0].field[0].entered = g.turn;
    assert!(!g.legal().iter().any(|a| matches!(a, Action::Evolve { .. })));
    g.seats[0].field[0].entered = 1;
    assert!(!g
        .legal()
        .iter()
        .any(|a| matches!(a, Action::Evolve { hand: 1, .. })));
    choose(&mut g, |a| matches!(a, Action::Evolve { hand: 0, slot: 0 }));
    assert_eq!(g.retreat(0), 2);
    assert_eq!(g.seats[0].field[0].top(), id("sv8pt5-6"));
}

#[test]
fn duskull_attack_returns_its_own_name_only() {
    let mut g = fixture();
    g.seats[0].field[0] = unit("sv6pt5-18");
    g.seats[0].field[0].energy.push(id("sve-5"));
    g.seats[0].discard = vec![id("sv6pt5-19"), id("sv6pt5-18")];
    choose(&mut g, |a| matches!(a, Action::Attack { attack: 0, .. }));
    assert_eq!(g.legal(), [Action::Resolve { slot: 0, index: 1 }]);
    g.step(0).unwrap();
    assert_eq!(g.seats[0].field[1].top(), id("sv6pt5-18"));
    assert_eq!(g.seats[0].discard, [id("sv6pt5-19")]);
}

#[test]
fn bench_protection_prevents_damage_but_not_spread_counters_unless_mist_attached() {
    let mut g = fixture();
    g.seats[0].field[0] = unit("sv6-130");
    g.seats[0].field[0].energy = vec![id("sve-2"), id("sve-5")];
    g.seats[1].field = vec![unit("sv6-141"), unit("sv10-10"), unit("sv6-25")];
    g.seats[1].field[2].energy.push(id("sv5-161"));
    g.hit_bench(1, 1, 30);
    assert_eq!(g.seats[1].field[1].damage, 0);
    choose(&mut g, |a| matches!(a, Action::Attack { attack: 1, .. }));
    for _ in 0..6 {
        assert_eq!(g.legal(), [Action::Resolve { slot: 1, index: 0 }]);
        g.step(0).unwrap();
    }
    assert_eq!(g.seats[1].field[1].damage, 60);
    assert_eq!(g.seats[1].field[2].damage, 0);
}

#[test]
fn active_knockout_awards_the_attack_bonus_and_rolls_wonder_kiss_only_once() {
    let mut g = fixture();
    g.seats[0].field = vec![unit("me55-72"), unit("sv8-72"), unit("sv8-72")];
    g.seats[0].field[0].energy = vec![id("sve-5"); 2];
    g.seats[1].field = vec![unit("sv8-58"), unit("sv6-25")];
    let mut survived = g.clone();
    choose(&mut survived, |a| {
        matches!(a, Action::Attack { attack: 0, .. })
    });
    assert!(survived.audit_coins().is_empty());
    assert_eq!(survived.seats[0].prizes.len(), 6);
    g.seats[1].field[0].damage = 20;
    choose(&mut g, |a| matches!(a, Action::Attack { attack: 0, .. }));
    assert_eq!(g.audit_coins().len(), 1);
    assert_eq!(g.seats[0].prizes.len(), 4 - usize::from(g.audit_coins()[0]));
}
