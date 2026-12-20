//! Exercise the desktop's deck operations directly through the headless client.
use cardlab::{
    client::decks::{self, CardIndex, Group, Library},
    Catalog, Deck, Environment, Game,
};
use std::{fs, path::Path, sync::OnceLock};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn catalog(region: &str) -> &'static Catalog {
    static EN: OnceLock<Catalog> = OnceLock::new();
    static CN: OnceLock<Catalog> = OnceLock::new();
    let cell = match region {
        "en" => &EN,
        "zh-CN" => &CN,
        _ => unreachable!(),
    };
    cell.get_or_init(|| {
        Catalog::standard(region, Environment::default())
            .unwrap()
            .with_printings()
            .unwrap()
    })
}

fn legacy(path: &str) -> Deck {
    serde_json::from_slice(&fs::read(Path::new(ROOT).join("decks").join(path)).unwrap()).unwrap()
}

#[test]
fn groups_count_aliases_once_per_physical_print_or_rules_record() {
    let deck = Deck::from([
        ("sv5-104".into(), 1),
        ("en:TEF-104".into(), 1),
        ("TEF-193".into(), 1),
        ("en:30C-90".into(), 1),
    ]);
    let compact = Catalog::standard("en", Environment::default()).unwrap();
    for c in [&compact, catalog("en")] {
        let idx = CardIndex::new(c);
        let expected = c.printed_deck(&deck).unwrap();
        let entries = idx.entries(&deck);
        assert_eq!(idx.totals(&deck), [4, 0, 0]);
        assert_eq!(entries.len(), expected.len());
        for (i, count) in entries {
            assert_eq!(expected[c.deck_key(i)], count);
        }
        let id = c.deck_index("en:TEF-104").unwrap();
        for alias in ["TEF-104", "en:TEF-104", "en:sv5-104"] {
            assert_eq!(idx.id(alias), Some(id));
            assert_eq!(idx.search(alias, None, None).first(), Some(&id));
        }
    }
}

#[test]
fn ability_search_and_print_replacement_distinguish_same_named_pokemon() {
    for (region, name, abilities, prints) in [
        (
            "en",
            "Gengar ex",
            ["Gnawing Curse", "Fainting Spell"],
            ["TEF-104", "TEF-193", "30C-90", "30C-154"],
        ),
        (
            "zh-CN",
            "梦幻ex",
            ["再起动", "记忆螺旋"],
            ["151C-151", "151C-185", "30thC-057", "30thC-129"],
        ),
    ] {
        let c = catalog(region);
        let idx = CardIndex::new(c);
        let [a, alt_a, b, alt_b] = prints.map(|p| idx.id(p).unwrap());
        for (i, ability) in [a, b].into_iter().zip(abilities) {
            let matches = idx.search(&format!("{name} {ability}"), Some(Group::Pokemon), None);
            assert_eq!(matches, c.versions(i));
            assert_eq!(
                c.source(&c.cards[i].id).unwrap()["abilities"][0]["name"],
                ability
            );
        }
        let mut deck = Deck::new();
        for i in [a, a, b, b] {
            decks::add(c, &mut deck, i).unwrap();
        }
        let rules = c.normalize_deck(&deck).unwrap();
        assert_eq!(rules.len(), 2);
        decks::replace_print(c, &mut deck, a, alt_a, 1).unwrap();
        decks::replace_print(c, &mut deck, b, alt_b, 1).unwrap();
        assert_eq!(c.normalize_deck(&deck).unwrap(), rules);
        let before = deck.clone();
        assert!(decks::replace_print(c, &mut deck, alt_a, alt_b, 1).is_err());
        assert!(decks::add(c, &mut deck, b).is_err());
        assert_eq!(deck, before);

        let (basic, energy) = match region {
            "en" => ("en:TEF-44", "en:SVE-2"),
            _ => ("zh-CN:CSVH4eC-005", "zh-CN:CSVSC-WAT"),
        };
        deck.insert(basic.into(), 1);
        deck.insert(energy.into(), 55);
        let root =
            std::env::temp_dir().join(format!("ptcg-abilities-{:016x}", rand::random::<u64>()));
        fs::create_dir(&root).unwrap();
        decks::save(&root, region, "Mixed", &deck, c, false).unwrap();
        let file = root.join("decks/custom").join(region).join("Mixed.json");
        let restored: Deck = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(restored, deck);
        Game::new(c, [&restored; 2], 42, 1024).unwrap();
    }
}

