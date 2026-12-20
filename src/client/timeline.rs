//! Each frame contains only the observation available to its viewer.
use super::{Battle, Cue, PeerFrame, Route, Source, Target};
use serde_json::Value;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Frame {
    pub view: Value,
    pub labels: Vec<String>,
    pub selected: Option<usize>,
    #[serde(skip)]
    pub(super) cues: Vec<Cue>,
}

impl Frame {
    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }
}

/// A read-only review cursor over observed frames. Only the live frame
/// supplies drop destinations. Network updates never move a paused cursor.
pub struct History {
    routes: Vec<Route>,
    frames: Vec<Frame>,
    cursor: usize,
    // Each player may select several prize positions before the simultaneous
    // award. These *local* masks never enter the wire format or a bot input.
    pending_prizes: [u16; 2],
    claims: Vec<[u16; 2]>,
}

impl History {
    pub fn open(initial: PeerFrame) -> Self {
        Self::new(initial.frame, initial.routes)
    }

    fn new(frame: Frame, routes: Vec<Route>) -> Self {
        Self {
            routes,
            frames: vec![frame],
            cursor: 0,
            pending_prizes: [0; 2],
            claims: vec![[0; 2]],
        }
    }

    pub fn push(&mut self, next: PeerFrame) -> Result<(), String> {
        if next.revision != self.frames.len() {
            return Err("对战记录序号不连续".into());
        }
        if next.frame.selected.is_some()
            || next
                .selected
                .is_some_and(|i| i >= self.frames[self.latest()].labels.len())
        {
            return Err("历史操作与当前玩家的选项不符".into());
        }
        self.append(next.selected, next.frame, next.routes);
        Ok(())
    }

    fn append(&mut self, selected: Option<usize>, frame: Frame, routes: Vec<Route>) {
        if self.live() {
            self.cursor += 1;
        }
        let before = &self.frames.last().unwrap().view;
        let actor = num(&before["actor"]);
        if let Some(i) = selected {
            let slot = self
                .routes
                .iter()
                .find_map(|r| match r.source {
                    Source::Prize(slot) if r.action == i => Some(slot),
                    _ => None,
                })
                .or_else(|| {
                    before["pending"].get("Claim")?;
                    before["actions"][i]["index"].as_u64().map(|n| n as usize)
                });
            if let Some(slot) = slot.filter(|&j| j < 16 && actor < 2) {
                self.pending_prizes[actor] |= 1 << slot;
            }
        }
        let taken = std::array::from_fn(|seat| {
            if num(&before["boards"][seat]["prize_count"])
                > num(&frame.view["boards"][seat]["prize_count"])
            {
                std::mem::take(&mut self.pending_prizes[seat])
            } else {
                0
            }
        });
        self.claims.push(taken);
        self.frames.last_mut().unwrap().selected = selected;
        self.frames.push(frame);
        self.routes = routes;
    }
    /// Snapshot a committed transition without disturbing a review cursor.
    /// The next choice belongs to the following transition, never this one.
    pub fn packet_at(&self, revision: usize, line: Option<String>) -> Option<PeerFrame> {
        let mut frame = self.frames.get(revision)?.clone();
        frame.selected = None;
        Some(PeerFrame {
            revision,
            frame,
            line,
            selected: revision
                .checked_sub(1)
                .and_then(|i| self.frames[i].selected),
            routes: if revision == self.latest() {
                self.routes.clone()
            } else {
                vec![]
            },
        })
    }
    pub fn claimed_slots(&self) -> [u16; 2] {
        self.claims[self.cursor]
    }
    pub fn live(&self) -> bool {
        self.cursor == self.latest()
    }
    pub fn cursor(&self) -> usize {
        self.cursor
    }
    pub fn latest(&self) -> usize {
        self.frames.len() - 1
    }
    pub fn seek(&mut self, index: usize) {
        self.cursor = index.min(self.latest());
    }
    pub fn frame(&self) -> &Frame {
        &self.frames[self.cursor]
    }
    pub fn previous_frame(&self) -> Option<&Frame> {
        self.cursor.checked_sub(1).map(|i| &self.frames[i])
    }
    /// Events for the current frame, also available when reviewing a match.
    pub fn cues(&self) -> &[Cue] {
        &self.frame().cues
    }
    pub fn routes(&self) -> &[Route] {
        if self.live() {
            &self.routes
        } else {
            &[]
        }
    }

