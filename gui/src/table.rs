//! The timeline stores observations, never an omniscient game snapshot.
//! Reviewing a frame does not advance the policy RNG or re-submit an action.
pub(super) mod choice_overlay;
pub(super) mod drag;
mod finish;
mod motion;
mod playmat;
mod session;
pub(crate) mod toss;
use super::*;
use crate::card_face::CARD_RATIO;
use cardlab::client::{Battle, History, Source, Target, Timeline};
use gpui::{BoxShadow, Div, div, linear_color_stop, linear_gradient, rgba};
use serde_json::Value;
use std::time::Duration;

pub(super) const USABLE_COLOR: u32 = 0x2ee89e;
pub(super) const UNUSABLE_COLOR: u32 = 0xf05c6e;

const RATES: [(&str, u64); 5] = [
    ("0.5×", 1800),
    ("1×", 900),
    ("2×", 450),
    ("5×", 180),
    ("10×", 90),
];
const HAND_TRIM: f32 = 37.;
const HAND_GAP: f32 = 6.;
const INSPECTOR_GAP: f32 = 12.;
const CONTROLS: f32 = 38.;

pub use cardlab::client::Zone;
pub(crate) use playmat::{InPlay, card_back};
pub(super) use session::Session;

fn ids(v: &Value) -> Vec<usize> {
    list(v)
        .iter()
        .filter_map(|i| i.as_u64().map(|i| i as usize))
        .collect()
}
fn phase_colors(v: &Value) -> (u32, u32) {
    if !v["outcome"].is_null() {
        return (0xffda60, 0x514116);
    }
    match read(&v["phase"]) {
        "choose_first" => (0xffc077, 0x4e301c),
        "setup" => (0xb1c8ff, 0x273966),
        "bonus" => (0xf8ace8, 0x572852),
        "main" => (0x61efd7, 0x0b403b),
        "search" => (0xc5adff, 0x36225e),
        "resolve" => (0xff9953, 0x542b18),
        "promote" => (0xff899e, 0x552236),
        "finished" => (0xffda60, 0x514116),
        _ => (skin().slate, skin().raised),
    }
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
// Leave at least 76% of a card exposed. Larger hands scroll by complete rows,
// preserving the observation's hand slots even when prints repeat.
fn row_capacity(area: f32, width: f32) -> usize {
    1 + ((area - width).max(0.) / (width * 0.76)).floor() as usize
}

fn card_gap(area: f32, width: f32, count: usize) -> f32 {
    let ideal = if count >= 7 { -width * 0.04 } else { 5. };
    ideal.min((area - width * count as f32) / count.saturating_sub(1).max(1) as f32)
}

// The history rail offers coarse navigation for long games. Its endpoints
// are always frame zero and the latest observation, never an unseen frame.
fn checkpoints(latest: usize) -> impl Iterator<Item = usize> {
    let intervals = latest.min(24);
    (0..=intervals).map(move |i| (i * latest + intervals / 2) / intervals.max(1))
}

fn bar(color: u32, height: f32) -> Div {
    div()
        .w(px(4.))
        .h(px(height))
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(color))
}

