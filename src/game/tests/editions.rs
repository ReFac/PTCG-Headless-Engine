//! A physical printing changes display and card movement, not effect eligibility.
use super::{resolve as pick, *};

fn pool() -> &'static Catalog {
    static POOL: OnceLock<Catalog> = OnceLock::new();
    POOL.get_or_init(|| {
        Catalog::standard("zh-CN", Default::default())
            .unwrap()
            .with_printings()
            .unwrap()
    })
}

fn print(key: &str) -> Id {
    pool().deck_index(key).unwrap()
}

fn main_phase() -> Game<'static> {
    active_game(pool(), &zh_fire(), 77, [print("zh-CN:CSV8C-038"); 2])
}

#[test]
fn gnawing_curse_counts_each_eligible_gengar_ex_across_prints() {
    let mut g = main_phase();
    let [first, alt, other] = ["SVP-214", "SVP-421", "30thC-076"].map(print);
    assert_eq!(pool().versions(first), pool().versions(alt));
    assert_eq!(pool().cards[first].name, pool().cards[other].name);
    g.seats[0].hand = vec![print("CSVH4pC-WAT")];
    for (i, card) in [other, first, alt].into_iter().enumerate() {
        g.seats[1].field.push(Unit::new(card, 0));
        let mut run = g.clone();
        choose(&mut run, |a| matches!(a, Action::Attach { slot: 0, .. }));
        assert_eq!(run.seats[0].field[0].damage, 20 * i as u16);
    }
}

#[test]
fn love_ball_checks_the_full_name_but_keeps_the_selected_print_and_ability() {
    let mut g = main_phase();
    let [first, alternate, other, plain] =
        ["CSV9C-054", "CSV9C-221", "CSVSC-018", "30thC-042"].map(print);
    g.seats[1].field[0] = Unit::new(first, 0);
    g.seats[0].deck = vec![plain, alternate, other];
    g.seats[0].hand = vec![print("CSV7C-182")];
    choose(&mut g, |a| matches!(a, Action::Play { .. }));
    let actions = g.legal();
    assert!(!actions.contains(&Action::Resolve {
        slot: 0,
        index: plain
    }));
    for target in [alternate, other] {
        let mut selected = g.clone();
        pick(&mut selected, 0, target);
        assert_eq!(selected.seats[0].hand, [target]);
        assert_eq!(selected.seats[0].public_picks, [target]);
        choose(&mut selected, |a| *a == Action::Place { hand: 0 });
        assert_eq!(selected.seats[0].field[1].top(), target);
        assert_eq!(
            selected.power(0, 1),
            (target == alternate).then_some(Power::Link(Link::Sturdy))
        );
    }
}

#[test]
fn paldean_student_counts_other_prints_in_own_discard_only() {
    let mut g = main_phase();
    let torkoal = print("zh-CN:CSVH4eC-005");
    g.seats[0].deck = vec![torkoal; 4];
    g.seats[0].hand.push(print("zh-CN:CSV5C-124"));
    g.seats[0].discard = vec![print("zh-CN:CSV5C-125"), print("zh-CN:SVP-209")];
    g.seats[1].discard.push(print("zh-CN:SVP-210"));

    choose(&mut g, |a| matches!(a, Action::Play { .. }));
    for _ in 0..3 {
        pick(&mut g, 0, torkoal);
    }
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].hand, [torkoal; 3]);
    assert_eq!(g.seats[0].deck, [torkoal]);
}

#[test]
fn shivery_chill_and_rising_sun_take_two_prints_and_keep_the_target_slot() {
    for (holder, slot, energy) in [
        ("zh-CN:SVP-064", 0, ["zh-CN:CSVH4pC-WAT", "zh-CN:CSVSC-WAT"]),
        (
            "zh-CN:30thC-084",
            1,
            ["zh-CN:CSVH4pC-MET", "zh-CN:CSVSC-MET"],
        ),
    ] {
        let mut g = main_phase();
        let [a, b] = energy.map(print);
        g.seats[0].field.insert(slot, Unit::new(print(holder), 0));
        g.seats[0].deck = vec![a, b, a];
        choose(
            &mut g,
            |action| matches!(action, Action::Power {slot: i, ..} if *i == slot),
        );
        pick(&mut g, 1, a);
        assert_eq!(g.phase, Phase::Resolve);
        let mut stop = g.clone();
        skip(&mut stop);
        assert_eq!(stop.phase, Phase::Main);
        assert_eq!(stop.seats[0].deck.len(), 2);
        pick(&mut g, 1, b);
        assert_eq!(g.phase, Phase::Main);
        assert_eq!(g.seats[0].deck, [a]);
        if slot == 0 {
            assert_eq!(g.seats[0].hand, [a, b]);
        } else {
            assert_eq!(g.seats[0].field[slot].energy, [a, b]);
        }
    }
}

#[test]
fn flock_can_search_for_three_different_flamigo_cards() {
    let mut g = main_phase();
    let targets = ["zh-CN:CSV2C-136", "zh-CN:CSV3C-114", "zh-CN:CSV5C-074"].map(print);
    g.seats[0].hand.push(print("zh-CN:CSV2C-109"));
    g.seats[0].deck = targets.to_vec();
    choose(&mut g, |a| *a == Action::Place { hand: 0 });
    pick(&mut g, 0, 0);
    for target in targets {
        pick(&mut g, 1, target);
    }
    assert_eq!(g.phase, Phase::Main);
    assert_eq!(g.seats[0].hand, targets);
}
