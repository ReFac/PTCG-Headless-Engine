use super::*;
use serde_json::json;

#[test]
fn deal_staggers_faces_and_backs_and_replays_without_new_decisions() {
    let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
    let game = Battle::new(
        lib.c,
        lib.lineups.each_ref(),
        [Some("greedy".parse().unwrap()); 2],
        42,
    )
    .unwrap();
    let mut s = Session::open(game, 42);
    s.step(None, true).unwrap();
    let seat = num(&s.frame().view["viewer"]);
    let dealt = s.frame().view.clone();
    assert_eq!(s.hand_opacity(seat, 0), 0.);
    assert_eq!(s.settled_backs(1 - seat, 7), 0);
    s.motion.as_mut().unwrap().time = DRAW;
    assert_eq!(s.hand_opacity(seat, 0), 1.);
    assert_eq!(s.hand_opacity(seat, 6), 0.);
    assert_eq!(s.settled_backs(1 - seat, 7), 1);
    s.stop_motion();
    assert_eq!(s.hand_opacity(seat, 6), 1.);
    assert_eq!(s.settled_backs(1 - seat, 7), 7);
    s.seek(0);
    s.step(None, true).unwrap();
    assert_eq!(s.hand_opacity(seat, 0), 0.);
    s.seek(0);
    s.step(None, false).unwrap();
    assert!(s.motion.is_none());
    assert_eq!(s.frame().view, dealt);
    assert_eq!(s.latest(), 1);
}

#[test]
fn a_hit_reaches_the_old_slot_before_the_survivor_reacts_and_both_knockouts_begin() {
    let old = json!({"boards":[{},{}]});
    let new = json!({"boards":[{},{"needs_promotion":true}]});
    let events = [
        Cue::Attack { seat: 0 },
        Cue::Damage {
            seat: 1,
            slot: 2,
            after_slot: 0,
            amount: 30,
        },
        Cue::Knockout {
            seat: 1,
            slot: 0,
            card: 100,
            amount: 80,
        },
        Cue::Knockout {
            seat: 1,
            slot: 1,
            card: 100,
            amount: 0,
        },
    ];
    for (i, (_, ms)) in RATES.iter().enumerate() {
        let mut clip = Motion::plan(&old, &new, &events, i).unwrap();
        assert!(clip.duration < Duration::from_millis(*ms));
        assert!(matches!(
            clip.beats[0].effect,
            Effect::Strike {
                to: Zone::Active(1),
                ..
            }
        ));
        assert!(clip.sample().skip(1).all(|(_, t)| t < 0.));
        clip.time = HIT;
        assert!(clip.sample().skip(1).all(|(_, t)| t == 0.));
        assert!(matches!(
            clip.beats[1].effect,
            Effect::Damage {
                from: Zone::Bench(1, 1),
                at: Zone::Bench(1, 0),
                amount: 30
            }
        ));
        assert!(matches!(
            clip.beats[2].effect,
            Effect::Knockout {
                at: Zone::Active(1),
                amount: 80,
                ..
            }
        ));
        assert!(matches!(
            clip.beats[3].effect,
            Effect::Knockout {
                at: Zone::Bench(1, 0),
                ..
            }
        ));
        clip.time = clip.span + 0.1;
        assert_eq!(clip.sample().count(), 0);
    }
}

#[test]
fn evolution_masks_the_new_card_but_attachment_keeps_its_holder_visible() {
    let v = json!({"boards": [{"field":[{"stack":[1, 2]}]},{}]});
    for (card, expected) in [(2, true), (3, false)] {
        let events = [Cue::Play {
            seat: 0,
            hand: None,
            card,
            target: Target::Unit(0, 0),
        }];
        let clip = Motion::plan(&v, &v, &events, 1).unwrap();
        let Effect::Play {
            to, replaces, hand, ..
        } = clip.beats[0].effect
        else {
            panic!()
        };
        assert_eq!(to, Zone::Active(0));
        assert_eq!(replaces, expected);
        assert_eq!(hand, usize::MAX);
    }
    assert!(Motion::plan(&v, &v, &[], 1).is_none());
}

#[test]
fn both_halves_of_a_stadium_fly_to_distinct_slots() {
    let v = json!({"boards": [{},{}], "stadium":[1,4], "stadium_partner":5});
    let cues = [4, 5].map(|card| Cue::Play {
        seat: 1,
        hand: None,
        card,
        target: Target::Stadium,
    });
    let clip = Motion::plan(&v, &v, &cues, 1).unwrap();
    let m = playmat::Layout::fit(1416., 782., true);
    let spot = |b: &Beat| {
        let Effect::Play { to, .. } = b.effect else {
            panic!()
        };
        m.anchor(&v, to)
    };
    let (a, b) = (spot(&clip.beats[0]), spot(&clip.beats[1]));
    assert!((b.x - a.x - a.w - 3.).abs() < 0.01);
    assert!(clip.beats[1].start > clip.beats[0].start);
}

