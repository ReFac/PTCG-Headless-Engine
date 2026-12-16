//! The timeline stores observations, never an omniscient game snapshot.
//! Reviewing a frame does not advance the policy RNG or re-submit an action.
pub(super) mod drag;
mod playmat;
use super::*;
use crate::card_face::CARD_RATIO;
use cardlab::client::{Battle, Source, Target, Timeline};
use cardlab::policy::Policy;
use gpui::{Div, div, relative};
use serde_json::Value;
use std::time::Duration;

const RATES: [(&str, u64); 4] = [("0.5×", 1800), ("1×", 900), ("2×", 450), ("5×", 180)];
const HAND_TRIM: f32 = 47.;
const HAND_GAP: f32 = 9.;
const INSPECTOR_GAP: f32 = 12.;

pub use cardlab::client::Zone;
pub(super) struct Session {
    timeline: Timeline<'static>,
    dragging: Option<drag::Lift>,
    playing: bool,
    speed: usize,
    seed: u64,
}

impl std::ops::Deref for Session {
    type Target = Timeline<'static>;
    fn deref(&self) -> &Self::Target {
        &self.timeline
    }
}

impl Session {
    fn open(game: Battle<'static>, seed: u64) -> Self {
        Self {
            timeline: Timeline::open(game),
            dragging: None,
            playing: true,
            speed: 1,
            seed,
        }
    }
    fn step(&mut self, choice: Option<usize>) -> Result<(), String> {
        self.timeline.step(choice)?;
        self.dragging = None;
        if self.live() && self.battle().ended() {
            self.playing = false;
        }
        Ok(())
    }
}

fn ids(v: &Value) -> Vec<usize> {
    list(v)
        .iter()
        .filter_map(|i| i.as_u64().map(|i| i as usize))
        .collect()
}
fn phase(v: &Value) -> &'static str {
    match read(&v["phase"]) {
        "choose_first" => "先后攻选择",
        "setup" => "开局布置",
        "bonus" => "重抽补牌",
        "main" => "主要阶段",
        "search" => "检索卡牌",
        "resolve" => "效果结算",
        "promote" => "选择战斗宝可梦",
        "finished" => "对局结束",
        _ => "准备中",
    }
}
fn result(v: &Value) -> String {
    let o = &v["outcome"];
    let winner = match o["winner"].as_u64() {
        Some(0) => "01 获胜",
        Some(1) => "02 获胜",
        _ => "对局结束",
    };
    let reason = match read(&o["reason"]) {
        "prizes" => "拿完奖赏卡",
        "empty_field" => "对方场上没有宝可梦",
        "deck_out" => "对方无法抽牌",
        "simultaneous" => "同时达成胜利条件",
        "conceded" => "主动认输",
        "step_limit" => "达到步数上限",
        "judge_required" => "需要裁判判定",
        "time" => "时间到",
        "tiebreak_required" => "需要加赛",
        "victory_symbol" => "特殊胜利条件",
        s => s,
    };
    format!("{winner}  ·  {reason}")
}

