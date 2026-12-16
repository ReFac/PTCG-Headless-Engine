//! Authoritative two-seat matches. The server deals, validates actions, and
//! derives each peer's private stream independently. Clients never need a
//! seed, a deck order, an opponent's legal actions, or an omniscient snapshot.
use super::{
    battle::{action_line, routes, Display},
    cues, Cue, Frame, Route, Target,
};
use crate::{Catalog, Deck, Game};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PeerFrame {
    pub revision: usize,
    #[serde(with = "wire")]
    pub frame: Frame,
    pub routes: Vec<Route>,
    /// The last committed action as it was visible to this peer.
    pub line: Option<String>,
    /// The index of the preceding decision, only for the peer who chose it.
    pub selected: Option<usize>,
}

// A standalone Frame remains compatible with local serialized snapshots.
// Animations are part of the peer protocol only.
mod wire {
    use super::*;

    pub(super) fn serialize<S: serde::Serializer>(frame: &Frame, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Out<'a> {
            #[serde(flatten)]
            frame: &'a Frame,
            cues: &'a [Cue],
        }
        Out {
            frame,
            cues: frame.cues(),
        }
        .serialize(s)
    }

    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Frame, D::Error> {
        #[derive(Deserialize)]
        struct In {
            #[serde(flatten)]
            frame: Frame,
            cues: Vec<Cue>,
        }
        let In { mut frame, cues } = In::deserialize(d)?;
        frame.cues = cues;
        Ok(frame)
    }
}

#[derive(Default)]
struct Transition {
    selected: Option<usize>,
    line: Option<String>,
    cues: Vec<Cue>,
}

pub struct Duel<'a> {
    game: Game<'a>,
    revision: usize,
    last: [Transition; 2],
}

impl<'a> Duel<'a> {
    pub const STEP_LIMIT: u32 = 1024;

    pub fn new(catalog: &'a Catalog, decks: [&Deck; 2], seed: u64) -> Result<Self, String> {
        let mut game = Game::new(catalog, decks, seed, Self::STEP_LIMIT)?;
        game.enable_duel()?;
        Ok(Self {
            game,
            revision: 0,
            last: Default::default(),
        })
    }

    pub fn actor(&self) -> usize {
        self.game.actor()
    }

    pub fn revision(&self) -> usize {
        self.revision
    }

    pub fn ended(&self) -> bool {
        self.game.outcome().is_some()
    }

    /// Original seat numbering for offline demonstrations. Contains the
    /// acting player's hand. Never broadcast this to both peers.
    pub fn observation(&self) -> Value {
        json!(self.game.observe())
    }

    /// Use the authenticated transport seat. Only the server chooses it.
    /// Both clients play from the lower (0) side of the desktop table.
    pub fn frame(&self, seat: usize) -> PeerFrame {
        let last = &self.last[seat];
        // Derive the buttons, legal indices and drop targets from a single
        // observation. Do not even generate the opponent's available choices.
        let (mut view, labels, mut routes) = if seat == self.actor() && !self.ended() {
            let obs = self.game.observe();
            let c = self.game.catalog();
            (
                json!(obs),
                Display(c, &obs).labels(),
                routes::routes(c, &obs),
            )
        } else {
            (self.game.seat_view(seat), vec![], vec![])
        };
        // Policy features and pending-program internals use engine-specific
        // seat encodings. Send only the UI's observable decision surface.
        view.as_object_mut().unwrap().retain(|key, _| {
            matches!(
                key.as_str(),
                "actor"
                    | "first"
                    | "turn"
                    | "phase"
                    | "steps"
                    | "boards"
                    | "max_hp"
                    | "stadium"
                    | "stadium_partner"
                    | "hand"
                    | "coins"
                    | "actions"
                    | "visible_top"
                    | "inspected_hand"
                    | "searchable"
                    | "outcome"
                    | "terminated"
                    | "truncated"
                    | "reward"
            )
        });
        view["viewer"] = json!(0);
        let mut cues = last.cues.clone();
        if seat == 1 {
            mirror_view(&mut view);
            for route in &mut routes {
                mirror_target(&mut route.target);
            }
            for cue in &mut cues {
                if let Cue::Play { target, .. } = cue {
                    mirror_target(target);
                }
                let seat = match cue {
                    Cue::Play { seat, .. }
                    | Cue::Attack { seat }
                    | Cue::Damage { seat, .. }
                    | Cue::Knockout { seat, .. }
                    | Cue::Draw { seat, .. } => seat,
                };
                *seat ^= 1;
            }
        }
        PeerFrame {
            revision: self.revision,
            frame: Frame {
                view,
                labels,
                selected: None,
                cues,
            },
            routes,
            line: last.line.clone(),
            selected: last.selected,
        }
    }