    pub fn can_drag(&self, source: Source) -> bool {
        self.routes().iter().any(|r| r.source == source)
    }
    pub fn choices(
        &self,
        frame: usize,
        source: Source,
        target: Target,
    ) -> impl Iterator<Item = usize> + '_ {
        self.routes().iter().filter_map(move |r| {
            (frame == self.cursor && r.source == source && r.target == target).then_some(r.action)
        })
    }
}

pub struct Timeline<'a> {
    game: Battle<'a>,
    history: History,
    other: Vec<Frame>,
    snapshots: Vec<super::battle::BattleSnapshot<'a>>,
}

impl std::ops::Deref for Timeline<'_> {
    type Target = History;
    fn deref(&self) -> &History {
        &self.history
    }
}

impl<'a> Timeline<'a> {
    pub fn open(game: Battle<'a>) -> Self {
        let (frame, routes) = Self::snapshot(&game, vec![]);
        let other = Self::other_snapshot(&game).into_iter().collect();
        Self {
            game,
            history: History::new(frame, routes),
            other,
            snapshots: vec![],
        }
    }

    /// Only bot-vs-bot games can opt in. Each side is observed at step time,
    /// so changing the viewer during review never replays policy decisions.
    pub fn spectate(mut game: Battle<'a>) -> Self {
        game.enable_spectator();
        Self::open(game)
    }

    fn other_snapshot(game: &Battle<'_>) -> Option<Frame> {
        Some(Frame {
            view: game.other_view()?,
            labels: vec![],
            selected: None,
            cues: vec![],
        })
    }

    pub fn view_at(&self, index: usize, seat: Option<usize>) -> Option<&Frame> {
        let frame = self.history.frames.get(index)?;
        if let Some(seat) = seat {
            if num(&frame.view["viewer"]) != seat {
                return self
                    .other
                    .get(index)
                    .filter(|f| num(&f.view["viewer"]) == seat);
            }
        }
        Some(frame)
    }

    fn snapshot(game: &Battle<'_>, cues: Vec<Cue>) -> (Frame, Vec<Route>) {
        let (labels, routes) = game.decisions();
        let frame = Frame {
            view: game.view(),
            labels,
            selected: None,
            cues,
        };
        (frame, routes)
    }

    pub fn battle(&self) -> &Battle<'a> {
        &self.game
    }

    pub fn seek(&mut self, index: usize) {
        self.history.seek(index);
    }

    pub fn can_advance(&self) -> bool {
        !self.live() || (!self.game.human_turn() && !self.game.ended())
    }

    pub fn step(&mut self, choice: Option<usize>) -> Result<(), String> {
        if !self.live() {
            if choice.is_some() {
                return Err("回看时无法提交动作".into());
            }
            self.history.cursor += 1;
        } else {
            self.snapshots.push(self.game.snapshot());
            let mut cues = vec![];
            let selected = match self.game.step_traced(choice, Some(&mut cues)) {
                Ok(v) => v,
                Err(e) => {
                    self.snapshots.pop();
                    return Err(e);
                }
            };
            let (frame, routes) = Self::snapshot(&self.game, cues);
            if let Some(other) = Self::other_snapshot(&self.game) {
                self.other.push(other);
            }
            self.history.append(selected, frame, routes);
        }
        Ok(())
    }

    pub fn battle_mut(&mut self) -> &mut Battle<'a> {
        &mut self.game
    }

    pub fn refresh_live(&mut self) {
        let (frame, routes) = Self::snapshot(&self.game, vec![]);
        if let Some(last) = self.history.frames.last_mut() {
            *last = frame;
        }
        self.history.routes = routes;
        if let Some(other) = Self::other_snapshot(&self.game) {
            if let Some(last) = self.other.last_mut() {
                *last = other;
            }
        }
        self.history.cursor = self.history.latest();
    }

    pub fn undo(&mut self, steps: usize) -> Result<usize, String> {
        if steps == 0 || self.snapshots.is_empty() {
            return Err("当前没有可反悔的步骤".into());
        }
        let take = steps.min(self.snapshots.len());
        let mut restored = None;
        for _ in 0..take {
            restored = self.snapshots.pop();
            if self.history.frames.len() > 1 {
                self.history.frames.pop();
            }
            if self.history.claims.len() > 1 {
                self.history.claims.pop();
            }
            if self.other.len() > 1 {
                self.other.pop();
            }
        }
        if let Some(snap) = restored {
            self.game.restore(snap);
            if let Some(last) = self.history.frames.last_mut() {
                last.selected = None;
            }
            self.refresh_live();
        }
        Ok(take)
    }

    pub fn undo_to_human(&mut self) -> Result<usize, String> {
        if self.snapshots.is_empty() {
            return Err("当前没有可反悔的步骤".into());
        }
        let mut steps = 0usize;
        while !self.snapshots.is_empty() {
            steps += self.undo(1)?;
            if self.game.human_turn() {
                break;
            }
        }
        Ok(steps)
    }

    pub fn concede(&mut self) -> Result<(), String> {
        if !self.live() {
            return Err("请先回到实时对局".into());
        }
        self.game.concede()?;
        let (frame, routes) = Self::snapshot(&self.game, vec![]);
        self.history.append(None, frame, routes);
        Ok(())
    }
}

