//! The desktop and replay inspector use the same private action labels.
use cardlab::{
    client::{decks, Battle, Source, Target, Timeline},
    policy::Policy,
    Catalog,
};
use std::path::Path;

fn deal<'a>(lib: &decks::Library<'a>, seed: u64, moves: &[usize]) -> Timeline<'a> {
    let battle = Battle::new(
        lib.c,
        lib.lineups.each_ref(),
        [None, Some(Policy::Greedy)],
        seed,
    )
    .unwrap();
    let mut table = Timeline::open(battle);
    let mut choices = moves.iter();
    while !table.battle().ended() {
        let choice = if table.battle().human_turn() {
            let Some(&i) = choices.next() else { break };
            Some(i)
        } else {
            None
        };
        table.step(choice).unwrap();
    }
    assert!(table.battle().human_turn());
    table
}

#[test]
fn trainer_choices_identify_the_print_in_the_hand_log_and_replay() {
    let c = Catalog::standard("en", Default::default())
        .unwrap()
        .with_printings()
        .unwrap();
    let mut lib = decks::Library::open(Path::new(env!("CARGO_MANIFEST_DIR")), "en", &c).unwrap();
    // The recorded hand slots below are from the fire/water fixture.
    lib.choose(0, 0).unwrap();
    lib.choose(1, 1).unwrap();
    let original = c.deck_index("en:ASC-198").unwrap();
    let other = c.deck_index("en:30C-126").unwrap();
    decks::replace_print(&c, &mut lib.lineups[0], original, other, 1).unwrap();
    let mut table = deal(&lib, 2, &[0, 0, 0]);
    let cursor = table.cursor();
    let action = |slot| {
        let routes = table
            .choices(cursor, Source::Hand(slot), Target::Play)
            .collect::<Vec<_>>();
        assert_eq!(routes.len(), 1);
        routes[0]
    };
    let chosen = action(2);
    assert_eq!(table.frame().labels[chosen], "使用 Poké Pad [30C-126]");
    assert_eq!(table.frame().labels[action(4)], "使用 Poké Pad [ASC-198]");
    table.step(Some(chosen)).unwrap();
    assert!(table
        .battle()
        .log()
        .last()
        .unwrap()
        .ends_with("使用 Poké Pad [30C-126]"));
    let stop = table
        .frame()
        .labels
        .iter()
        .position(|s| s == "结束检索")
        .unwrap();
    table.step(Some(stop)).unwrap();
    // With just one printing left, keep the normal short label.
    assert!(table.frame().labels.iter().any(|s| s == "使用 Poké Pad"));
    table.seek(cursor);
    assert_eq!(table.frame().selected, Some(chosen));
    assert_eq!(table.frame().labels[chosen], "使用 Poké Pad [30C-126]");
}

#[test]
fn motor_discard_labels_match_the_individual_hand_slots() {
    let c = Catalog::standard("zh-CN", Default::default())
        .unwrap()
        .with_printings()
        .unwrap();
    let mut lib = decks::Library::open(Path::new(env!("CARGO_MANIFEST_DIR")), "zh-CN", &c).unwrap();
    lib.choose(0, 7).unwrap();
    lib.choose(1, 14).unwrap();
    // Play through the opening until Revavroom can discard either Metal Energy.
    let table = deal(&lib, 9, &[0, 0, 0, 0, 0, 2, 2, 9, 3, 4]);
    for slot in [1, 3] {
        let mut actions = table.choices(table.cursor(), Source::Hand(slot), Target::Discard);
        let label = &table.frame().labels[actions.next().unwrap()];
        assert!(actions.next().is_none());
        assert!(
            label.ends_with(&format!("弃置 基本钢能量 · 手牌第 {} 张", slot + 1)),
            "{label}"
        );
    }
}