    /// A resignation may come from either connected player. All commands,
    /// including resignations, must reference the exact current revision.
    pub fn apply(
        &mut self,
        seat: usize,
        revision: usize,
        choice: Option<usize>,
    ) -> Result<(), String> {
        if seat > 1 {
            return Err("无效的玩家位置".into());
        }
        if self.ended() {
            return Err("对局已经结束".into());
        }
        if revision != self.revision {
            return Err("对局已更新，请等待最新局面".into());
        }
        let mut next: [Transition; 2] = Default::default();
        if let Some(index) = choice {
            if seat != self.actor() {
                return Err("尚未轮到你行动".into());
            }
            let before = self.game.observe();
            let action = before.actions.get(index).ok_or("无效的动作编号")?;
            let c = self.game.catalog();
            let display = Display(c, &before);
            let mut texts = [display.describe(action), display.opponent_action(action)];
            texts.swap(0, seat);
            next[seat].selected = Some(index);
            for (viewer, step) in next.iter_mut().enumerate() {
                cues::declare(&mut step.cues, c, &before, action, viewer != seat);
            }
            let turn = before.turn;
            let prizes = before.boards.each_ref().map(|b| b.prize_count);
            let phase = before.phase;
            let mut resolved = vec![];
            cues::apply(&mut self.game, Some(index), phase, Some(&mut resolved))?;
            let after = self.game.observe();
            for (viewer, step) in next.iter_mut().enumerate() {
                step.cues.extend_from_slice(&resolved);
                let mut names = ["我方", "对手"];
                names.swap(0, viewer);
                step.line = Some(action_line(
                    &after,
                    turn,
                    prizes,
                    names,
                    seat,
                    &texts[viewer],
                ));
            }
        } else {
            self.game.concede_as(seat)?;
            for (viewer, step) in next.iter_mut().enumerate() {
                let who = if viewer == seat { "我方" } else { "对手" };
                step.line = Some(format!("第 {} 回合 · {who}认输", self.game.turn()));
            }
        }
        self.revision += 1;
        self.last = next;
        Ok(())
    }
}

fn mirror_view(v: &mut Value) {
    fn reverse(seat: &mut Value) {
        if let Some(i) = seat.as_u64() {
            *seat = json!(i ^ 1);
        }
    }
    for key in ["boards", "max_hp", "reward"] {
        v[key].as_array_mut().unwrap().swap(0, 1);
    }
    reverse(&mut v["actor"]);
    reverse(&mut v["first"]);
    if !v["outcome"].is_null() {
        reverse(&mut v["outcome"]["winner"]);
    }
    if let Some(stadium) = v["stadium"].as_array_mut() {
        reverse(&mut stadium[0]);
    }
}