pub type Inspection = (String, Vec<(String, Vec<usize>)>);
fn num(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn ids(v: &Value) -> Vec<usize> {
    list(v)
        .iter()
        .filter_map(|i| i.as_u64().map(|i| i as usize))
        .collect()
}
/// The inspector always receives the visible frame, including during review.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Discard(usize),
    Public(usize),
    Prizes(usize),
    Unit(usize, usize),
    Hand,
    Visible,
    Inspect,
    Search,
}

const PUBLIC_FIELDS: [(&str, &str); 4] = [
    ("revealed_top", "公开的牌库顶"),
    ("public_picks", "公开检索记录"),
    ("revealed_returns", "公开返回记录"),
    ("judge_reveal", "裁判公开的卡牌"),
];

impl Zone {
    pub fn has_public(board: &Value) -> bool {
        !list(&board["reveals"]).is_empty()
            || PUBLIC_FIELDS
                .iter()
                .any(|(key, _)| !list(&board[*key]).is_empty())
    }

    pub fn open(self, v: &Value) -> Inspection {
        let mut groups = Vec::new();
        let mut add = |title: &str, cards: Vec<usize>| {
            if !cards.is_empty() {
                groups.push((title.to_owned(), cards))
            }
        };
        let title = match self {
            Self::Discard(seat) => {
                add("", ids(&v["boards"][seat]["discard"]));
                format!("0{}  ·  弃牌区", seat + 1)
            }
            Self::Public(seat) => {
                let board = &v["boards"][seat];
                for (key, title) in PUBLIC_FIELDS {
                    add(title, ids(&board[key]));
                }
                for (index, hand) in list(&board["reveals"]).iter().enumerate() {
                    add(&format!("第 {} 次重抽前的手牌", index + 1), ids(hand));
                }
                format!("0{}  ·  公开记录", seat + 1)
            }
            Self::Prizes(seat) => {
                for card in list(&v["boards"][seat]["face_up_prizes"]) {
                    add(
                        &format!("第 {} 张奖赏卡", num(&card[0]) + 1),
                        vec![num(&card[1])],
                    );
                }
                "明置奖赏卡".into()
            }
            Self::Unit(seat, slot) => {
                let unit = &v["boards"][seat]["field"][slot];
                add("宝可梦与进化叠牌", ids(&unit["stack"]));
                add("附着能量", ids(&unit["energy"]));
                let mut tools = ids(&unit["extra_tools"]);
                if let Some(t) = unit["tool"].as_u64() {
                    tools.insert(0, t as usize)
                }
                add("宝可梦道具", tools);
                "进化叠牌与附着卡".into()
            }
            Self::Hand => {
                add("", ids(&v["hand"]));
                format!("0{}  ·  手牌", num(&v["viewer"]) + 1)
            }
            Self::Visible => {
                add("", ids(&v["visible_top"]));
                "可查看的卡牌".into()
            }
            Self::Inspect => {
                add("", ids(&v["inspected_hand"]));
                "检视的手牌".into()
            }
            Self::Search => {
                add("", ids(&v["searchable"]));
                "正在检索".into()
            }
        };
        (title, groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{client::fixtures::fixture, policy::Policy};

    fn session(player: bool) -> Timeline<'static> {
        let (c, decks) = fixture("zh-CN");
        let game = Battle::new(
            c,
            decks,
            [(!player).then_some(Policy::Greedy), Some(Policy::Random)],
            42,
        )
        .unwrap();
        Timeline::open(game)
    }

    #[test]
    fn hand_gallery_keeps_the_viewers_card_order_and_duplicates() {
        let view = serde_json::json!({"viewer":0,"actor":1,"hand":[2,8,2],"searchable":[10]});
        let (name, groups) = Zone::Hand.open(&view);
        assert!(name.contains("01"));
        assert_eq!(groups, vec![(String::new(), vec![2, 8, 2])]);
    }

    #[test]
    fn public_inspector_lists_only_revealed_cards_and_prize_slots() {
        let view = serde_json::json!({"boards":[{},{
            "hand_count":7,"prize_count":6,"reveals":[[2,3],[4]],
            "public_picks":[7],"face_up_prizes":[[4,9]]
        }],"hand":[8],"searchable":[10]});
        assert!(!Zone::has_public(&view["boards"][0]));
        assert!(Zone::has_public(&view["boards"][1]));
        let (_, groups) = Zone::Public(1).open(&view);
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups
                .into_iter()
                .flat_map(|(_, ids)| ids)
                .collect::<Vec<_>>(),
            [7, 2, 3, 4]
        );
        let (_, prizes) = Zone::Prizes(1).open(&view);
        assert_eq!(prizes, vec![("第 5 张奖赏卡".to_string(), vec![9])]);
    }