impl Desktop {
    pub(super) fn stop_timer(&mut self) {
        self.timer = self.timer.wrapping_add(1);
    }
    pub(super) fn schedule(&mut self, cx: &mut Cx) {
        self.stop_timer();
        let Some(s) = &self.session else { return };
        if !s.playing
            || !s.can_advance()
            || self.modal.is_some()
            || self.choice_overlay_blocks_playback()
        {
            return;
        }
        let delay = Duration::from_millis(RATES[s.speed].1);
        let token = self.timer;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let work = this.update(cx, |app, _| {
                if token != app.timer {
                    return None;
                }
                app.session.as_ref()?.search_task()
            });
            if let Ok(Some(run)) = work {
                cx.background_executor().spawn(async move { run() }).await;
            }
            let _ = this.update(cx, |app, cx| {
                if token != app.timer {
                    return;
                }
                let Some(s) = app.session.as_mut() else {
                    return;
                };
                if let Err(error) = s.step(None, app.motion_enabled) {
                    s.playing = false;
                    app.notice = Some((false, error));
                }
                app.persist_match();
                cx.notify();
                app.schedule(cx);
            });
        })
        .detach();
    }
    pub(super) fn forfeit(&mut self) -> Result<(), String> {
        if let Some(s) = self.session.as_mut() {
            s.submit(self.connection.as_ref(), None, false, false)?;
        }
        Ok(())
    }
    pub(super) fn match_command(&mut self, cmd: Cmd, cx: &mut Cx) -> Result<(), String> {
        if matches!(cmd, Cmd::Start | Cmd::Toss(_)) {
            let called = !matches!(cmd, Cmd::Toss(false));
            if self.mode == Mode::Pair {
                return Ok(());
            }
            let entered = self.seed.read(cx).value();
            let seed = if entered.trim().is_empty() {
                let prev = self.session.as_ref().and_then(Session::seed);
                loop {
                    let fresh = u64::from(rand::random::<u32>());
                    if Some(fresh) != prev {
                        break fresh;
                    }
                }
            } else {
                entered
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| "种子应为非负整数")?
            };
            let decks = [self.deal(0)?, self.deal(1)?];
            let battle = self
                .weighted_battle(decks, seed)?
                .with_opening_call(called)?;
            self.session = Some(Session::open(battle, seed).with_playback_speed(&self.prefs));
            if self.mode == Mode::Watch {
                self.session
                    .as_mut()
                    .unwrap()
                    .set_viewer(self.prefs.perspective);
            }
            self.start_archive();
            self.overlay_dismissed_frame = None;
            self.drag_toast = None;
            self.page = Page::Match;
            self.show_toss(called, cx);
            return Ok(());
        } else if let Cmd::Zone(zone) = cmd {
            if self.session.is_none() {
                return Ok(());
            }
            if matches!(zone, Zone::Visible | Zone::Inspect | Zone::Search)
                && self.choice_overlay_plan().is_some()
            {
                self.overlay_dismissed_frame = None;
            } else if let Some(s) = &self.session {
                let (heading, groups) = zone.open(&s.frame().view);
                self.modal = Some(Modal::Cards(heading, groups));
            }
            self.schedule(cx);
            return Ok(());
        } else if let Some(s) = &mut self.session {
            match cmd {
                Cmd::Act(frame, i) | Cmd::DropAction(frame, i)
                    if s.cursor() == frame && s.human_turn() =>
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
                    self.overlay_dismissed_frame = None;
                    self.drag_toast = None;
                    s.submit(
                        self.connection.as_ref(),
                        Some(i),
                        matches!(cmd, Cmd::DropAction(..)),
                        self.motion_enabled,
                    )?;
                }
                Cmd::Advance if s.can_advance() => {
                    s.playing = false;
                    self.overlay_dismissed_frame = None;
                    s.step(None, self.motion_enabled)?;
                }
                Cmd::Previous => {
                    s.seek(s.cursor().saturating_sub(1));
                    self.overlay_dismissed_frame = None;
                }
                Cmd::Jump(n) => {
                    s.seek(n);
                    self.overlay_dismissed_frame = None;
                    self.modal = None;
                }
                Cmd::Live => {
                    s.seek(s.latest());
                    self.overlay_dismissed_frame = None;
                }
                Cmd::Play if s.can_advance() => s.playing = !s.playing,
                Cmd::Speed(n) if n < RATES.len() => {
                    s.speed = n;
                    self.prefs.playback_ms = RATES[n].1;
                    if let Err(e) = self.prefs.save(&self.root) {
                        self.notice = Some((false, e));
                    }
                }
                _ => return Ok(()),
            }
        }
        self.schedule(cx);
        Ok(())
    }

    fn controls(&self, s: &Session, width: f32, cx: &mut Cx) -> Div {
        let compact = width < 1180.;
        let v = &s.frame().view;
        let turn = num(&v["turn"]);
        let finished = !v["outcome"].is_null();
        let actor = num(&v["actor"]).min(1);
        let (fg, bg) = colors(actor);
        let (phase_fg, phase_bg) = phase_colors(v);
        let mut controls = row()
            .gap(px(if compact { 5. } else { 8. }))
            .h(px(CONTROLS))
            .flex_shrink_0()
            .child(bar(phase_fg, 22.))
            .child(bold(
                if turn == 0 {
                    "对战准备".into()
                } else {
                    ui_format!("第 {turn} 回合", "Turn {turn}")
                },
                18.,
                WHITE,
            ))
            .child(tag(phase(v), phase_fg, phase_bg))
            .when(!finished, |d| {
                d.child(
                    tag(format!("P{}  ·  {}", actor + 1, s.names[actor]), fg, bg)
                        .max_w(px(154.))
                        .truncate(),
                )
            })
            .when_some(
                self.connection
                    .as_ref()
                    .filter(|c| c.seconds > 0 && !finished && s.live() && !s.is_replay()),
                |d, c| {
                    let left = c.remaining();
                    d.child(bold(
                        format!("{:02}:{:02}", left / 60, left % 60),
                        16.,
                        if left <= 10 {
                            skin().danger
                        } else {
                            skin().gold
                        },
                    ))
                },
            )
            .when_some(s.seed().filter(|_| self.mode != Mode::Watch), |d, seed| {
                d.child(
                    label(
                        ui_format!("种子  {seed}", "Seed  {seed}"),
                        12.,
                        skin().muted,
                    )
                    .max_w(px(142.))
                    .truncate(),
                )
            })
            .when(self.mode == Mode::Watch, |d| {
                let mut camera = row()
                    .flex_shrink_0()
                    .gap_1()
                    .rounded(px(8.))
                    .bg(rgb(skin().nav))
                    .p(px(3.));
                for (seat, label) in [(None, "自动"), (Some(0), "固定 01"), (Some(1), "固定 02")]
                {
                    camera = camera.child(
                        option(
                            cx,
                            label,
                            Cmd::Set(Setting::Perspective(seat)),
                            self.prefs.perspective == seat,
                        )
                        .px(px(if compact { 5. } else { 7. }))
                        .h(px(26.)),
                    );
                }
                d.child(camera)
            })
            .when(!list(&v["coins"]).is_empty(), |d| {
                let toss = list(&v["coins"])
                    .iter()
                    .enumerate()
                    .map(|(i, coin)| toss::short(coin == true, toss::uses_die(&s.frame().view), s.cursor(), i))
                    .collect::<Vec<_>>()
                    .join(" ");
                d.child(label(toss, 12., skin().gold).max_w(px(100.)).truncate())
            })
            .child(spacer());
        if !s.live() && self.mode != Mode::Watch {
            controls = controls.child(tag("历史回看", skin().gold, 0x413627));
        }
        if self.mode.human() && s.can_concede() {
            controls = controls
                .child(button(cx, "认输", Cmd::Ask(Confirmation::Concede), Tone::Plain).h(px(30.)));
        }
        let mut speed = row()
            .flex_shrink_0()
            .p(px(3.))
            .gap(px(2.))
            .rounded(px(10.))
            .bg(rgb(skin().nav));
        for (i, (title, _)) in RATES.into_iter().enumerate() {
            speed = speed.child(
                option(cx, title, Cmd::Speed(i), s.speed == i)
                    .h(px(27.))
                    .px(px(if compact { 6. } else { 8. })),
            );
        }
        if self.mode != Mode::Pair || !s.live() {
            controls = controls.child(speed);
        }
        if s.cursor() > 0 {
            controls = controls.child(button(cx, "上一步", Cmd::Previous, Tone::Outline).h(px(32.)))
        }
        if !s.live() {
            controls = controls.child(
                button(
                    cx,
                    if s.is_replay() {
                        "末尾"
                    } else {
                        "回到现场"
                    },
                    Cmd::Live,
                    Tone::Selected,
                )
                .h(px(32.)),
            )
        }
        if s.can_advance() {
            controls = controls
                .child(button(cx, "单步", Cmd::Advance, Tone::Outline).h(px(32.)))
                .child(
                    button(
                        cx,
                        if s.playing { "暂停" } else { "播放" },
                        Cmd::Play,
                        Tone::Primary,
                    )
                    .h(px(34.))
                    .min_w(px(86.)),
                );
        } else if finished {
            controls = controls
                .child(button(cx, "结算", Cmd::ShowResult, Tone::Outline))
                .child(button(cx, "回看全局", Cmd::Jump(0), Tone::Selected))
                .when(self.mode != Mode::Pair, |d| {
                    d.child(button(cx, "再来一局", Cmd::Rematch, Tone::Primary))
                })
        } else {
            controls = controls.child(tag(s.status().unwrap_or("轮到你了"), fg, bg))
        }
        controls
    }

    fn hand(&self, s: &Session, width: f32, area: f32, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let seat = num(&v["viewer"]);
        let hand = ids(&v["hand"]);
        let capacity = row_capacity(area, width);
        let (fg, bg) = colors(seat);
        let name = if self.mode.human() {
            "我的手牌".into()
        } else {
            ui_format!("0{} 手牌", "0{} hand", seat + 1)
        };
        let mut header = row()
            .h(px(playmat::HAND_HEADER))
            .gap(px(8.))
            .flex_shrink_0()
            .child(bar(fg, 14.))
            .child(bold(name, 14., skin().ink))
            .child(tag(hand.len().to_string(), fg, bg).py_0())
            .when(hand.len() > capacity, |d| {
                d.child(label("滚动查看更多", 12., skin().muted))
            })
            .when(s.human_turn(), |d| {
                d.child(
                    row()
                        .gap(px(8.))
                        .flex_shrink_0()
                        .child(
                            row()
                                .gap(px(4.))
                                .child(div().size(px(8.)).rounded_full().bg(rgb(USABLE_COLOR)))
                                .child(label("可用", 11., USABLE_COLOR)),
                        )
                        .child(
                            row()
                                .gap(px(4.))
                                .child(div().size(px(8.)).rounded_full().bg(rgb(UNUSABLE_COLOR)))
                                .child(label("不可用", 11., UNUSABLE_COLOR)),
                        ),
                )
            })
            .when_some(s.drag_hint(), |d, (hint, color)| {
                d.child(bold(hint, 12., color))
            })
            .child(spacer());
        if let Some(plan) = self.choice_overlay_plan() {
            header = header.child(
                button(
                    cx,
                    if plan.is_reveal {
                        "查看展示"
                    } else if plan.interactive {
                        "展开选择"
                    } else {
                        "查看卡牌"
                    },
                    Cmd::ShowOverlay,
                    Tone::Selected,
                )
                .h(px(24.)),
            );
        }
        for (zone, key, name) in [
            (Zone::Visible, "visible_top", "查看卡牌"),
            (Zone::Inspect, "inspected_hand", "检视手牌"),
            (Zone::Search, "searchable", "可检索卡牌"),
        ] {
            if !list(&v[key]).is_empty() {
                header = header.child(button(cx, name, Cmd::Zone(zone), Tone::Selected).h(px(24.)));
            }
        }
        let mut rack = scroll(format!("hand-{}", s.cursor())).w_full();
        if hand.is_empty() {
            rack = rack
                .items_center()
                .justify_center()
                .child(label("暂无手牌", 14., skin().muted));
        } else {
            header =
                header.child(button(cx, "查看全部", Cmd::Zone(Zone::Hand), Tone::Plain).h(px(24.)));
        }
        for (r, cards) in hand.chunks(capacity).enumerate() {
            let gap = card_gap(area, width, cards.len());
            let mut fan = row().w_full().flex_shrink_0().justify_center();
            for (j, &id) in cards.iter().enumerate() {
                let slot = r * capacity + j;
                let source = Source::Hand(slot);
                let lift = playmat::hand_lift(j, cards.len());
                let human_turn = s.human_turn();
                let usable = s.can_drag(source);
                let accent = if usable { USABLE_COLOR } else { UNUSABLE_COLOR };
                let face = self
                    .face(id)
                    .held(width)
                    .relative()
                    .top(px(lift))
                    .opacity(
                        s.hand_opacity(seat, slot) * if human_turn && !usable { 0.84 } else { 1. },
                    )
                    .when(human_turn, |card| {
                        card.rounded(px(9.))
                            .border_2()
                            .border_color(if usable {
                                rgb(USABLE_COLOR)
                            } else {
                                rgba(0xf05c6edd)
                            })
                            .shadow(vec![
                                BoxShadow::new(
                                    px(0.),
                                    px(0.),
                                    rgba(if usable { 0x2ee89eba } else { 0xf05c6e77 }).into(),
                                )
                                .blur_radius(px(if usable { 9. } else { 5. }))
                                .spread_radius(px(1.)),
                            ])
                            .when(!usable, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(7.))
                                        .bg(rgba(0x450d1a40)),
                                )
                            })
                            .child(
                                row()
                                    .absolute()
                                    .bottom(px(2.))
                                    .left(px(3.))
                                    .px(px(4.))
                                    .rounded(px(4.))
                                    .bg(if usable {
                                        rgba(0x062b24eb)
                                    } else {
                                        rgba(0x3f101beb)
                                    })
                                    .border_1()
                                    .border_color(rgba(accent << 8 | 0xb0))
                                    .child(bold(
                                        if usable { "可用" } else { "不可用" },
                                        9.,
                                        if usable { USABLE_COLOR } else { 0xffb3bd },
                                    )),
                            )
                    })
                    .group_hover("hand-card", |card| {
                        card.top(px(1.)).shadow(vec![
                            BoxShadow::new(px(0.), px(0.), rgb(skin().gold).into())
                                .spread_radius(px(2.)),
                        ])
                    });
                // Keep the hitbox stationary when the card lifts.
                let card = hit(cx, Cmd::Detail(id))
                    .id(("held", slot))
                    .card_tip(id, cx)
                    .group("hand-card")
                    .when(s.dragging.is_none(), |d| d.occlude())
                    .w(px(width))
                    .h(px(width / CARD_RATIO + 13.))
                    .when(j > 0, |d| d.ml(px(gap)))
                    .flex_shrink_0()
                    .child(face);
                fan = fan.child(s.draggable(card, source, Some(id), width, cx));
            }
            rack = rack.child(fan);
        }
        let tray = col()
            .relative()
            .h(px(width / CARD_RATIO + HAND_TRIM))
            .flex_shrink_0()
            .px(px(playmat::HAND_PADDING))
            .rounded(px(12.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgba(0x10244322), 0.),
                linear_color_stop(rgb(bg), 1.),
            ))
            .child(header)
            .child(rack);
        s.target(tray, Target::Hand, cx)
    }

    fn actions(&self, s: &Session, height: f32, cx: &mut Cx) -> Div {
        let frame = s.frame();
        let v = &frame.view;
        let actor = num(&v["actor"]);
        let ended = !v["outcome"].is_null();
        let choose = s.human_turn();
        let (fg, bg) = phase_colors(v);
        let title = if ended {
            "对局结束".to_string()
        } else if let Some(status) = s.status().filter(|_| s.live()) {
            status.into()
        } else if choose {
            "选择行动".into()
        } else if self.mode.human() && actor == 1 {
            "对手行动".into()
        } else {
            ui_format!("0{} 行动", "0{} acting", actor + 1)
        };
        let mut head = row()
            .flex_shrink_0()
            .gap_2()
            .child(bar(if ended { skin().gold } else { fg }, 17.))
            .child(bold(title, 16., WHITE))
            .child(spacer());
        if !frame.labels.is_empty() {
            head = head.child(tag(
                ui_format!("{} 个选项", "{} options", frame.labels.len()),
                fg,
                bg,
            ));
        }
        let overlay_plan = self.choice_overlay_plan();
        let top_layer_has_choices = overlay_plan
            .as_ref()
            .is_some_and(|p| p.interactive && (!p.choices.is_empty() || !p.sections.is_empty()));
        let mut body = scroll(format!("actions-{}", s.cursor())).gap(px(6.));
        let mut finish = None;
        if ended {
            body = body
                .child(bold(finish::verdict(v, self.mode).summary(), 18., skin().gold).mt_2())
                .child(label("点击行动记录可回看每一步的场面。", 13., skin().slate));
            if s.recorded {
                body = body.child(label("对战记录已保存。", 13., skin().teal));
            }
        } else if frame.labels.is_empty() {
            body = body.child(label("仅显示对手的公开动作", 14., skin().slate));
        } else if top_layer_has_choices {
            body = body.child(
                col()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(rgba(0x2ee89e88))
                    .bg(rgba(0x0d2b2b88))
                    .child(bold("卡牌选择已移至上方浮层", 13., USABLE_COLOR))
                    .child(
                        label(
                            "所有相关卡牌会完整显示在界面最上层，方便查看与选择。",
                            12.,
                            skin().slate,
                        )
                        .whitespace_normal(),
                    )
                    .child(button(cx, "展开选择面板", Cmd::ShowOverlay, Tone::Selected)),
            );
            if let Some(plan) = &overlay_plan {
                for &i in &plan.footer_actions {
                    let text = i18n::event(&frame.labels[i]);
                    let kind = read(&v["actions"][i]["action"]);
                    if choose
                        && finish.is_none()
                        && matches!(kind, "ready" | "end" | "stop_search" | "skip")
                    {
                        finish = Some(
                            button(cx, text, Cmd::Act(s.cursor(), i), Tone::Primary).h(px(39.)),
                        );
                    } else if choose {
                        body = body.child(button(cx, text, Cmd::Act(s.cursor(), i), Tone::Outline));
                    }
                }
            }
        } else {
            let offers: std::collections::HashMap<_, _> = s
                .routes()
                .iter()
                .filter_map(|r| match r.source {
                    Source::Choice { action, card } => Some((action, card)),
                    _ => None,
                })
                .collect();
            for (i, text) in frame.labels.iter().enumerate() {
                let text = i18n::event(text);
                let kind = read(&v["actions"][i]["action"]);
                if choose && finish.is_none() && matches!(kind, "ready" | "end" | "stop_search") {
                    // Pin the original index outside the scrolling choices.
                    finish =
                        Some(button(cx, text, Cmd::Act(s.cursor(), i), Tone::Primary).h(px(39.)));
                    continue;
                }
                let used = frame.selected == Some(i);
                let color = match kind {
                    "attack" | "borrow" | "copy" | "machine" => skin().gold,
                    "power" => 0xc4a6ff,
                    _ => fg,
                };
                let line = row()
                    .w_full()
                    .min_w_0()
                    .gap(px(9.))
                    .px(px(10.))
                    .py(px(9.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if used { rgb(color) } else { rgba(0x99cdf024) })
                    .bg(rgb(if choose || used { bg } else { skin().bg }))
                    .flex_shrink_0()
                    .when(choose || used, |d| d.child(bar(color, 15.)))
                    .when_some(offers.get(&i), |d, &id| d.child(self.face(id).thumbnail()))
                    .child(
                        bold(
                            text,
                            13.,
                            if choose || used {
                                skin().ink
                            } else {
                                skin().slate
                            },
                        )
                        .whitespace_normal()
                        .min_w_0()
                        .flex_1(),
                    );
                if choose {
                    let choice = hit(cx, Cmd::Act(s.cursor(), i))
                        .when_some(offers.get(&i), |node, &id| node.card_tip(id, cx))
                        .w_full()
                        .min_w_0()
                        .flex_shrink_0()
                        .child(
                            line.hover(move |h| h.bg(rgb(skin().raised)).border_color(rgb(color)))
                                .child(bold("›", 16., color)),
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
                    body = body.child(line.when(used, |l| l.child(bold("已选", 12., fg))));
                }
            }
        }
        let preferred = if ended {
            180.
        } else if frame.labels.is_empty() {
            110.
        } else {
            86. + 63. * frame.labels.len() as f32
        };
        panel()
            .h(px(preferred.min(height * 0.59)))
            .flex_shrink_0()
            .p(px(13.))
            .gap(px(10.))
            .child(head)
            .child(body)
            .when_some(finish, |d, b| d.child(b))
    }

    fn history(&self, s: &Session, cx: &mut Cx) -> Div {
        let log = s.log();
        let header = row()
            .flex_shrink_0()
            .gap_2()
            .child(bar(skin().teal, 16.))
            .child(bold("行动记录", 15., skin().ink))
            .child(label(
                format!("{} / {}", s.cursor(), log.len()),
                12.,
                skin().muted,
            ))
            .child(spacer())
            .child(
                button(cx, "开局", Cmd::Jump(0), Tone::Plain)
                    .id("history-start")
                    .h(px(26.)),
            );
        let mut rail = row().h(px(16.)).flex_shrink_0();
        for step in checkpoints(s.latest()) {
            let active = step <= s.cursor();
            rail = rail.child(
                hit(cx, Cmd::Jump(step))
                    .id(("checkpoint", step))
                    .group("checkpoint")
                    .flex()
                    .items_center()
                    .flex_1()
                    .h_full()
                    .px(px(1.))
                    .child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(rgb(if active { skin().teal } else { skin().edge }))
                            .group_hover("checkpoint", |d| d.bg(rgb(skin().gold))),
                    ),
            );
        }
        let mut body = scroll("history").gap(px(3.));
        if log.is_empty() {
            body = body.child(label("等待首次行动", 13., skin().muted))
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
                    .px(px(8.))
                    .py(px(7.))
                    .rounded(px(6.))
                    .when(current, |e| e.bg(rgb(skin().mint)))
                    .hover(|h| h.bg(rgb(skin().raised)))
                    .child(bold(
                        format!("{:02}", i + 1),
                        12.,
                        if current { skin().teal } else { skin().muted },
                    ))
                    .child(
                        label(
                            i18n::event(entry),
                            13.,
                            if current { skin().ink } else { skin().slate },
                        )
                        .whitespace_normal()
                        .min_w_0()
                        .flex_1(),
                    ),
            );
        }
        panel()
            .flex_1()
            .p(px(13.))
            .gap(px(6.))
            .child(header)
            .when(!log.is_empty(), |d| d.child(rail))
            .child(body)
    }

    pub(super) fn board(&self, win: &Window, cx: &mut Cx) -> impl IntoElement {
        let s = self.session.as_ref().unwrap();
        let viewport = win.viewport_size();
        let height = f32::from(viewport.height)
            - 52.
            - 20.
            - CONTROLS
            - 8.
            - if self.notice.is_some() { 45. } else { 0. };
        let width = f32::from(viewport.width) - 24.;
        let inspector_visible = self.mode.human() || !self.wide_mat;
        let mut m = playmat::Layout::fit(width, height, inspector_visible);
        m.bottom = num(&s.frame().view["viewer"]);
        let hand_area = m.board_width() - 2. * playmat::HAND_PADDING;
        let effects = s.overlay(self, &m);
        let table = col()
            .relative()
            .overflow_hidden()
            .flex_1()
            .h_full()
            .gap(px(HAND_GAP))
            .child(self.mat(s, &m, cx))
            .child(self.hand(s, m.hand, hand_area, cx))
            .children(effects)
            .when_some(self.drag_toast.as_ref(), |d, (msg, _)| {
                d.child(
                    row()
                        .absolute()
                        .top(px(14.))
                        .left_0()
                        .right_0()
                        .justify_center()
                        .child(
                            row()
                                .gap(px(8.))
                                .px(px(16.))
                                .py(px(8.))
                                .rounded(px(10.))
                                .border_1()
                                .border_color(rgb(UNUSABLE_COLOR))
                                .bg(rgba(0x461522f2))
                                .shadow(vec![
                                    BoxShadow::new(px(0.), px(6.), rgba(0x030510bb).into())
                                        .blur_radius(px(16.)),
                                ])
                                .child(div().size(px(8.)).rounded_full().bg(rgb(UNUSABLE_COLOR)))
                                .child(bold(msg.as_str(), 13., 0xffe4e8)),
                        ),
                )
            });
        let inspector = inspector_visible.then(|| {
            col()
                .w(px(m.sidebar))
                .flex_shrink_0()
                .h_full()
                .gap(px(12.))
                .child(self.actions(s, height, cx))
                .child(self.history(s, cx))
        });
        col()
            .flex_1()
            .px(px(12.))
            .py(px(10.))
            .gap(px(8.))
            .child(self.controls(s, width, cx))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap(px(INSPECTOR_GAP))
                    .child(table)
                    .children(inspector),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_hands_fit_and_each_slot_remains_exposed() {
        for (area, width) in [(720., 68.), (720., 99.), (1000., 92.), (1300., 110.)] {
            let capacity = row_capacity(area, width);
            for count in 1..=capacity {
                let gap = card_gap(area, width, count);
                assert!(width * count as f32 + gap * (count - 1) as f32 <= area + 0.01);
                assert!(gap >= -0.24 * width - 0.01);
            }
        }
    }

    #[test]
    fn short_and_long_histories_include_both_ends() {
        for last in [0, 1, 7, 24, 25, 37, 400, 1024] {
            let rail: Vec<_> = checkpoints(last).collect();
            assert_eq!(rail[0], 0);
            assert_eq!(*rail.last().unwrap(), last);
            assert!(rail.len() <= 25);
            assert!(rail.windows(2).all(|w| w[0] < w[1]));
        }
    }
}
