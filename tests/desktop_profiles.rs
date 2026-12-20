use cardlab::{
    client::{Battle, Computer},
    library::project_root,
    policy::Policy,
    Catalog,
};
use std::sync::Arc;

#[test]
fn complete_profiles_play_printed_cards_and_preserve_the_human_view() {
    let root = project_root();
    let env: cardlab::environment::Environment =
        serde_json::from_slice(&std::fs::read(root.join("configs/subway-20.json")).unwrap())
            .unwrap();
    let c = Catalog::standard("zh-CN", env)
        .unwrap()
        .with_printings()
        .unwrap();
    assert_eq!(c.coverage()["playable"], 2775);
    let lib = cardlab::client::decks::Library::desktop(&root, "zh-CN", &c).unwrap();
    let decks = [&lib.lineups[0], &lib.lineups[1]];
    let v27 = Arc::new(Computer::load(&root, &c, "v27").unwrap());
    let mut battle = Battle::new(&c, decks, [Some(Policy::Greedy); 2], 47123)
        .unwrap()
        .with_computer(0, v27.clone())
        .unwrap()
        .with_computer(1, v27.clone())
        .unwrap();
    let mut counts = [0, 0];
    while !battle.ended() && counts[0] + counts[1] < 12 {
        let seat = battle.actor();
        let before = battle.view();
        battle.search_task().unwrap()();
        assert_eq!(before, battle.view());
        battle.step(None).unwrap();
        counts[seat] += 1;
    }
    assert!(counts.iter().any(|&n| n > 0));
    eprintln!("decisions {counts:?}, outcome {}", battle.view()["outcome"]);
    let mut human = Battle::new(&c, decks, [None, Some(Policy::Greedy)], 42)
        .unwrap()
        .with_computer(1, v27)
        .unwrap();
    let mut searched = 0;
    for _ in 0..70 {
        if human.ended() {
            break;
        }
        if human.human_turn() {
            assert!(human.search_task().is_none());
            human.step(Some(0)).unwrap();
        } else {
            human.search_task().unwrap()();
            assert_eq!(human.view()["viewer"], 0);
            human.step(None).unwrap();
            searched += 1;
            if searched >= 6 {
                break;
            }
        }
    }
    assert!(searched > 0);
}