#[test]
fn dragging_a_trainer_skips_only_the_flight() {
    let view = json!({"viewer": 0, "hand": [9, 10]});
    let events = [
        Cue::Play {
            seat: 0,
            hand: Some(1),
            card: 7,
            target: Target::Play,
        },
        Cue::Draw { seat: 0, count: 2 },
    ];
    let mut clip = Motion::plan(&view, &view, &events, 1).unwrap();
    assert_eq!(clip.beats[0].start, 0.);
    clip.land_drop();
    assert_eq!(clip.beats[0].start, -PLAY);
    assert_eq!(clip.beats[1].start, 0.);
    assert!(clip.beats[2].start > 0.);
    assert_eq!(clip.span, clip.beats[2].start + DRAW);
}

#[test]
fn simultaneous_prizes_launch_from_both_rails_without_hidden_faces() {
    let before = json!({"turn":3,"boards":[{"prize_count":6},{"prize_count":4}]});
    let after = json!({"turn":4,"viewer":0,"hand":[1,3,7,10],"boards":[{"prize_count":4},{"prize_count":3}],"coins":[true,false]});
    let cues = [Cue::Draw { seat: 0, count: 1 }];
    let clip = Motion::plan(&before, &after, &cues, 1).unwrap();
    let awards: Vec<_> = clip
        .beats
        .iter()
        .filter_map(|b| match b.effect {
            Effect::Prize { seat, source, slot } => Some((seat, source, slot)),
            _ => None,
        })
        .collect();
    assert_eq!(awards, [(0, 4, 1), (0, 5, 2), (1, 3, usize::MAX)]);
    assert!(clip.beats.iter().any(|b| matches!(b.effect, Effect::Toss)));
    let mut layout = playmat::Layout::fit(1280., 700., true);
    let original = layout.anchor(&before, Zone::Prize(0, 0));
    layout.bottom = 1;
    let mirror = layout.anchor(&before, Zone::Prize(1, 0));
    assert_eq!((original.x, original.y), (mirror.x, mirror.y));
    assert!(layout.anchor(&before, Zone::Prize(0, 0)).x > layout.board_width() * 0.5);
}

#[test]
fn spectator_can_revisit_each_hand_and_does_not_change_ai_choices() {
    let lib = open_library(&cardlab::library::project_root(), "en").unwrap();
    let battle = || {
        Battle::new(
            lib.c,
            lib.lineups.each_ref(),
            [Some("greedy".parse().unwrap()); 2],
            42,
        )
        .unwrap()
    };
    let mut s = Session::open(battle(), 42);
    let mut reference = Timeline::open(battle());
    let mut hands = vec![];
    for _ in 0..12 {
        s.step(None, false).unwrap();
        reference.step(None).unwrap();
        let actor = num(&reference.frame().view["actor"]);
        let mut pair = vec![];
        for seat in 0..2 {
            s.set_viewer(Some(seat));
            let f = s.frame();
            assert_eq!(num(&f.view["viewer"]), seat);
            assert_eq!(
                list(&f.view["hand"]).len(),
                num(&f.view["boards"][seat]["hand_count"])
            );
            if seat != actor {
                assert!(f.labels.is_empty() && list(&f.view["actions"]).is_empty());
                assert!(f.view["pending"].is_null());
            }
            pair.push(f.view["hand"].clone());
        }
        hands.push(pair);
        s.set_viewer(None);
        assert_eq!(s.frame().view, reference.frame().view);
        assert_eq!(s.log(), reference.battle().log());
    }
    for (i, pair) in hands.iter().enumerate().rev() {
        s.seek(i + 1);
        for (seat, expected) in pair.iter().enumerate() {
            s.set_viewer(Some(seat));
            assert_eq!(&s.frame().view["hand"], expected);
            assert_eq!(s.latest(), 12);
        }
    }
}

#[test]
fn opening_call_changes_only_order_choice_and_players_cannot_inspect_bots() {
    let lib = open_library(&cardlab::library::project_root(), "en").unwrap();
    let new = |heads| {
        Battle::new(
            lib.c,
            lib.lineups.each_ref(),
            [None, Some("greedy".parse().unwrap())],
            42,
        )
        .unwrap()
        .with_opening_call(heads)
        .unwrap()
    };
    let a = new(true);
    let b = new(false);
    assert_eq!(a.actor(), 1 - b.actor());
    let game = Timeline::spectate(a);
    assert!(game.view_at(0, Some(1)).is_none());
    assert_eq!(num(&game.frame().view["viewer"]), 0);
}
