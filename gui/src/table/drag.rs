//! Desktop gestures choose a legal action index. They never mutate the board.
use super::*;
use gpui::{Pixels, Point, rgba};

pub(crate) struct DragPreview {
    desktop: Entity<Desktop>,
    card: Option<usize>,
    width: f32,
    offset: Point<Pixels>,
    usable: bool,
    reason: Option<String>,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let face = match self.card {
            Some(id) => self.desktop.read(cx).face(id).held(self.width),
            None => self.desktop.read(cx).back(self.width, 0),
        };
        let border_color = if self.usable {
            USABLE_COLOR
        } else {
            UNUSABLE_COLOR
        };
        let card_node = div()
            .relative()
            .p(px(2.))
            .rounded(px(10.))
            .border_2()
            .border_color(rgb(border_color))
            .shadow(vec![
                BoxShadow::new(px(0.), px(6.), rgba(0x030819c8).into()).blur_radius(px(14.)),
                BoxShadow::new(px(0.), px(0.), rgba(border_color << 8 | 0x90).into())
                    .blur_radius(px(10.))
                    .spread_radius(px(1.)),
            ])
            .child(face)
            .when(!self.usable, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(8.))
                        .bg(rgba(0x4a101d3b)),
                )
            });
        // GPUI uses the source's top left as the origin. Keep the cursor near
        // the corner of the preview, even when dragging from a wide list row.
        col()
            .relative()
            .left(self.offset.x - px(self.width * 0.23))
            .top(self.offset.y - px(self.width * 0.3))
            .font_family(Theme::global(cx).font_family.clone())
            .items_center()
            .gap(px(5.))
            .opacity(if self.usable { 0.88 } else { 0.94 })
            .child(card_node)
            .when(!self.usable, |d| {
                d.child(
                    col()
                        .max_w(px(220.))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(rgb(UNUSABLE_COLOR))
                        .bg(rgba(0x3a0f18f2))
                        .items_center()
                        .child(bold("无法使用", 11., 0xffc2c9).whitespace_nowrap())
                        .when_some(self.reason.as_deref(), |b, r| {
                            b.child(label(r, 10., 0xffe2e6).text_center().whitespace_normal())
                        }),
                )
            })
    }
}

pub(crate) fn drag_preview(
    cx: &mut App,
    desktop: &Entity<Desktop>,
    card: Option<usize>,
    width: f32,
    offset: Point<Pixels>,
) -> Entity<DragPreview> {
    drag_preview_with_state(cx, desktop, card, width, offset, true, None)
}

