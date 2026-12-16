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