#[test]
fn all_playable_prints_round_trip_and_search_in_collector_order() {
    for region in ["en", "zh-CN"] {
        let c = catalog(region);
        let idx = CardIndex::new(c);
        let compact = CardIndex::new(&Catalog::standard(region, Environment::default()).unwrap());
        let results = idx.search("", None, None);
        assert_eq!(results.len(), c.cards.len());
        for (rank, &i) in results.iter().enumerate() {
            let p = c.printing(i).unwrap();
            assert_eq!(p.key, format!("{region}:{}", p.official_id));
            assert_eq!(c.deck_index(c.deck_key(i)), Some(i), "{}", p.key);
            assert_eq!(c.deck_index(&p.official_id), Some(i), "{}", p.key);
            let qualified = format!("{region}:{}", p.source_id);
            for key in [&p.key, &p.official_id, &qualified, &p.source_id] {
                assert_eq!(c.deck_index(key), Some(i), "{key}");
                assert_eq!(idx.id(key), Some(i), "{key}");
                assert_eq!(compact.id(key), Some(p.rules_index), "{key}");
            }
            assert_eq!(idx.printing(i), p.official_id);
            // Include attacks, Abilities, stats and any Legendary Stadium half.
            if i != p.rules_index {
                assert_eq!(
                    serde_json::json!(c.cards[i]),
                    serde_json::json!(c.cards[p.rules_index]),
                    "rules changed for {}",
                    p.key
                );
            }
            assert!(c.versions(i).contains(&i));
            assert_eq!(c.versions(i), c.versions(p.rules_index));
            if rank > 0 {
                assert!(c.printing(results[rank - 1]).unwrap().compare(p).is_lt());
            }
            if p.rules_index == i {
                assert!(c.versions(i).windows(2).all(|pair| c
                    .printing(pair[0])
                    .unwrap()
                    .compare(c.printing(pair[1]).unwrap())
                    .is_lt()));
            }
        }
    }
    let c = catalog("en");
    let idx = CardIndex::new(c);
    let fire = idx.search("", Some(Group::Energy), Some("火"));
    let first = c.deck_index("en:SVE-2").unwrap();
    let second = c.deck_index("en:SVE-10").unwrap();
    assert_eq!(c.versions(second), [first, second]);
    assert!(fire.windows(2).any(|w| w == [first, second]));
    assert_eq!(idx.search("sve-10", None, None).first(), Some(&second));
    let deck = Deck::from([("en:SVE-10".into(), 1), ("en:SVE-2".into(), 2)]);
    assert_eq!(idx.entries(&deck), [(first, 2), (second, 1)]);
}

#[test]
fn local_number_outranks_foreign_alias_and_other_printings() {
    let zh = CardIndex::new(catalog("zh-CN"));
    let hits = zh.search("  svp-100  ", None, None);
    assert_eq!(zh.printing(hits[0]), "SVP-100");
    // Preserve the English alias and fuzzy matches behind the local printing.
    assert!(hits.contains(&zh.id("zh-CN:CSV2C-107").unwrap()));
    assert_eq!(
        zh.search("SVP-103", Some(Group::Pokemon), None)
            .first()
            .copied(),
        zh.id("zh-CN:SVP-103")
    );
    assert!(zh.search("SVP-100", Some(Group::Energy), None).is_empty());

    let en = CardIndex::new(catalog("en"));
    for (query, expected) in [("SVP-150", "SVP-150"), ("ME5-28", "PBL-28")] {
        let hits = en.search(query, None, None);
        assert_eq!(en.printing(hits[0]), expected);
        assert!(hits.len() > 1);
    }
}

#[test]
fn alternates_do_not_inflate_rules_coverage() {
    for region in ["en", "zh-CN"] {
        let c = catalog(region);
        let rules = (0..c.cards.len())
            .filter(|&i| c.printing(i).unwrap().rules_index == i)
            .count();
        assert!(rules < c.cards.len());
        assert_eq!(c.coverage()["playable"], rules);
    }
}

