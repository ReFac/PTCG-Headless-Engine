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
        for policy in [Policy::Greedy, Policy::Random] {
            let mut battle = Battle::new(
                &c,
                [&lib.entries[0].deck, &lib.entries[1].deck],
                [Some(policy); 2],
                42,
            )
            .unwrap();
            for _ in 0..4 {
                battle.step(None).unwrap();
            }
        }
    }
}