pub(crate) fn drag_preview_with_state(
    cx: &mut App,
    desktop: &Entity<Desktop>,
    card: Option<usize>,
    width: f32,
    offset: Point<Pixels>,
    usable: bool,
    reason: Option<String>,
) -> Entity<DragPreview> {
    cx.new(|_| DragPreview {
        desktop: desktop.clone(),
        card,
        width: width.clamp(68., 108.),
        offset,
        usable,
        reason,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lift {
    frame: usize,
    source: Source,
    card: Option<usize>,
    usable: bool,
}

pub(super) fn unusable_reason(
    catalog: &Catalog,
    view: &Value,
    source: Source,
    card: Option<usize>,
) -> String {
    use cardlab::cards::Kind;
    let phase = read(&view["phase"]);
    let turn = num(&view["turn"]);
    let viewer = num(&view["viewer"]).min(1);
    let board = &view["boards"][viewer];
    match phase {
        "choose_first" => return tr("请先选择先攻或后攻").into(),
        "bonus" => return tr("请先选择额外抽牌数量").into(),
        "search" => return tr("请先完成当前检索").into(),
        "promote" => {
            return if matches!(source, Source::Unit(_)) {
                tr("不能选择该宝可梦上场").into()
            } else {
                tr("请先选择替补宝可梦上场").into()
            };
        }
        "resolve" => return tr("请先完成当前效果结算").into(),
        "setup" => {
            return match source {
                Source::Hand(_) => match card.and_then(|id| catalog.cards.get(id)) {
                    Some(c) if matches!(c.kind, Kind::Pokemon(_)) && !c.basic() => {
                        tr("开局准备阶段只能放置基础宝可梦").into()
                    }
                    Some(c) if c.basic() => tr("场上宝可梦已满").into(),
                    _ => tr("开局准备阶段无法使用此牌").into(),
                },
                Source::Unit(_) => tr("开局准备阶段不能操作场上宝可梦").into(),
                _ => tr("开局准备阶段无法使用").into(),
            };
        }
        _ => {}
    }

    match source {
        Source::Hand(_) => {
            let Some(c) = card.and_then(|id| catalog.cards.get(id)) else {
                return tr("当前回合无法使用该卡牌").into();
            };
            let field_len = list(&board["field"]).len();
            let field_limit = num(&board["field_limit"]);
            match &c.kind {
                Kind::Pokemon(_) if c.basic() => {
                    if field_limit > 0 && field_len >= field_limit {
                        tr("备战区已满").into()
                    } else {
                        tr("当前无法放置该宝可梦").into()
                    }
                }
                Kind::Pokemon(_) => {
                    if turn <= 2 {
                        tr("双方各自第一回合不能进化").into()
                    } else {
                        tr("场上没有可进化的对应宝可梦，或本回合刚上场").into()
                    }
                }
                Kind::Energy(_) | Kind::Special(_) => {
                    if view["attached"] == true {
                        tr("本回合已经附着过能量").into()
                    } else if field_len == 0 {
                        tr("场上没有可附着能量的宝可梦").into()
                    } else {
                        tr("当前无法附着此能量").into()
                    }
                }
                Kind::Stadium(_) => {
                    if view["stadium_played"] == true {
                        tr("本回合已经放置过竞技场").into()
                    } else if let Some(active_id) = view["stadium"][1].as_u64()
                        && catalog
                            .cards
                            .get(active_id as usize)
                            .is_some_and(|s| s.name == c.name)
                    {
                        tr("场上已存在同名竞技场").into()
                    } else {
                        tr("当前无法放置竞技场").into()
                    }
                }
                Kind::Tool(_) => {
                    if field_len == 0 {
                        tr("场上没有可装备道具的宝可梦").into()
                    } else {
                        tr("当前没有可装备道具的宝可梦").into()
                    }
                }
                Kind::Trainer(t) if t.supporter() => {
                    if turn == 1 {
                        tr("先攻第一回合不能使用支援者").into()
                    } else if view["supported"] == true {
                        tr("本回合已经使用过支援者").into()
                    } else {
                        tr("当前不满足支援者使用条件").into()
                    }
                }
                Kind::Trainer(_) => {
                    if turn > 0 && num(&board["item_lock_until"]) >= turn {
                        tr("当前处于物品封锁状态").into()
                    } else {
                        tr("当前不满足使用条件").into()
                    }
                }
            }
        }
        Source::Unit(slot) => {
            if turn == 1 && slot == 0 {
                tr("先攻第一回合不能攻击，且当前无可用特性或撤退").into()
            } else {
                tr("该宝可梦当前无法行动").into()
            }
        }
        Source::Stadium => tr("当前无法使用该竞技场").into(),
        Source::Prize(_) => tr("当前不能领取这张奖赏卡").into(),
        Source::Choice { .. } => tr("当前无法选择该卡牌").into(),
    }
}

impl Session {
    pub(super) fn accepts(&self, target: Target) -> bool {
        self.dragging.is_some_and(|lift| {
            lift.usable
                && self
                    .choices(lift.frame, lift.source, target)
                    .next()
                    .is_some()
        })
    }

    pub(super) fn draggable<E: StatefulInteractiveElement + Styled + FluentBuilder>(
        &self,
        node: E,
        source: Source,
        card: Option<usize>,
        width: f32,
        cx: &mut Cx,
    ) -> E {
        if !self.human_turn() {
            return node;
        }
        let usable = self.can_drag(source);
        let lift = Lift {
            frame: self.cursor(),
            source,
            card,
            usable,
        };
        let desktop = cx.entity();
        node.cursor_grab()
            .when(self.dragging == Some(lift), |n| n.opacity(0.42))
            .on_drag(lift, move |lift, offset, _, cx| {
                let lift = *lift;
                let reason = (!lift.usable).then(|| {
                    let app = desktop.read(cx);
                    app.session
                        .as_ref()
                        .map(|s| {
                            unusable_reason(app.lib.c, &s.frame().view, lift.source, lift.card)
                        })
                        .unwrap_or_else(|| tr("当前回合无法使用该卡牌").into())
                });
                let release_reason = reason.clone();
                let view =
                    drag_preview_with_state(cx, &desktop, card, width, offset, lift.usable, reason);
                desktop.update(cx, |app, cx| {
                    if let Some(s) = &mut app.session {
                        s.stop_motion();
                        s.dragging = Some(lift);
                    }
                    cx.notify();
                    // This also covers an invalid drop, Escape and window exit.
                    cx.observe_release(&view, move |app, _, cx| {
                        let dismissed = if let Some(s) = &mut app.session
                            && s.dragging == Some(lift)
                        {
                            s.dragging = None;
                            true
                        } else {
                            false
                        };
                        if dismissed {
                            if !lift.usable {
                                let msg = release_reason
                                    .clone()
                                    .unwrap_or_else(|| tr("当前回合无法使用该卡牌").into());
                                app.show_drag_toast(
                                    ui_format!("无法使用：{msg}", "Cannot use: {msg}"),
                                    cx,
                                );
                            }
                            cx.notify();
                        }
                    })
                    .detach();
                });
                view
            })
    }

    pub(super) fn target(&self, node: Div, target: Target, cx: &mut Cx) -> Div {
        if !self.routes().iter().any(|r| r.target == target) {
            return node;
        }
        // Use an out-of-flow outline so no card moves when dragging starts.
        let edge = px(if target == Target::Hand { 0. } else { -3. });
        node.when(self.accepts(target), |n| {
            n.child(
                div()
                    .absolute()
                    .top(edge)
                    .left(edge)
                    .right(edge)
                    .bottom(edge)
                    .rounded(px(10.))
                    .border_2()
                    .border_color(rgb(USABLE_COLOR))
                    .bg(rgba(0x2ee89e1f))
                    .drag_over::<Lift>(|s, _, _, _| {
                        s.border_color(rgb(0xffe087)).bg(rgba(0xf9d36e66))
                    }),
            )
        })
        .on_drop(cx.listener(move |app, lift: &Lift, win, cx| {
            app.drop_card(*lift, target, win, cx);
        }))
    }

    pub(super) fn drag_hint(&self) -> Option<(String, u32)> {
        if let Some(lift) = self.dragging {
            if !lift.usable {
                return Some((
                    tr("该卡牌当前无法使用  ·  松开查看原因").into(),
                    UNUSABLE_COLOR,
                ));
            }
            return Some((tr("拖到高亮区松开  ·  Esc 取消").into(), USABLE_COLOR));
        }
        if self
            .routes()
            .iter()
            .any(|r| matches!(r.source, Source::Prize(_)))
        {
            Some((tr("把奖赏卡拖到手牌区").into(), skin().slate))
        } else if self
            .routes()
            .iter()
            .any(|r| matches!(r.source, Source::Choice { .. }))
        {
            Some((tr("请在上方弹层中选择卡牌").into(), USABLE_COLOR))
        } else if self.human_turn() {
            Some((tr("拖动出牌  ·  单击查看").into(), skin().slate))
        } else {
            None
        }
    }
}

impl Desktop {
    pub(super) fn show_drag_toast(&mut self, message: String, cx: &mut Cx) {
        self.drag_toast_token = self.drag_toast_token.wrapping_add(1);
        let token = self.drag_toast_token;
        self.drag_toast = Some((message, token));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2800))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app
                    .drag_toast
                    .as_ref()
                    .is_some_and(|(_, current)| *current == token)
                {
                    app.drag_toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn drop_card(&mut self, lift: Lift, target: Target, win: &mut Window, cx: &mut Cx) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        if self.modal.is_some() || self.page != Page::Match || s.dragging != Some(lift) {
            return;
        }
        if !lift.usable {
            let reason = unusable_reason(self.lib.c, &s.frame().view, lift.source, lift.card);
            s.dragging = None;
            self.show_drag_toast(ui_format!("无法使用：{reason}", "Cannot use: {reason}"), cx);
            cx.notify();
            return;
        }
        let actions: Vec<_> = s.choices(lift.frame, lift.source, target).collect();
        s.dragging = None;
        cx.notify();
        match actions.as_slice() {
            [] => {}
            [action] => self.dispatch(Cmd::DropAction(lift.frame, *action), win, cx),
            _ => {
                self.modal = Some(Modal::Drop {
                    frame: lift.frame,
                    actions,
                });
                self.stop_timer();
            }
        }
    }

    pub(crate) fn drop_actions(&self, frame: usize, actions: &[usize], cx: &mut Cx) -> Div {
        let mut body = scroll("drop-choices").gap(px(7.));
        if let Some(s) = &self.session {
            for &i in actions {
                let caption = &s.frame().labels[i];
                body = body.child(
                    hit(cx, Cmd::DropAction(frame, i))
                        .flex_shrink_0()
                        .w_full()
                        .child(
                            row()
                                .p(px(12.))
                                .gap(px(8.))
                                .rounded(px(8.))
                                .bg(rgb(skin().mint))
                                .hover(|h| h.bg(rgb(0x21466a)))
                                .child(
                                    bold(i18n::event(caption), 14., skin().ink)
                                        .flex_1()
                                        .whitespace_normal(),
                                )
                                .child(bold("›", 16., skin().teal)),
                        ),
                );
            }
        }
        col()
            .px_5()
            .pb_4()
            .h(px((actions.len() as f32 * 72. + 20.).min(440.)))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardlab::cards::Kind;
    use serde_json::json;

    #[test]
    fn unusable_reason_reports_setup_first_turn_and_turn_limits() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let c = lib.c;
        let supporter = c
            .cards
            .iter()
            .position(|card| matches!(card.kind, Kind::Trainer(t) if t.supporter()))
            .unwrap();
        let evo = c
            .cards
            .iter()
            .position(|card| matches!(card.kind, Kind::Pokemon(_)) && !card.basic())
            .unwrap();
        let energy = c
            .cards
            .iter()
            .position(|card| matches!(card.kind, Kind::Energy(_)))
            .unwrap();

        let setup_view =
            json!({"phase": "setup", "turn": 0, "viewer": 0, "boards": [{"field": []}, {}]});
        assert!(unusable_reason(c, &setup_view, Source::Hand(0), Some(evo)).contains("基础宝可梦"));
        assert!(unusable_reason(c, &setup_view, Source::Unit(0), Some(evo)).contains("开局准备"));

        let t1_view = json!({"phase": "main", "turn": 1, "viewer": 0, "boards": [{"field": [{}], "field_limit": 6}, {}]});
        assert!(
            unusable_reason(c, &t1_view, Source::Hand(0), Some(supporter)).contains("先攻第一回合")
        );
        assert!(
            unusable_reason(c, &t1_view, Source::Hand(0), Some(evo)).contains("第一回合不能进化")
        );
        assert!(unusable_reason(c, &t1_view, Source::Unit(0), None).contains("先攻第一回合"));

        let t3_view = json!({"phase": "main", "turn": 3, "viewer": 0, "attached": true, "supported": true, "boards": [{"field": [{}], "field_limit": 6}, {}]});
        assert!(
            unusable_reason(c, &t3_view, Source::Hand(0), Some(energy)).contains("已经附着过能量")
        );
        assert!(
            unusable_reason(c, &t3_view, Source::Hand(0), Some(supporter))
                .contains("已经使用过支援者")
        );
    }
}