#[test]
fn legacy_presets_keep_their_rules_and_prints_are_local_to_each_seat() {
    for (region, original, alternate) in [
        ("en", "en:PRE-109", "en:PRE-137"),
        ("zh-CN", "zh-CN:CSV9.5C-195", "zh-CN:CSV9.5C-216"),
    ] {
        let c = catalog(region);
        let mut lib = Library::open(Path::new(ROOT), region, c).unwrap();
        let mut paths = vec![
            format!("{region}-fire.json"),
            format!("{region}-water.json"),
        ];
        let folder = if region == "zh-CN" {
            "fuzhou"
        } else {
            "en-event"
        };
        paths.extend((1..=32).map(|n| format!("{folder}/{n:02}.json")));
        assert_eq!(
            lib.entries.iter().filter(|e| !e.custom).count(),
            paths.len()
        );
        for (entry, path) in lib.entries.iter().zip(paths) {
            let raw = legacy(&path);
            assert_eq!(c.printed_deck(&raw).unwrap(), entry.deck, "{path}");
            assert_eq!(
                c.normalize_deck(&entry.deck).unwrap(),
                c.normalize_deck(&raw).unwrap(),
                "{path}"
            );
            Game::new(c, [&raw, &entry.deck], 1, 100).unwrap();
        }

        // Both seats start with the same fire fixture to test independent edits.
        lib.choose(0, 0).unwrap();
        lib.choose(1, 0).unwrap();
        let base = &lib.entries[0].deck;
        let deck = &mut lib.lineups[1];
        let a = lib.index.id(original).unwrap();
        let b = lib.index.id(alternate).unwrap();
        decks::replace_print(c, deck, a, b, 1).unwrap();
        assert_eq!((deck[original], deck[alternate]), (3, 1));
        assert_eq!(lib.index.totals(deck), [16, 24, 20]);
        let split = deck.clone();
        let mut incomplete = split.clone();
        let energy = lib
            .index
            .entries(deck)
            .into_iter()
            .find(|&(i, _)| lib.index.group(i) == Group::Energy)
            .unwrap()
            .0;
        assert!(decks::remove(c, &mut incomplete, energy));
        assert!(decks::add(c, &mut incomplete, b).is_err());
        incomplete.insert(alternate.into(), 2);
        assert!(c.validate(&incomplete).unwrap_err().contains("four copies"));
        assert!(decks::replace_print(c, deck, a, b, 4).is_err());
        assert!(decks::replace_print(c, deck, a, b, 0).is_err());
        assert_eq!(*deck, split);
        decks::replace_print(c, deck, a, b, 3).unwrap();
        assert!(!deck.contains_key(original));
        assert_eq!(deck[alternate], 4);
        assert_eq!(
            c.normalize_deck(deck).unwrap(),
            c.normalize_deck(base).unwrap()
        );
        decks::replace_print(c, deck, b, a, 4).unwrap();
        assert_eq!(lib.lineups[1], *base);
        assert_eq!(lib.lineups[0], *base);
    }
}