fn mirror_target(target: &mut Target) {
    if let Target::Active(seat) | Target::Unit(seat, _) = target {
        *seat ^= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        client::{fixtures::fixture, History},
        policy::Policy,
    };
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    fn open(region: &str) -> Duel<'static> {
        let (catalog, decks) = fixture(region);
        Duel::new(catalog, decks, 37).unwrap()
    }

    #[test]
    fn only_authorized_current_decisions_advance_the_game() {
        let mut d = open("en");
        let a = d.actor();
        let before = d.observation();
        for (seat, rev, choice) in [
            (2, 0, None),
            (1 - a, 0, Some(0)),
            (a, 0, Some(usize::MAX)),
            (a, 1, Some(0)),
            (1 - a, 1, None),
        ] {
            assert!(d.apply(seat, rev, choice).is_err());
            assert_eq!(d.revision(), 0);
            assert_eq!(d.observation(), before);
            assert!(d.frame(a).line.is_none());
        }
        d.apply(a, 0, Some(0)).unwrap();
        let dealt = d.observation();
        assert!(d.apply(a, 0, Some(0)).is_err());
        assert_eq!(d.observation(), dealt);
        let winner = d.actor();
        d.apply(1 - winner, 1, None).unwrap();
        assert_eq!(d.revision(), 2);
        assert!(d.ended());
        assert!(d.apply(winner, 2, None).is_err());
        for seat in [0, 1] {
            let p = d.frame(seat);
            let v = &p.frame.view;
            assert_eq!(v["outcome"]["winner"], winner ^ seat);
            assert_eq!(v["reward"][0], if seat == winner { 1 } else { -1 });
            assert!(p.routes.is_empty() && p.frame.labels.is_empty());
            assert!(p.selected.is_none());
            assert!(p.line.unwrap().contains(if seat == winner {
                "对手认输"
            } else {
                "我方认输"
            }));
        }
    }

    #[test]
    fn private_setup_and_animation_survive_wire_and_review() {
        let mut d = open("zh-CN");
        let mut histories = [0, 1].map(|seat| History::open(d.frame(seat)));
        d.apply(d.actor(), 0, Some(0)).unwrap();
        let a = d.actor();
        let other = 1 - a;
        for seat in [0, 1] {
            let p = d.frame(seat);
            assert_eq!(p.frame.cues().len(), 2);
            assert!(json!(&p.frame).get("cues").is_none());
            let msg = serde_json::to_vec(&p).unwrap();
            let received: PeerFrame = serde_json::from_slice(&msg).unwrap();
            assert_eq!(received.frame.cues(), p.frame.cues());
            histories[seat].push(received).unwrap();
            assert!(histories[seat].push(p).is_err());
            assert_eq!(histories[seat].cursor(), 1);
        }
        let route = histories[a].routes()[0];
        assert_eq!(route.target, Target::Active(0));
        histories[other].seek(0);
        d.apply(a, 1, Some(route.action)).unwrap();
        let us = d.frame(a);
        assert!(matches!(
            us.frame.cues(),
            [Cue::Play {
                seat: 0,
                hand: Some(_),
                target: Target::Active(0),
                ..
            }]
        ));
        histories[a].push(us).unwrap();
        assert_eq!(
            histories[a].previous_frame().unwrap().selected,
            Some(route.action)
        );
        let them = d.frame(other);
        assert_eq!(them.line.as_deref(), Some("准备 · 对手 · 进行开局准备"));
        assert!(them.frame.cues().is_empty());
        assert_eq!(them.frame.view["boards"][1]["field"], json!([]));
        assert_eq!(them.frame.view["boards"][1]["hand_count"], 7);
        histories[other].push(them).unwrap();
        assert_eq!(histories[other].cursor(), 0);
        assert_eq!(histories[other].latest(), 2);
        histories[other].seek(1);
        assert_eq!(histories[other].frame().selected, None);
        assert!(histories[other].routes().is_empty());
    }

    #[test]
    fn both_private_streams_follow_the_same_authoritative_match() {
        for region in ["zh-CN", "en"] {
            let mut d = open(region);
            let (catalog, decks) = fixture(region);
            let mut rng = ChaCha8Rng::seed_from_u64(42);
            let mut replay = open(region);
            let mut turns = [0, 0];
            while !d.ended() {
                let a = d.actor();
                turns[a] += 1;
                let rev = d.revision();
                let actor = d.frame(a);
                let observer = d.frame(1 - a);
                let raw = d.observation();
                assert_eq!(actor.frame.view["actor"], 0);
                assert_eq!(observer.frame.view["actor"], 1);
                assert_eq!(actor.frame.view["hand"], raw["hand"]);
                assert_eq!(actor.frame.view["boards"][0], raw["boards"][a]);
                assert_eq!(actor.frame.view["max_hp"][1], raw["max_hp"][1 - a]);
                let n = raw["actions"].as_array().unwrap().len();
                assert_eq!(actor.frame.labels.len(), n);
                assert!(actor.routes.iter().all(|r| r.action < n));
                assert!(observer.frame.labels.is_empty() && observer.routes.is_empty());
                for key in ["actions", "visible_top", "searchable", "inspected_hand"] {
                    assert_eq!(observer.frame.view[key], json!([]));
                }
                for key in [
                    "drawn_this_turn",
                    "pending",
                    "attack_info",
                    "deck",
                    "prizes",
                    "seed",
                ] {
                    assert!(observer.frame.view.get(key).is_none());
                }
                let choice = Policy::Greedy.choose(catalog, &d.game.observe(), &mut rng);
                d.apply(a, rev, Some(choice)).unwrap();
                d.game.audit(decks).unwrap();
                replay.apply(a, rev, Some(choice)).unwrap();
                assert_eq!(d.observation(), replay.observation());
                assert_eq!(d.frame(a).selected, Some(choice));
                let waiting = d.frame(1 - a);
                assert_eq!(waiting.selected, None);
                for event in waiting.frame.cues() {
                    if let Cue::Play { seat, hand, .. } = event {
                        assert_eq!((*seat, *hand), (1, None));
                    }
                }
            }
            assert!(turns.into_iter().all(|n| n > 1));
            assert!(d.revision() <= Duel::STEP_LIMIT as usize);
            assert_eq!(d.observation()["truncated"], false);
        }
    }
}