    #[test]
    fn review_reuses_observations_and_does_not_resubmit_moves() {
        let mut s = session(false);
        assert!(s.previous_frame().is_none() && s.cues().is_empty());
        let mut cues = vec![];
        for _ in 0..12 {
            s.step(None).unwrap();
            cues.push(s.cues().to_vec());
        }
        assert_eq!(
            cues[0],
            [
                Cue::Draw { seat: 0, count: 7 },
                Cue::Draw { seat: 1, count: 7 }
            ]
        );
        assert!(cues
            .iter()
            .flatten()
            .any(|c| matches!(c, Cue::Play { hand: Some(_), .. })));
        let latest = s.game.view();
        let log = s.game.log().to_owned();
        s.seek(0);
        assert!(s.step(Some(0)).is_err());
        for (index, expected) in cues.into_iter().enumerate() {
            assert_eq!(s.cursor, index);
            let frame = s.frame();
            assert!(frame.selected.is_some_and(|i| i < frame.labels.len()));
            assert!(serde_json::json!(frame).get("cues").is_none());
            s.step(None).unwrap();
            assert_eq!(s.cues(), expected);
            assert!(std::ptr::eq(s.previous_frame().unwrap(), &s.frames[index]));
        }
        assert!(s.live());
        assert_eq!(s.game.log(), log);
        assert_eq!(s.frame().view, latest);
        assert_eq!(s.game.view(), latest);
        s.step(None).unwrap();
        assert_eq!(s.frames.len(), 14);
    }

    #[test]
    fn review_never_exposes_private_bot_action_ids_or_plays_for_a_human() {
        let mut s = session(true);
        while s.can_advance() {
            let i = s.cursor;
            s.step(None).unwrap();
            assert_eq!(s.frames[i].selected, None);
            assert!(s.frames[i].labels.is_empty());
        }
        assert!(s.game.human_turn());
        assert!(s.step(None).is_err());
        let i = s.cursor;
        s.step(Some(0)).unwrap();
        assert_eq!(s.frames[i].selected, Some(0));
        s.seek(i);
        assert!(s.step(Some(0)).is_err());
        s.step(None).unwrap();
        assert_eq!(s.cursor, i + 1);
    }

    #[test]
    fn only_the_live_player_can_drop_and_only_on_the_current_frame() {
        let mut s = session(true);
        while s.can_advance() {
            s.step(None).unwrap();
        }
        let frame = s.cursor();
        let first = s.routes()[0];
        assert_eq!(first.target, Target::Active(0));
        assert_eq!(
            s.choices(frame, first.source, first.target)
                .collect::<Vec<_>>(),
            [first.action]
        );
        assert!(s
            .choices(frame, first.source, Target::Bench)
            .next()
            .is_none());
        s.step(Some(first.action)).unwrap();
        let Source::Hand(hand) = first.source else {
            panic!("expected an opening Basic")
        };
        let card = num(&s.previous_frame().unwrap().view["hand"][hand]);
        assert_eq!(
            s.cues(),
            [Cue::Play {
                seat: 0,
                card,
                hand: Some(hand),
                target: Target::Active(0)
            }]
        );
        let next = s.routes()[0];
        assert!(s.choices(frame, next.source, next.target).next().is_none());
        assert!(s.can_drag(next.source));
        s.seek(frame);
        assert!(s.routes().is_empty());
        assert!(!s.can_drag(first.source));
        assert!(s
            .choices(frame, first.source, first.target)
            .next()
            .is_none());
        let mut spectator = session(false);
        for _ in 0..12 {
            assert!(spectator.routes().is_empty());
            spectator.step(None).unwrap();
        }
    }
}
