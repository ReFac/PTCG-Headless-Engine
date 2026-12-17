//! Desktop gestures choose a legal action index. They never mutate the board.
use super::*;
use gpui::{Pixels, Point, rgba};

pub(crate) struct DragPreview {
    desktop: Entity<Desktop>,
    card: Option<usize>,
    width: f32,
    offset: Point<Pixels>,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let face = match self.card {
            Some(id) => self.desktop.read(cx).face(id).held(self.width),
            None => self.desktop.read(cx).back(self.width, 0),
        };
        // GPUI uses the source's top left as the origin. Keep the cursor near
        // the corner of the preview, even when dragging from a wide list row.
        div()
            .relative()
            .left(self.offset.x - px(self.width * 0.23))
            .top(self.offset.y - px(self.width * 0.3))
            .font_family(Theme::global(cx).font_family.clone())
            .opacity(0.82)
            .child(face.shadow_lg())
    }
}

pub(crate) fn drag_preview(
    cx: &mut App,
    desktop: &Entity<Desktop>,
    card: Option<usize>,
    width: f32,
    offset: Point<Pixels>,
) -> Entity<DragPreview> {
    cx.new(|_| DragPreview {
        desktop: desktop.clone(),
        card,
        width: width.clamp(68., 108.),
        offset,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lift {
    frame: usize,
    source: Source,
}

impl Session {
    pub(super) fn accepts(&self, target: Target) -> bool {
        self.dragging.is_some_and(|lift| {
            self.choices(lift.frame, lift.source, target)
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
        if !self.can_drag(source) {
            return node;
        }
        let lift = Lift {
            frame: self.cursor(),
            source,
        };
        let desktop = cx.entity();
        node.cursor_grab()
            .when(self.dragging == Some(lift), |n| n.opacity(0.42))
            .on_drag(lift, move |lift, offset, _, cx| {
                let view = drag_preview(cx, &desktop, card, width, offset);
                let lift = *lift;
                desktop.update(cx, |app, cx| {
                    if let Some(s) = &mut app.session {
                        s.stop_motion();
                        s.dragging = Some(lift);
                    }
                    cx.notify();
                    // This also covers an invalid drop, Escape and window exit.
                    cx.observe_release(&view, move |app, _, cx| {
                        if let Some(s) = &mut app.session
                            && s.dragging == Some(lift)
                        {
                            s.dragging = None;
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
                    .border_color(rgb(0x60ffcb))
                    .bg(rgba(0x51ffc41a))
                    .drag_over::<Lift>(|s, _, _, _| {
                        s.border_color(rgb(0xffe087)).bg(rgba(0xf9d36e66))
                    }),
            )
        })
        .on_drop(cx.listener(move |app, lift: &Lift, win, cx| {
            app.drop_card(*lift, target, win, cx);
        }))
    }

    pub(super) fn drag_hint(&self) -> Option<&'static str> {
        if self.dragging.is_some() {
            Some("拖到高亮区松开  ·  Esc 取消")
        } else if self
            .routes()
            .iter()
            .any(|r| matches!(r.source, Source::Prize(_)))
        {
            Some("把奖赏卡拖到手牌区")
        } else if self
            .routes()
            .iter()
            .any(|r| matches!(r.source, Source::Choice { .. }))
        {
            Some("可拖动右侧候选卡")
        } else if !self.routes().is_empty() {
            Some("拖动出牌  ·  单击查看")
        } else {
            None
        }
    }
}

impl Desktop {
    fn drop_card(&mut self, lift: Lift, target: Target, win: &mut Window, cx: &mut Cx) {
        let Some(s) = self.session.as_mut() else {
            return;
        };
        if self.modal.is_some() || self.page != Page::Match || s.dragging != Some(lift) {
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
