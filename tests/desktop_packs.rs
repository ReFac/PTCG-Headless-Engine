use cardlab::{
    client::{decks::Library, Battle},
    library::project_root,
    policy::Policy,
    Catalog,
};

#[test]
fn desktop_printed_starters_and_top32() {
    let root = project_root();
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default())
            .unwrap()
            .with_printings()
            .unwrap();
        let lib = Library::desktop(&root, region, &c).unwrap();
        assert_eq!(lib.tournament_pool().count(), 32);
        assert_eq!(
            lib.entries
                .iter()
                .filter(
                    |e| !e.custom && (e.name.starts_with("新手") || e.name.starts_with("Starter"))
                )
                .count(),
            if region == "en" { 2 } else { 4 }
        );
        let mut battle = Battle::new(
            &c,
            [&lib.entries[0].deck, &lib.entries[1].deck],
            [Some(Policy::Greedy); 2],
            42,
        )
        .unwrap();
        for _ in 0..4 {
            battle.step(None).unwrap();
        }
    }
    let env: cardlab::environment::Environment =
        serde_json::from_slice(&std::fs::read(root.join("configs/subway-20.json")).unwrap())
            .unwrap();
    let c = Catalog::standard("zh-CN", env)
        .unwrap()
        .with_printings()
        .unwrap();
    let lib = Library::desktop(&root, "zh-CN", &c).unwrap();
    let subway_count = lib
        .entries
        .iter()
        .filter(|e| !e.custom && !matches!(e.group.as_str(), "新手预组" | "示例卡组" | "福州赛事"))
        .count();
    assert_eq!(subway_count, 125);
    assert_eq!(lib.tournament_pool().count(), 125);
    assert!(lib.is_default_group("新手预组"));
    assert!(lib.is_default_group("福州赛事"));
    assert!(lib.is_default_group("未分组"));
}

#[test]
fn custom_deck_groups_persist_across_reloads() {
    let root = project_root();
    let dir = std::env::temp_dir().join(format!("ptcg-groups-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(dir.join("decks")).unwrap();
    for file in ["zh-CN-fire.json", "zh-CN-water.json"] {
        std::fs::copy(root.join("decks").join(file), dir.join("decks").join(file)).unwrap();
    }
    let c = Catalog::standard("zh-CN", Default::default())
        .unwrap()
        .with_printings()
        .unwrap();
    let mut lib = Library::open(&dir, "zh-CN", &c).unwrap();
    let deck = lib.entries[0].deck.clone();
    let idx = lib.save(&dir, "测试分组卡组", &deck, false).unwrap();
    assert_eq!(lib.entries[idx].group, "未分组");
    assert_eq!(lib.create_group(&dir, "常用").unwrap(), "常用");
    assert!(lib.create_group(&dir, "新手预组").is_err());
    assert!(lib.create_group(&dir, "福州赛事").is_err());
    assert!(lib.delete_group(&dir, "新手预组").is_err());
    assert!(lib.delete_group(&dir, "未分组").is_err());
    assert_eq!(
        lib.set_deck_group(&dir, "测试分组卡组", "比赛").unwrap(),
        "比赛"
    );
    assert!(lib.set_deck_group(&dir, "测试分组卡组", "新手预组").is_err());
    assert!(lib.set_deck_group(&dir, "火系示例", "不允许").is_err());
    let reloaded = Library::open(&dir, "zh-CN", &c).unwrap();
    assert!(reloaded.custom_groups.contains(&"常用".to_owned()));
    assert!(reloaded.custom_groups.contains(&"比赛".to_owned()));
    let found = reloaded
        .entries
        .iter()
        .find(|e| e.custom && e.name == "测试分组卡组")
        .unwrap();
    assert_eq!(found.group, "比赛");
    let mut mut_reloaded = reloaded;
    assert_eq!(mut_reloaded.delete_group(&dir, "比赛").unwrap(), 1);
    let after_del = Library::open(&dir, "zh-CN", &c).unwrap();
    assert!(!after_del.custom_groups.contains(&"比赛".to_owned()));
    assert!(after_del.custom_groups.contains(&"常用".to_owned()));
    assert_eq!(
        after_del
            .entries
            .iter()
            .find(|e| e.custom && e.name == "测试分组卡组")
            .unwrap()
            .group,
        "未分组"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ptcgl_text_deck_import_parses_user_example() {
    let sample = r#"
Pokémon: 23
4 Dreepy ASC 158
4 Drakloak ASC 159
3 Dragapult ex ASC 160
1 Dusknoir PRE 37
2 Duskull PRE 35
2 Dusclops SFA 19
2 Budew ASC 16
1 Bloodmoon Ursaluna ex TWM 141
1 Fezandipiti ex SFA 38
1 Latias ex SSP 76
1 Munkidori ASC 99
1 Hawlucha SVI 118
Trainer: 30
4 Lillie's Determination ASC 192
4 Iono PAF 80
3 Boss's Orders RCL 154
1 Hilda WHT 84
4 Buddy-Buddy Poffin ASC 184
4 Poké Pad 30C 126
3 Counter Catcher CIN 91
3 Ultra Ball SLG 68
2 Night Stretcher ASC 196
2 Jamming Tower TWM 153
Energy: 7
3 Luminous Energy PAL 191
2 Psychic Energy SVE 5
1 Fire Energy SVE 2
1 Neo Upper Energy TEF 162
"#;
    let c = Catalog::standard("en", Default::default())
        .unwrap()
        .with_printings()
        .unwrap();
    let idx = cardlab::client::decks::CardIndex::new(&c);
    let parsed = cardlab::client::decks::parse_deck_text(&c, &idx, sample);
    eprintln!(
        "EN parsed total={} missing={:?} warnings={:?}",
        parsed.total, parsed.missing, parsed.warnings
    );
    assert!(parsed.total >= 50, "expected most cards resolved in EN: {:?}", parsed.missing);

    let root = project_root();
    let env: cardlab::environment::Environment =
        serde_json::from_slice(&std::fs::read(root.join("configs/subway-20.json")).unwrap())
            .unwrap();
    let c20 = Catalog::standard("zh-CN", env)
        .unwrap()
        .with_printings()
        .unwrap();
    let idx20 = cardlab::client::decks::CardIndex::new(&c20);
    let parsed20 = cardlab::client::decks::parse_deck_text(&c20, &idx20, sample);
    eprintln!(
        "CN20 parsed total={} missing={:?} warnings={:?}",
        parsed20.total, parsed20.missing, parsed20.warnings
    );
    assert!(parsed20.total >= 50, "expected most cards resolved in CN 20.0: {:?}", parsed20.missing);
}
