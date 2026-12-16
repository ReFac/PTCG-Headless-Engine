use cardlab::{library::region_name, Catalog, Deck, Environment};
use serde_json::{json, Value};
use std::sync::OnceLock;

fn chinese() -> &'static Catalog {
    static CN: OnceLock<Catalog> = OnceLock::new();
    CN.get_or_init(|| Catalog::standard("简中", Environment::default()).unwrap())
}
fn english() -> &'static Catalog {
    static EN: OnceLock<Catalog> = OnceLock::new();
    EN.get_or_init(|| Catalog::standard("en", Environment::default()).unwrap())
}

#[test]
fn bilingual_versions_keep_region_specific_rules_and_review_flags() {
    for alias in ["中文", "zh", "CN", "zh_hans", "简体中文", "zh-CN"] {
        assert_eq!(region_name(alias).unwrap(), "zh-CN");
    }
    assert!(region_name("zh-TW").is_err());
    let c = chinese();
    assert_eq!(
        c.canonical_id("sve-1"),
        c.canonical_id("cn-441d3422933fdc3c")
    );
    assert_eq!(c.lookup("card:sve-1").unwrap().name, "基本草能量");
    assert_eq!(
        english().lookup("cn-441d3422933fdc3c").unwrap().name,
        "Basic Grass Energy"
    );
    let one = c.lookup("cn-1e6d1fbcda9e67b8").unwrap();
    assert_eq!(one.id, c.lookup("cn-d2ebce89d20c668a").unwrap().id);
    assert_eq!(
        c.source(&one.id).unwrap()["printings"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(c.canonical_id("cn-7599fb689a0f76a2"), Some("card:sv5-62"));
    assert_ne!(
        c.canonical_id("cn-4f6bd6a305065228"),
        c.canonical_id("me6-78")
    );
    assert_ne!(
        c.canonical_id("cn-297fdf265acad143"),
        c.canonical_id("mep-59")
    );
    assert_eq!(c.exclusion("cn-297fdf265acad143"), None);
    assert_eq!(
        c.lookup("cn-c1a976cb977ff100")
            .unwrap()
            .stats()
            .resistance_amount,
        20
    );
    assert_eq!(
        c.lookup("cn-b11299cd91ac13c2").unwrap().stats().weakness,
        Some(cardlab::cards::Element::Fire)
    );
    assert_eq!(english().exclusion(&one.id), Some("outside_region"));
    let k = english().localized("cn-91c01398bb186f79").unwrap();
    assert_eq!(k["sources"]["en"][0]["subtypes"][1], "Tera");
    assert!(!english().lookup("sv8pt5-28").unwrap().stats().tera);
    assert!(k["identity"]["corrections"]["sv8pt5-28"]["source"].is_string());
}

#[test]
fn shared_collector_numbers_use_the_active_region_in_the_engine() {
    for (c, local, foreign, name) in [
        (english(), "en", "zh-CN", "Armarouge ex"),
        (chinese(), "zh-CN", "en", "索财灵"),
    ] {
        let key = format!("{local}:SVP-105");
        let other = format!("{foreign}:SVP-105");
        assert_eq!(c.lookup("SVP-105").unwrap().name, name);
        assert_eq!(c.canonical_id("SVP-105"), c.canonical_id(&key));
        assert_ne!(c.canonical_id("SVP-105"), c.canonical_id(&other));
        assert!(c.localized(&other).is_some());
        assert_eq!(c.exclusion(&other), Some("printing_outside_environment"));
        assert_eq!(c.deck_index("SVP-105"), c.deck_index(&key));
        assert!(c.normalize_deck(&Deck::from([(other, 1)])).is_err());
    }
}

#[test]
fn printing_eligibility_and_deck_aliases_do_not_leak_across_regions() {
    let c = chinese();
    assert_eq!(c.canonical_id("30thP-037"), c.canonical_id("30thC-012"));
    assert_eq!(
        c.exclusion("30thP-037"),
        Some("printing_outside_environment")
    );
    assert_eq!(
        c.exclusion("cn-d7d40fe93b039159"),
        Some("outside_environment")
    );
    assert_eq!(c.exclusion("mep-28"), Some("outside_environment"));
    assert!(c
        .normalize_deck(&Deck::from([("30thP-037".into(), 1)]))
        .is_err());
    assert_eq!(
        c.source("30thC-012").unwrap()["printings"],
        json!(["30thC-012", "30thC-107"])
    );
    assert_eq!(
        c.exclusion("en:sve-1"),
        Some("printing_outside_environment")
    );
    assert!(c.lookup("zh-CN:30thDC-LIG").is_some());
    for (region, c) in [("zh-CN", c), ("en", english())] {
        let report = c.coverage();
        assert!(report["eligible"].as_u64().unwrap() > 2000);
        assert_eq!(report["scope"]["region"], region);
        let missing = report["missing"].as_object().unwrap().len();
        assert_eq!(report["eligible"], missing + c.cards.len());
        assert_eq!(report["complete"], missing == 0);
        assert!(report["reasons"]["revision_mismatch"].is_null());
    }
}
#[test]
fn approved_reprints_respect_mark_date_bans_and_copy_limits() {
    let mut deck: Deck = serde_json::from_str(include_str!("../decks/en-fire.json")).unwrap();
    deck.insert("sv9-30".into(), 2);
    deck.insert("card:sv9-30".into(), 2);
    assert_eq!(english().normalize_deck(&deck).unwrap()["sv9-30"], 4);
    english().validate(&deck).unwrap();
    let mut env = Environment::default();
    env.limits.insert("card:sv9-30".into(), 3);
    env.banned_ids.insert("card:sv8pt5-28".into());
    let c = Catalog::standard("en", env).unwrap();
    assert!(c.validate(&deck).unwrap_err().contains("copy limit"));
    assert_eq!(c.exclusion("sv8pt5-28"), Some("outside_environment"));
    assert_eq!(
        c.localized("sv8pt5-28").unwrap()["printings"][0]["eligible"],
        false
    );
    let mut env = Environment::default();
    env.marks.insert("I".into());
    let c = Catalog::standard("en", env).unwrap();
    assert_eq!(c.source("svp-190").unwrap()["regulation_mark"], "I");
    assert_eq!(
        c.source("svp-190").unwrap()["printings"],
        json!(["svp-225"])
    );
    assert_eq!(
        c.exclusion("en:svp-190"),
        Some("printing_outside_environment")
    );
    assert!(c.lookup("sve-1").is_some());
}
#[test]
fn calendar_requires_evidence_for_earlier_dates() {
    let at = |date: &str| {
        Catalog::standard(
            "en",
            Environment {
                as_of: Some(date.to_owned()),
                ..Default::default()
            },
        )
    };
    for d in ["2026-02-29", "2026-12-15", "2024-04-5", "2026-13-01"] {
        assert!(at(d).is_err())
    }
    let early = at("2024-04-04").unwrap();
    assert_eq!(early.exclusion("sv5-26"), Some("outside_environment"));
    assert_eq!(
        early.exclusion("en:sve-10"),
        Some("printing_outside_environment")
    );
    assert!(early.lookup("sve-2").is_some());
    assert!(at("2024-04-05").unwrap().lookup("sv5-26").is_some());
}
#[test]
fn all_placements_are_accepted_and_both_regions_keep_previous_decks() {
    let before: Value =
        serde_json::from_str(include_str!("../data/baselines/pool-before-catalog.json")).unwrap();
    for (lang, c) in [("en", english()), ("zh-CN", chinese())] {
        for id in before["regions"][lang]["ids"].as_array().unwrap() {
            assert!(c.lookup(id.as_str().unwrap()).is_some(), "lost {lang} {id}");
        }
    }
    for rank in 1..=32 {
        let deck = std::fs::read_to_string(format!("decks/fuzhou/{rank:02}.json")).unwrap();
        chinese()
            .validate(&serde_json::from_str(&deck).unwrap())
            .unwrap();
    }
}

fn check_coverage(c: &Catalog, region: &str, total: usize, counts: [usize; 3]) {
    let report = c.coverage();
    assert_eq!(report["scope"]["mode"], "standard");
    assert_eq!(report["scope"]["region"], region);
    assert_eq!(report["missing"], json!({}));
    assert_eq!(report["eligible"], report["playable"]);
    assert_eq!(report["complete"], true);
    // Guard against accidentally reaching 100% by shrinking the snapshot.
    if report["scope"]["as_of"] == "2026-12-14" {
        assert_eq!(report["eligible"], total);
        for (category, count) in ["pokemon", "trainer", "energy"].into_iter().zip(counts) {
            assert_eq!(report["categories"][category]["playable"], count);
        }
    }
}

#[test]
fn current_chinese_catalog_has_no_unresolved_eligible_ids() {
    check_coverage(chinese(), "zh-CN", 2472, [2189, 261, 22]);
}

#[test]
fn current_english_catalog_has_no_unresolved_eligible_ids() {
    check_coverage(english(), "en", 2187, [1919, 243, 25]);
}

#[test]
fn every_same_name_rules_pair_shares_a_four_copy_limit() {
    use cardlab::cards::Kind;
    for c in [chinese(), english()] {
        let energy = c
            .cards
            .iter()
            .find(|x| matches!(x.kind, Kind::Energy(_)))
            .unwrap();
        let mut names = std::collections::BTreeMap::<_, Vec<_>>::new();
        for card in c
            .cards
            .iter()
            .filter(|x| !x.ace() && !matches!(x.kind, Kind::Energy(_)))
        {
            names.entry(&card.name).or_default().push(card);
        }
        let mut pairs = 0;
        for (name, group) in names.into_iter().filter(|(_, g)| g.len() > 1) {
            let basic = c
                .cards
                .iter()
                .find(|x| x.basic() && &x.name != name)
                .unwrap();
            for (i, a) in group.iter().enumerate() {
                for b in &group[i + 1..] {
                    let mut deck = Deck::from([
                        (a.id.clone(), 2),
                        (b.id.clone(), 2),
                        (basic.id.clone(), 1),
                        (energy.id.clone(), 55),
                    ]);
                    c.validate(&deck).unwrap();
                    deck.insert(b.id.clone(), 3);
                    deck.insert(energy.id.clone(), 54);
                    assert_eq!(
                        c.validate(&deck),
                        Err(format!("more than four copies of {name}"))
                    );
                    pairs += 1;
                }
            }
        }
        assert!(pairs > 0);
        eprintln!("{}: {pairs} pairs", c.scope()["region"]);
    }
}

#[test]
fn legendary_stadium_halves_have_distinct_identities_and_share_one_name_limit() {
    let c = english();
    for (a, b) in [
        ("me6-94", "me6-95"),
        ("me6-96", "me6-97"),
        ("me6-98", "me6-99"),
    ] {
        let left = c.lookup(a).unwrap();
        let right = c.lookup(b).unwrap();
        assert!(left.pairs_with(right));
        assert!(!right.pairs_with(left));
        assert_ne!(c.canonical_id(a), c.canonical_id(b));
        assert_eq!(c.lookup(&format!("en:{b}")).unwrap().id, b);
        let mut deck = Deck::from([
            ("sv5-44".to_owned(), 4),
            ("sve-1".to_owned(), 52),
            (a.to_owned(), 2),
            (b.to_owned(), 2),
        ]);
        c.validate(&deck).unwrap();
        deck.insert(a.to_owned(), 3);
        deck.insert("sve-1".to_owned(), 51);
        assert!(c.validate(&deck).unwrap_err().contains("more than four"));
    }
}

fn check_blockers(c: &Catalog, report: &str, expected: usize) {
    let mut ids = std::collections::HashSet::new();
    for row in report.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let id = fields[0];
        assert!(ids.insert(id));
        assert_eq!(c.canonical_id(id), Some(fields[1]));
        let card = c
            .lookup(id)
            .unwrap_or_else(|| panic!("{id}: {:?}", c.exclusion(id)));
        assert_eq!(card.name, fields[2]);
        assert_eq!(fields[7], "playable");
    }
    assert_eq!(ids.len(), expected);
}

#[test]
fn each_initial_chinese_blocker_resolves_to_the_same_identity() {
    check_blockers(
        chinese(),
        include_str!("../reports/cards/zh-CN-909.tsv"),
        909,
    );
}

#[test]
fn each_initial_english_blocker_resolves_to_the_same_identity() {
    check_blockers(english(), include_str!("../reports/cards/en-322.tsv"), 322);
}