impl Desktop {
    pub(super) fn stop_timer(&mut self) {
        self.timer = self.timer.wrapping_add(1);
    }
    pub(super) fn schedule(&mut self, cx: &mut Cx) {
        self.stop_timer();
        let Some(s) = &self.session else { return };
        if !s.playing || !s.can_advance() || self.modal.is_some() {
            return;
        }
        let delay = Duration::from_millis(RATES[s.speed].1);
        let token = self.timer;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |app, cx| {
                if token != app.timer {
                    return;
                }
                let Some(s) = app.session.as_mut() else {
                    return;
                };
                if let Err(error) = s.step(None) {
                    s.playing = false;
                    app.notice = Some((false, error));
                }
                cx.notify();
                app.schedule(cx);
            });
        })
        .detach();
    }
    pub(super) fn forfeit(&mut self) -> Result<(), String> {
        if let Some(s) = self.session.as_mut() {
            s.timeline.concede()?;
            s.playing = false;
        }
        Ok(())
    }
    pub(super) fn match_command(&mut self, cmd: Cmd, cx: &mut Cx) -> Result<(), String> {
        if matches!(cmd, Cmd::Start) {
            let seed = self
                .seed
                .read(cx)
                .value()
                .trim()
                .parse::<u64>()
                .map_err(|_| "种子应为非负整数")?;
            let policy = |n: usize| -> Result<Option<Policy>, String> {
                POLICIES[self.policy[n]].0.parse().map(Some)
            };
            let decks = self.lib.lineups.each_ref();
            let policies = [if self.human { None } else { policy(0)? }, policy(1)?];
            self.session = Some(Session::open(
                Battle::new(self.lib.c, decks, policies, seed)?,
                seed,
            ));
            self.page = Page::Match;
        } else if let Some(s) = &mut self.session {
            match cmd {
                Cmd::Act(frame, i)
                    if s.cursor() == frame && s.live() && s.battle().human_turn() =>
                {
                    if let Some(Modal::Drop {
                        frame: shown,
                        actions,
                    }) = &self.modal
                    {
                        if frame != *shown || !actions.contains(&i) {
                            return Ok(());
                        }
                        self.modal = None;
                    }
                    s.step(Some(i))?;
                    s.playing = !s.battle().ended()
                }
                Cmd::Advance if s.can_advance() => {
                    s.playing = false;
                    s.step(None)?;
                }
                Cmd::Previous => {
                    s.playing = false;
                    s.timeline.seek(s.cursor().saturating_sub(1));
                }
                Cmd::Jump(n) => {
                    s.playing = false;
                    s.timeline.seek(n);
                }
                Cmd::Live => {
                    s.timeline.seek(s.latest());
                    s.playing = false;
                }
                Cmd::Play if s.can_advance() => s.playing = !s.playing,
                Cmd::Speed(n) => s.speed = n,
                Cmd::Zone(zone) => {
                    let (heading, groups) = zone.open(&s.frame().view);
                    self.modal = Some(Modal::Cards(heading, groups));
                }
                _ => return Ok(()),
            }
        }
        self.schedule(cx);
        Ok(())
    }

    fn controls(&self, s: &Session, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let finished = !v["outcome"].is_null();
        let mut controls = row()
            .gap(px(7.))
            .flex_shrink_0()
            .child(bold(
                if num(&v["turn"]) == 0 {
                    "对战准备".into()
                } else {
                    format!("第 {} 回合", num(&v["turn"]))
                },
                20.,
                INK,
            ))
            .child(tag(phase(v), SLATE, WHITE))
            .child(label(format!("种子 {}", s.seed), 12., MUTED))
            .when(!list(&v["coins"]).is_empty(), |d| {
                let toss = list(&v["coins"])
                    .iter()
                    .map(|coin| if coin == true { "正" } else { "反" })
                    .collect::<String>();
                d.child(
                    label(format!("抛币  {toss}"), 12., SLATE)
                        .max_w(px(100.))
                        .truncate(),
                )
            })
            .child(spacer());
        if !s.live() {
            controls = controls.child(tag("历史回看", PURPLE, LILAC));
        }
        if self.human && !s.battle().ended() && s.live() {
            controls = controls.child(button(
                cx,
                "认输",
                Cmd::Ask(Confirmation::Concede),
                Tone::Outline,
            ));
        }
        for (i, (title, _)) in RATES.into_iter().enumerate() {
            controls = controls.child(option(cx, title, Cmd::Speed(i), s.speed == i).px(px(8.)));
        }
        if s.cursor() > 0 {
            controls = controls.child(button(cx, "上一步", Cmd::Previous, Tone::Outline))
        }
        if !s.live() {
            controls = controls.child(button(cx, "回到现场", Cmd::Live, Tone::Selected))
        }
        if s.can_advance() {
            controls = controls
                .child(button(cx, "单步", Cmd::Advance, Tone::Outline))
                .child(
                    button(
                        cx,
                        if s.playing { "暂停" } else { "播放" },
                        Cmd::Play,
                        Tone::Primary,
                    )
                    .min_w(px(70.)),
                );
        } else if finished {
            controls = controls
                .child(button(cx, "回看全局", Cmd::Jump(0), Tone::Selected))
                .child(button(cx, "再来一局", Cmd::Start, Tone::Primary))
        } else {
            controls = controls.child(tag("等待你的操作", TEAL, MINT))
        }
        controls
    }
    fn hand(&self, s: &Session, width: f32, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let seat = num(&v["viewer"]);
        let hand = ids(&v["hand"]);
        let name = if self.human {
            "我的手牌".into()
        } else {
            format!("0{} 手牌", seat + 1)
        };
        let mut header = row()
            .gap(px(8.))
            .flex_shrink_0()
            .child(bold(name, 15., INK))
            .child(label(format!("{} 张", hand.len()), 13., MUTED))
            .when_some(s.drag_hint(), |d, hint| d.child(label(hint, 12., TEAL)))
            .child(spacer());
        for (zone, key, name) in [
            (Zone::Visible, "visible_top", "查看卡牌"),
            (Zone::Inspect, "inspected_hand", "检视手牌"),
            (Zone::Search, "searchable", "可检索卡牌"),
        ] {
            if !list(&v[key]).is_empty() {
                header = header.child(button(cx, name, Cmd::Zone(zone), Tone::Selected).h(px(26.)));
            }
        }
        let mut grid = div()
            .id(("hand", s.cursor()))
            .flex()
            .flex_1()
            .min_h_0()
            .flex_wrap()
            .justify_center()
            .overflow_y_scroll()
            .content_start()
            .gap(px(7.));
        for (slot, &i) in hand.iter().enumerate() {
            let card = hit(cx, Cmd::Detail(i))
                .id(("held", slot))
                .flex_shrink_0()
                .hover(|h| h.opacity(0.82))
                .child(self.lib.face(i).held(width));
            grid = grid.child(s.draggable(card, Source::Hand(slot), Some(i), width, cx));
        }
        if hand.is_empty() {
            grid = grid.child(label("没有手牌", 14., MUTED))
        } else {
            header =
                header.child(button(cx, "查看全部", Cmd::Zone(Zone::Hand), Tone::Plain).h(px(23.)));
        }
        let hand = panel()
            .relative()
            .h(px(width / CARD_RATIO + HAND_TRIM))
            .flex_shrink_0()
            .px(px(12.))
            .py(px(7.))
            .gap(px(5.))
            .child(header)
            .child(grid);
        s.target(hand, Target::Hand, cx)
    }
    fn actions(&self, s: &Session, cx: &mut Cx) -> Div {
        let frame = s.frame();
        let v = &frame.view;
        let actor = num(&v["actor"]);
        let ended = !v["outcome"].is_null();
        let choose = s.live() && s.battle().human_turn();
        let (fg, bg) = colors(actor);
        let title = if ended {
            "对局结束".to_string()
        } else if choose {
            "选择行动".into()
        } else {
            format!("0{} 行动", actor + 1)
        };
        let mut head = row()
            .flex_shrink_0()
            .gap_2()
            .child(bold(title, 16., INK))
            .child(spacer());
        if !frame.labels.is_empty() {
            head = head.child(tag(format!("{} 个选项", frame.labels.len()), fg, bg));
        }
        let mut body = scroll(format!("actions-{}", s.cursor())).gap(px(6.));
        if ended {
            body = body
                .child(bold(result(v), 18., TEAL).mt(px(18.)))
                .child(label("点击行动记录可回看每一步的场面。", 13., SLATE));
        } else if frame.labels.is_empty() {
            body = body.child(label("对手操作中，仅显示公开动作。", 14., SLATE).mt_2());
        } else {
            let selected = frame.selected;
            let offers: std::collections::HashMap<_, _> = s
                .routes()
                .iter()
                .filter_map(|r| match r.source {
                    Source::Choice { action, card } => Some((action, card)),
                    _ => None,
                })
                .collect();
            for (i, text) in frame.labels.iter().enumerate() {
                let caption = bold(text, 13., INK).whitespace_normal().min_w_0().flex_1();
                let line = row()
                    .w_full()
                    .min_w_0()
                    .gap(px(10.))
                    .p(px(10.))
                    .rounded(px(8.))
                    .flex_shrink_0();
                if choose {
                    let choice = hit(cx, Cmd::Act(s.cursor(), i))
                        .w_full()
                        .min_w_0()
                        .flex_shrink_0()
                        .child(
                            line.bg(rgb(MINT))
                                .hover(|h| h.bg(rgb(0xc6eee4)))
                                .when_some(offers.get(&i), |d, &id| {
                                    d.child(self.lib.face(id).thumbnail())
                                })
                                .child(caption)
                                .child(bold("›", 16., TEAL)),
                        );
                    body = body.child(if let Some(&card) = offers.get(&i) {
                        s.draggable(
                            choice,
                            Source::Choice { action: i, card },
                            Some(card),
                            84.,
                            cx,
                        )
                    } else {
                        choice
                    });
                } else {
                    let used = selected == Some(i);
                    body = body.child(
                        line.bg(rgb(if used { bg } else { BG }))
                            .child(caption)
                            .when(used, |l| l.child(bold("已选", 12., fg))),
                    );
                }
            }
        }
        panel()
            .flex_1()
            .p(px(14.))
            .gap(px(10.))
            .child(head)
            .child(body)
    }
    fn history(&self, s: &Session, cx: &mut Cx) -> Div {
        let log = s.battle().log();
        let header = row()
            .flex_shrink_0()
            .gap_2()
            .child(bold("行动记录", 15., INK))
            .child(label(format!("{} / {}", s.cursor(), log.len()), 12., MUTED))
            .child(spacer())
            .child(
                button(cx, "开局", Cmd::Jump(0), Tone::Plain)
                    .id("history-start")
                    .h(px(26.)),
            );
        let mut body = scroll("history").gap(px(4.));
        if log.is_empty() {
            body = body.child(label("等待首次行动", 13., MUTED))
        }
        for (i, entry) in log.iter().enumerate().rev() {
            let current = s.cursor() == i + 1;
            body = body.child(
                hit(cx, Cmd::Jump(i + 1))
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_shrink_0()
                    .items_start()
                    .gap(px(9.))
                    .p(px(7.))
                    .rounded(px(6.))
                    .when(current, |e| e.bg(rgb(MINT)))
                    .hover(|h| h.bg(rgb(BG)))
                    .child(bold(format!("{:02}", i + 1), 12., MUTED))
                    .child(
                        label(entry, 13., if current { TEAL } else { SLATE })
                            .whitespace_normal()
                            .min_w_0()
                            .flex_1(),
                    ),
            );
        }
        panel()
            .h(relative(0.4))
            .p(px(14.))
            .gap_2()
            .child(header)
            .child(body)
    }
    pub(super) fn board(&self, win: &Window, cx: &mut Cx) -> impl IntoElement {
        let s = self.session.as_ref().unwrap();
        let viewport = win.viewport_size();
        let height = f32::from(viewport.height)
            - 58.
            - 24.
            - 35.
            - 10.
            - if self.notice.is_some() { 45. } else { 0. };
        let m = playmat::Layout::fit(f32::from(viewport.width) - 24., height);
        let table = col()
            .flex_1()
            .h_full()
            .gap(px(HAND_GAP))
            .child(self.mat(s, &m, cx))
            .child(self.hand(s, m.hand, cx));
        let inspector = col()
            .w(px(m.sidebar))
            .flex_shrink_0()
            .h_full()
            .gap(px(12.))
            .child(self.actions(s, cx))
            .child(self.history(s, cx));
        col()
            .flex_1()
            .p(px(12.))
            .gap(px(10.))
            .child(self.controls(s, cx))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap(px(INSPECTOR_GAP))
                    .child(table)
                    .child(inspector),
            )
    }
}