#[test]
fn saved_deck_keeps_each_selected_print() {
    let c = catalog("en");
    let dir = std::env::temp_dir().join(format!("ptcg-prints-{:016x}", rand::random::<u64>()));
    let folder = dir.join("decks");
    fs::create_dir_all(&folder).unwrap();
    for file in ["en-fire.json", "en-water.json"] {
        fs::copy(Path::new(ROOT).join("decks").join(file), folder.join(file)).unwrap();
    }
    let mut deck = legacy("en-fire.json");
    let energy = c.deck_index("SVE-2").unwrap();
    assert!(decks::remove(c, &mut deck, energy));
    assert!(deck.contains_key("en:SVE-2"));
    decks::add(c, &mut deck, c.deck_index("en:SVE-10").unwrap()).unwrap();
    let a = c.deck_index("en:PRE-109").unwrap();
    let b = c.deck_index("en:PRE-137").unwrap();
    assert!(decks::remove(c, &mut deck, a));
    assert!(!decks::remove(c, &mut deck, b));
    decks::add(c, &mut deck, b).unwrap();
    assert_eq!((deck["en:PRE-109"], deck["en:PRE-137"]), (3, 1));
    let saved = decks::save(&dir, "en", "Mixed prints", &deck, c, false).unwrap();
    assert_eq!(saved.deck, deck);
    let on_disk: Deck =
        serde_json::from_slice(&fs::read(folder.join("custom/en/Mixed prints.json")).unwrap())
            .unwrap();
    assert_eq!(on_disk, deck);
    let text = fs::read_to_string(folder.join("custom/en/Mixed prints.json")).unwrap();
    assert!(text.find("en:SVE-2").unwrap() < text.find("en:SVE-10").unwrap());
    let loaded = decks::load(&dir, "en", c).unwrap();
    assert!(loaded[2].custom);
    assert_eq!(loaded[2].deck, deck);
    assert!(decks::load(&dir, "zh-CN", c).is_err());
    assert!(decks::save(&dir, "zh-CN", "wrong", &deck, c, false).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn same_name_is_insufficient_for_swapping_but_counts_toward_four() {
    let c = catalog("en");
    let a = c.deck_index("en:TEF-44").unwrap();
    let b = c.deck_index("en:CRI-19").unwrap();
    assert_eq!(c.cards[a].name, c.cards[b].name);
    let mut deck = Deck::from([("en:TEF-44".into(), 2)]);
    let before = deck.clone();
    assert!(decks::replace_print(c, &mut deck, a, b, 1).is_err());
    assert_eq!(deck, before);
    decks::add(c, &mut deck, b).unwrap();
    decks::add(c, &mut deck, b).unwrap();
    assert!(decks::add(c, &mut deck, a).is_err());
    deck.insert("en:SVE-2".into(), 56);
    c.validate(&deck).unwrap();
    deck.insert("en:CRI-19".into(), 3);
    deck.insert("en:SVE-2".into(), 55);
    assert!(c.validate(&deck).unwrap_err().contains("four copies"));
}

#[test]
fn regional_prints_and_source_ids_cannot_cross_even_for_translated_cards() {
    for (local, foreign, energy, other) in [
        ("en", "zh-CN", "sve-2", "cn-94510224c73d30c6"),
        ("zh-CN", "en", "cn-94510224c73d30c6", "sve-2"),
    ] {
        let c = catalog(local);
        let foreign_catalog = catalog(foreign);
        let idx = CardIndex::new(c);
        let raw = legacy(&format!("{local}-fire.json"));
        assert_eq!(c.lookup(other).unwrap().id, energy);
        let key = foreign_catalog.deck_key(foreign_catalog.deck_index(other).unwrap());
        for id in [key, other] {
            let mut mixed = raw.clone();
            mixed.insert(energy.into(), 19);
            mixed.insert(id.into(), 1);
            assert_eq!(idx.id(id), None);
            assert_eq!(c.deck_index(id), None);
            assert!(c.printed_deck(&mixed).is_err());
            assert!(c.validate(&mixed).is_err());
            assert!(Game::new(c, [&raw, &mixed], 0, 100).is_err());
        }
        // Both regions issued SVP-105, with entirely different rules.
        let local_key = format!("{local}:SVP-105");
        let other_key = format!("{foreign}:SVP-105");
        let i = c.deck_index(&local_key).unwrap();
        assert_eq!(idx.id("SVP-105"), Some(i));
        assert_eq!(c.deck_index("SVP-105"), Some(i));
        assert_eq!(c.deck_index(&other_key), None);
        let mut deck = raw;
        deck.insert(energy.into(), 19);
        deck.insert("SVP-105".into(), 1);
        c.validate(&deck).unwrap();
        assert_eq!(c.printed_deck(&deck).unwrap()[&local_key], 1);
        deck.remove("SVP-105");
        deck.insert(other_key, 1);
        assert!(c.validate(&deck).is_err());
    }
}

#[test]
fn same_number_abroad_cannot_make_an_undated_local_reprint_legal() {
    // TWM-15 is legal on this date, but the English SVP-115 promo lacks a
    // verified first legal date. The Chinese SVP-115 has its own known date.
    let c = Catalog::standard(
        "en",
        Environment {
            as_of: Some("2026-12-13".into()),
            ..Default::default()
        },
    )
    .unwrap()
    .with_printings()
    .unwrap();
    assert!(c.deck_index("TWM-15").is_some());
    assert_eq!(c.canonical_id("SVP-115"), c.canonical_id("TWM-15"));
    for key in ["SVP-115", "en:SVP-115", "zh-CN:SVP-115"] {
        assert_eq!(c.exclusion(key), Some("printing_outside_environment"));
        assert!(c.lookup(key).is_none());
        assert!(c.deck_index(key).is_none());
        assert!(c.printed_deck(&Deck::from([(key.into(), 1)])).is_err());
    }
}

#[test]
fn limits_span_prints_and_future_reprints_are_excluded() {
    let mut env = Environment::default();
    env.limits.insert("card:sv5-14".into(), 2);
    let c = Catalog::standard("en", env)
        .unwrap()
        .with_printings()
        .unwrap();
    let mut deck = Deck::from([("en:TEF-14".into(), 1), ("en:PRE-7".into(), 1)]);
    assert!(decks::add(&c, &mut deck, c.deck_index("en:PRE-7").unwrap()).is_err());
    deck.insert("en:SVE-2".into(), 58);
    c.validate(&deck).unwrap();
    deck.insert("en:PRE-7".into(), 2);
    deck.insert("en:SVE-2".into(), 57);
    assert!(c.validate(&deck).unwrap_err().contains("copy limit"));

    let env = Environment {
        as_of: Some("2024-04-05".into()),
        ..Default::default()
    };
    let early = Catalog::standard("en", env)
        .unwrap()
        .with_printings()
        .unwrap();
    let old = early.deck_index("en:TEF-14").unwrap();
    assert_eq!(early.versions(old), [old]);
    assert_eq!(early.deck_index("en:PRE-7"), None);
    assert_eq!(CardIndex::new(&early).id("en:PRE-7"), None);
    assert!(early.printed_deck(&deck).is_err());
    assert!(early.validate(&deck).is_err());
    deck.remove("en:PRE-7");
    deck.insert("en:TEF-14".into(), 3);
    early.validate(&deck).unwrap();
}

#[test]
fn logical_id_survives_rotation_but_explicit_inactive_print_is_rejected() {
    let mut env = Environment::default();
    env.marks.insert("I".into());
    let c = Catalog::standard("en", env)
        .unwrap()
        .with_printings()
        .unwrap();
    let idx = CardIndex::new(&c);
    let active = c.deck_index("en:SVP-225").unwrap();
    assert_eq!(c.deck_index("svp-190"), Some(active));
    assert_eq!(idx.id("svp-190"), Some(active));
    assert_eq!(c.versions(active), [active]);
    for key in ["en:svp-190", "en:SVP-190"] {
        assert_eq!(c.deck_index(key), None);
        assert_eq!(idx.id(key), None);
        assert!(c.printed_deck(&Deck::from([(key.into(), 1)])).is_err());
    }
}

#[test]
fn opening_hand_retains_physical_indices_without_changing_seeded_rule_order() {
    let c = catalog("en");
    let raw = legacy("en-fire.json");
    let a = c.deck_index("en:SVE-2").unwrap();
    let b = c.deck_index("en:SVE-10").unwrap();
    let mut mixed = raw.clone();
    decks::replace_print(c, &mut mixed, a, b, 10).unwrap();
    let mut observed_both = false;
    for seed in 0..32 {
        let opening_hand = |deck| {
            let mut game = Game::new(c, [deck, deck], seed, 100).unwrap();
            game.step(0).unwrap();
            game.observe().hand.to_vec()
        };
        let selected = opening_hand(&mixed);
        observed_both |= selected.contains(&a) && selected.contains(&b);
        let rules = selected
            .iter()
            .map(|&i| c.printing(i).unwrap().rules_index)
            .collect::<Vec<_>>();
        assert_eq!(rules, opening_hand(&raw), "seed {seed}");
    }
    assert!(observed_both);
}

/// Rotate through all available artwork for repeat copies of a card. Audit
/// exact printing counts in every zone, including attached cards and prizes.
#[test]
fn mixed_prints_are_conserved_through_complete_bot_matches() {
    use cardlab::{
        game::Reason,
        policy::{Policy, Watchdog},
    };
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    for region in ["en", "zh-CN"] {
        let c = catalog(region);
        let rules = Catalog::standard(region, Environment::default()).unwrap();
        let lib = Library::open(Path::new(ROOT), region, c).unwrap();
        let mut decks = Vec::new();
        for entry in lib.entries.iter().filter(|d| !d.custom) {
            let mut mixed = Deck::new();
            for (i, n) in lib.index.entries(&entry.deck) {
                for &id in c.versions(i).iter().cycle().take(n) {
                    *mixed.entry(c.deck_key(id).to_owned()).or_default() += 1;
                }
            }
            assert_eq!(c.normalize_deck(&mixed), c.normalize_deck(&entry.deck));
            decks.push(mixed);
        }
        let trained: Policy = "trained".parse().unwrap();
        let (pairs, remainder) = decks.as_chunks::<2>();
        assert!(remainder.is_empty());
        for (i, pair) in pairs.iter().enumerate() {
            let seed = 20261215 + i as u64;
            let decks = pair.each_ref();
            let mut game = Game::new(c, decks, seed, 1024).unwrap();
            // Run the training catalog alongside the printed table. Their
            // observations use different IDs but must agree on rules and RNG.
            let mut reference = Game::new(&rules, decks, seed, 1024).unwrap();
            let mut guard = Watchdog::with_budget(c, std::time::Duration::from_secs(10));
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            let mut policy_rng = rng.clone();
            let inventory = decks.map(|d| c.inventory(d).unwrap());
            game.audit_inventory(inventory.each_ref()).unwrap();
            while game.outcome().is_none() {
                let policy = [trained, Policy::Greedy][game.actor()];
                let obs = game.observe();
                let expected = reference.observe();
                let ids: Vec<_> = obs
                    .hand
                    .iter()
                    .map(|&id| c.printing(id).unwrap().rules_index)
                    .collect();
                assert_eq!(
                    (obs.actor, obs.turn, obs.phase, ids.as_slice()),
                    (expected.actor, expected.turn, expected.phase, expected.hand),
                    "{region} seed {seed} step {}",
                    game.steps()
                );
                let choice = policy.choose(&rules, &expected, &mut policy_rng);
                reference.step(choice).unwrap();
                guard.step(&mut game, policy, &mut rng).unwrap();
                assert_eq!(game.outcome(), reference.outcome());
                game.audit_inventory(inventory.each_ref())
                    .unwrap_or_else(|e| panic!("{region} seed {seed} step {}: {e}", game.steps()));
            }
            assert_eq!(game.ai_timeouts(), [0, 0]);
            assert!(!matches!(
                game.outcome().unwrap().reason,
                Reason::StepLimit | Reason::JudgeRequired
            ));
        }
    }
}

#[test]
fn splitting_fire_energy_does_not_reroll_local_ai_actions() {
    use cardlab::{client::Battle, policy::Policy};
    let c = catalog("en");
    let fire = legacy("en-fire.json");
    let water = legacy("en-water.json");
    let mut split = fire.clone();
    decks::replace_print(
        c,
        &mut split,
        c.deck_index("SVE-2").unwrap(),
        c.deck_index("SVE-10").unwrap(),
        10,
    )
    .unwrap();
    let policies = [Some("trained".parse().unwrap()), Some(Policy::Greedy)];
    let mut base = Battle::new(c, [&fire, &water], policies, 8).unwrap();
    let mut mixed = Battle::new(c, [&split, &water], policies, 8).unwrap();
    while !base.ended() {
        assert!(base.step(None).unwrap().is_some());
        assert!(mixed.step(None).unwrap().is_some());
        let a = base.view();
        let b = mixed.view();
        for key in ["actor", "steps", "turn", "phase", "outcome"] {
            assert_eq!(a[key], b[key], "{key} at step {}", a["steps"]);
        }
    }
    assert!(mixed.ended());
}
