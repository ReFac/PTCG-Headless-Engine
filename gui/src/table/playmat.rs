//! One mirrored tabletop. Every zone reads the current *observation*, including
//! in replay. Face-down cards are drawn from counts, never from hidden IDs.
use super::*;
use crate::card_face::energy_token;
use gpui::{Background, linear_color_stop, linear_gradient, rgba};

const SUBTLE: u32 = 0xb5c6db;
const RIM: u32 = 0xffffff36;
const DIVIDER: f32 = 24.;
const ROW_GAP: f32 = 8.;
const MAT_INSET: f32 = 11.;
const BENCH_GAP: f32 = 7.;

pub(super) struct Layout {
    pub(super) hand: f32,
    pub(super) sidebar: f32,
    height: f32,
    rail: f32,
    middle: f32,
    side: f32,
    active: f32,
    bench: f32,
}
impl Layout {
    /// Available bounds exclude the navigation, toolbar and outer margins.
    pub(super) fn fit(width: f32, height: f32) -> Self {
        let sidebar = (width * 0.3).clamp(306., 444.);
        let board = width - sidebar - INSPECTOR_GAP;
        let hand = ((height - 550.) * 0.10 + 70.)
            .clamp(68., 110.)
            .min((board - 72.) / 7.)
            .floor();
        let height = height - HAND_GAP - HAND_TRIM - hand / CARD_RATIO;
        let side = (height - DIVIDER) * 0.5 - MAT_INSET;
        let rail = (board * 0.158).clamp(110., 176.);
        let middle = board - rail * 2. - 2.;
        // Leave room for the active card's name, status and attachments, even in a tall window.
        let active = ((side - ROW_GAP) * 0.565 * CARD_RATIO)
            .min(middle * 0.19)
            .min(144.);
        let bench = ((side - ROW_GAP - active / CARD_RATIO) * CARD_RATIO).min(112.);
        Self {
            sidebar,
            hand,
            height,
            rail,
            middle,
            side,
            active,
            bench,
        }
    }
    fn flank(&self) -> f32 {
        (self.middle - self.active) * 0.5
    }
    fn bench_width(&self, n: usize) -> f32 {
        self.bench
            .min((self.middle - 18. - (n - 1) as f32 * BENCH_GAP) / n as f32)
    }
    fn prize_width(&self) -> f32 {
        ((self.side - 34.) / 3. * CARD_RATIO).min((self.rail - 24.) * 0.5)
    }
    fn pile_width(&self) -> f32 {
        ((self.side - 12.) * 0.5 * CARD_RATIO)
            .min(self.rail - 36.)
            .min(94.)
    }
    fn stadium_width(&self) -> f32 {
        (self.active * 0.74).clamp(49., 82.)
    }
}

fn shade(a: u32, b: u32, angle: f32) -> Background {
    linear_gradient(
        angle,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}
fn accent(seat: usize) -> u32 {
    if seat == 0 { 0x86f2d4 } else { 0xc8bcff }
}
fn card_box(width: f32) -> Div {
    col()
        .w(px(width))
        .h(px(width / CARD_RATIO))
        .flex_shrink_0()
        .rounded(px((width * 0.085).clamp(3., 10.)))
}
fn empty(width: f32) -> Div {
    card_box(width)
        .border_1()
        .border_color(rgba(RIM))
        .bg(rgba(0x04132332))
        .items_center()
        .justify_center()
}
// A plain geometric back, common to both seats and all face-down cards.
fn facets() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        |bounds, _, win, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let at = |x: f32, y: f32| {
                gpui::point(bounds.origin.x + px(w * x), bounds.origin.y + px(h * y))
            };
            for (sign, color) in [(-1., 0xffffff96), (1., 0xffffff49)] {
                let mut path = gpui::PathBuilder::fill();
                for dir in [-1., 1.] {
                    let point = |x: f32, y: f32| at(0.5 + sign * x, 0.5 + dir * y);
                    path.move_to(point(0.018, 0.01));
                    path.line_to(point(0.19, 0.01));
                    path.line_to(point(0.018, 0.168));
                    path.close();
                    path.move_to(point(0.016, 0.222));
                    path.line_to(point(0.248, 0.013));
                    path.line_to(point(0.281, 0.013));
                    path.line_to(point(0.016, 0.255));
                    path.close();
                    path.move_to(point(0.49, 0.485));
                    path.line_to(point(0.305, 0.485));
                    path.line_to(point(0.49, 0.345));
                    path.close();
                }
                if let Ok(path) = path.build() {
                    win.paint_path(path, rgba(color))
                }
            }
        },
    )
    .size_full()
}

pub(super) fn back(width: f32, seat: usize) -> Div {
    let (light, shadow) = if seat == 0 {
        (0x237d78, 0x10464c)
    } else {
        (0x695caa, 0x353268)
    };
    card_box(width)
        .border_1()
        .border_color(rgb(if seat == 0 { 0x68bcb2 } else { 0xa297db }))
        .bg(shade(light, shadow, 154.))
        .p(px((width * 0.068).clamp(2., 5.)))
        .child(
            col()
                .size_full()
                .rounded(px(3.))
                .border_1()
                .border_color(rgba(0xffffff4a))
                .items_center()
                .justify_center()
                .child(facets()),
        )
}

struct InPlay<'a> {
    unit: &'a Value,
    seat: usize,
    slot: usize,
    id: usize,
    hp: usize,
    remaining: usize,
}
impl<'a> InPlay<'a> {
    fn at(v: &'a Value, seat: usize, slot: usize) -> Option<Self> {
        let unit = &v["boards"][seat]["field"][slot];
        let id = list(&unit["stack"]).last()?.as_u64()? as usize;
        let hp = num(&v["max_hp"][seat][slot]);
        Some(Self {
            unit,
            seat,
            slot,
            id,
            hp,
            remaining: hp.saturating_sub(num(&unit["damage"])),
        })
    }
    fn condition(&self) -> String {
        let status = &self.unit["status"];
        let mut conditions = vec![];
        if status["poisoned"] == true {
            conditions.push("中毒")
        }
        if status["burned"] == true {
            conditions.push("灼伤")
        }
        match read(&status["special"]) {
            "Asleep" => conditions.push("睡眠"),
            "Paralyzed" => conditions.push("麻痹"),
            "Confused" => conditions.push("混乱"),
            _ => {}
        }
        conditions.join(" · ")
    }
    fn tools(&self) -> usize {
        usize::from(self.unit["tool"].is_number()) + list(&self.unit["extra_tools"]).len()
    }
    fn attached(&self) -> Cmd {
        Cmd::Zone(Zone::Unit(self.seat, self.slot))
    }
    fn health(&self) -> Div {
        let portion = (self.remaining as f32 / self.hp.max(1) as f32).min(1.);
        div()
            .h(px(4.))
            .flex_shrink_0()
            .rounded_full()
            .bg(rgba(0xffffff35))
            .child(
                div()
                    .w(relative(portion))
                    .h_full()
                    .rounded_full()
                    .bg(rgb(if portion <= 0.33 {
                        0xff9876
                    } else {
                        accent(self.seat)
                    })),
            )
    }
}

fn stadium_cards(v: &Value) -> Vec<usize> {
    let Some(left) = v["stadium"][1].as_u64() else {
        return vec![];
    };
    let mut ids = vec![left as usize];
    if let Some(right) = v["stadium_partner"].as_u64() {
        ids.push(right as usize)
    }
    ids
}

struct Field {
    active: Option<usize>,
    start: usize,
    places: usize,
}
impl Field {
    fn awaiting_promotion(b: &Value, outcome: &Value) -> bool {
        // A final knockout can leave the promotion flag set in the last frame.
        b["needs_promotion"] == true && outcome.is_null() && !list(&b["field"]).is_empty()
    }

    fn from_board(b: &Value) -> Self {
        let in_play = list(&b["field"]).len();
        let active = (in_play > 0 && b["needs_promotion"] != true).then_some(0);
        let start = usize::from(active.is_some());
        // Keep the whole row visible while a bench reduction is resolving.
        let places = num(&b["field_limit"])
            .saturating_sub(1)
            .max(in_play - start)
            .max(1);
        Self {
            active,
            start,
            places,
        }
    }
}

impl Desktop {
    fn prizes(&self, s: &Session, seat: usize, m: &Layout, cx: &mut Cx) -> Div {
        let b = &s.frame().view["boards"][seat];
        let n = num(&b["prize_count"]);
        let shown = list(&b["face_up_prizes"]);
        let claiming = seat == 0
            && s.routes()
                .iter()
                .any(|r| matches!(r.source, Source::Prize(_)));
        let w = m.prize_width();
        let mut cards = col().gap(px(4.)).flex_shrink_0();
        for y in 0..3 {
            let mut pair = row().gap(px(5.));
            for x in 0..2 {
                let slot = y * 2 + x;
                let face_up = shown
                    .iter()
                    .find(|p| num(&p[0]) == slot)
                    .map(|p| num(&p[1]));
                let card = if slot >= n {
                    empty(w)
                } else if let Some(id) = face_up {
                    let face = self.lib.face(id);
                    card_box(w)
                        .bg(rgb(WHITE))
                        .p(px(2.))
                        .child(face.art((w * 0.46).min(24.)).flex_1())
                        .child(bold(format!("#{}", slot + 1), 10., INK).text_center())
                } else {
                    back(w, seat)
                };
                let node = div()
                    .id(("prize", slot))
                    .when(face_up.is_some(), |d| {
                        d.cursor_pointer()
                            .hover(|h| h.opacity(0.78))
                            .on_click(cx.listener(move |app, _, win, cx| {
                                app.dispatch(Cmd::Zone(Zone::Prizes(seat)), win, cx)
                            }))
                    })
                    .child(card)
                    .when(
                        claiming && slot < n && !s.can_drag(Source::Prize(slot)),
                        |d| {
                            d.relative().child(
                                col()
                                    .absolute()
                                    .inset_0()
                                    .items_center()
                                    .justify_center()
                                    .bg(rgba(0x10263cd8))
                                    .rounded(px(5.))
                                    .child(bold("已选", 10., WHITE)),
                            )
                        },
                    );
                pair = pair.child(if seat == 0 && slot < n {
                    s.draggable(node, Source::Prize(slot), face_up, w, cx)
                } else {
                    node
                });
            }
            cards = cards.child(pair);
        }
        let header = row()
            .gap(px(5.))
            .child(bold("奖赏区", 12., SUBTLE))
            .child(bold(n.to_string(), 14., WHITE));
        col()
            .w(px(m.rail))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(header)
            .child(cards)
    }

    fn piles(&self, s: &Session, seat: usize, m: &Layout, cx: &mut Cx) -> Div {
        let b = &s.frame().view["boards"][seat];
        let deck_count = num(&b["deck_count"]);
        let discard = list(&b["discard"]);
        let w = m.pile_width();
        let mut stack = card_box(w).relative();
        if deck_count > 0 {
            for offset in [4., 2., 0.] {
                stack = stack.child(
                    div()
                        .absolute()
                        .top(px(offset))
                        .left(px(offset))
                        .child(back(w, seat)),
                );
            }
        } else {
            stack = stack.child(empty(w))
        }
        let caption = |name: &str, count: usize| {
            row()
                .absolute()
                .bottom(px(4.))
                .left(px(3.))
                .right(px(3.))
                .h(px(20.))
                .justify_center()
                .bg(rgba(0x0c1b31e8))
                .rounded(px(3.))
                .child(bold(
                    format!("{name} {count}"),
                    if w < 64. { 10. } else { 12. },
                    WHITE,
                ))
        };
        let deck = stack.child(caption("牌库", deck_count));
        let mut trash = if let Some(id) = discard.last().and_then(Value::as_u64) {
            let face = self.lib.face(id as usize);
            card_box(w)
                .relative()
                .bg(rgb(WHITE))
                .p(px(3.))
                .child(bold(face.name, 11., INK).truncate().flex_shrink_0())
                .child(face.art(w * 0.40).flex_1().mb(px(23.)))
        } else {
            empty(w).relative().child(bold("—", 15., SUBTLE))
        };
        trash = trash.child(caption("弃牌", discard.len()));
        let (deck, trash) = if seat == 0 {
            (
                s.target(deck, Target::Deck, cx),
                s.target(trash, Target::Discard, cx),
            )
        } else {
            (deck, trash)
        };
        let discard = hit(cx, Cmd::Zone(Zone::Discard(seat)))
            .hover(|s| s.opacity(0.8))
            .child(trash);
        let area = col()
            .w(px(m.rail))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(px(11.));
        if seat == 0 {
            area.child(deck).child(discard)
        } else {
            area.child(discard).child(deck)
        }
    }

    fn player_label(&self, s: &Session, seat: usize, m: &Layout, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let b = &v["boards"][seat];
        let acting = num(&v["actor"]) == seat && v["outcome"].is_null();
        let who = if self.human && seat == 0 {
            "玩家"
        } else {
            POLICIES[self.policy[seat]].1
        };
        let name = &self.lib.entries[self.lib.selected[seat]].name;
        let tone = accent(seat);
        let mut hand = row().gap(px(8.)).child(label(
            format!("手牌 {} 张", num(&b["hand_count"])),
            12.,
            SUBTLE,
        ));
        if Zone::has_public(b) {
            hand = hand.child(
                hit(cx, Cmd::Zone(Zone::Public(seat)))
                    .hover(|h| h.opacity(0.7))
                    .child(bold("公开 ›", 12., tone)),
            );
        }
        col()
            .w(px(m.flank()))
            .flex_shrink_0()
            .pl(px(m.stadium_width() + 15.))
            .pr(px(12.))
            .justify_center()
            .gap(px(4.))
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        bold(format!("0{}", seat + 1), 11., NAV)
                            .rounded(px(4.))
                            .bg(rgb(tone))
                            .px(px(5.))
                            .py(px(2.)),
                    )
                    .child(bold(who, 14., WHITE).truncate())
                    .when(acting, |d| {
                        if m.flank() - m.stadium_width() >= 170. {
                            d.child(
                                bold("行动中", 10., NAV)
                                    .px(px(4.))
                                    .rounded(px(4.))
                                    .bg(rgb(tone))
                                    .whitespace_nowrap(),
                            )
                        } else {
                            d.child(div().size(px(7.)).rounded_full().bg(rgb(tone)))
                        }
                    }),
            )
            .child(label(name, 12., SUBTLE).truncate())
            .child(hand)
    }

    fn active_info(&self, unit: Option<&InPlay>, m: &Layout, cx: &mut Cx) -> Div {
        let box_ = col()
            .w(px(m.flank()))
            .flex_shrink_0()
            .pl(px(16.))
            .pr(px(8.))
            .justify_center();
        let Some(u) = unit else { return box_ };
        let tone = accent(u.seat);
        let condition = u.condition();
        let energy = ids(&u.unit["energy"]);
        let mut attachments = hit(cx, u.attached())
            .flex()
            .gap(px(3.))
            .items_center()
            .flex_shrink_0()
            .rounded(px(5.))
            .px(px(5.))
            .py(px(3.))
            .bg(rgba(0xffffff14))
            .hover(|h| h.bg(rgba(0xffffff27)))
            .child(bold(format!("能量 {}", energy.len()), 11., WHITE));
        let limit = if m.flank() > 235. { 4 } else { 2 };
        for &i in energy.iter().take(limit) {
            let ix = &self.lib.index;
            let key = if ix.element(i).is_empty() {
                ix.subtype(i)
            } else {
                ix.element(i)
            };
            attachments = attachments.child(energy_token(key, 15.));
        }
        if energy.len() > limit {
            attachments = attachments.child(label("…", 10., SUBTLE))
        }
        attachments = attachments
            .child(label(format!("  道具 {}  ›", u.tools()), 11., WHITE).whitespace_nowrap());
        let max_info_width = (m.flank() - 28.).min(222.);
        let info = col()
            .w(px(max_info_width))
            .gap(px(if m.active < 80. { 3. } else { 5. }))
            .child(
                row()
                    .gap(px(6.))
                    .child(bold("战斗位", 12., tone))
                    .when(!condition.is_empty(), |d| {
                        d.child(bold(condition, 11., 0xffc77f))
                    }),
            )
            .child(
                row()
                    .gap(px(4.))
                    .child(
                        bold(&self.lib.c.cards[u.id].name, 14., WHITE)
                            .truncate()
                            .flex_1(),
                    )
                    .child(
                        bold(format!("HP {}/{}", u.remaining, u.hp), 12., tone).whitespace_nowrap(),
                    ),
            )
            .child(u.health())
            .child(row().child(attachments));
        box_.child(info)
    }

    fn active_row(&self, s: &Session, seat: usize, field: &Field, m: &Layout, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let active = field.active.and_then(|slot| InPlay::at(v, seat, slot));
        let mut slot = col()
            .relative()
            .flex_shrink_0()
            .w(px(m.active))
            .h(px(m.active / CARD_RATIO))
            .justify_center()
            .items_center();
        if let Some(u) = &active {
            let card = hit(cx, Cmd::Detail(u.id))
                .id(("active", seat))
                .hover(|s| s.opacity(0.82))
                .child(self.lib.face(u.id).held(m.active));
            slot = slot.child(if seat == 0 {
                s.draggable(card, Source::Unit(u.slot), Some(u.id), m.active, cx)
            } else {
                card
            });
            slot = s.target(slot, Target::Unit(seat, u.slot), cx);
        } else {
            slot = slot.child(
                empty(m.active)
                    .gap(px(4.))
                    .child(bold("战斗位", 13., accent(seat)))
                    .when(
                        Field::awaiting_promotion(&v["boards"][seat], &v["outcome"]),
                        |d| d.child(label("待换上", 11., WHITE)),
                    ),
            );
            slot = s.target(slot, Target::Active(seat), cx);
        }
        row()
            .w_full()
            .justify_center()
            .child(self.player_label(s, seat, m, cx))
            .child(slot)
            .child(self.active_info(active.as_ref(), m, cx))
    }

    fn reserve(&self, s: &Session, u: &InPlay, width: f32, cx: &mut Cx) -> Div {
        let face = self.lib.face(u.id);
        let energy = list(&u.unit["energy"]).len();
        let tools = u.tools();
        let ink = if u.remaining < u.hp { DANGER } else { INK };
        let narrow = width < 63.;
        let font = if narrow { 10. } else { 11. };
        let hp = if width < 54. {
            format!("{} HP", u.remaining)
        } else {
            format!("{}/{}", u.remaining, u.hp)
        };
        let title = hit(cx, Cmd::Detail(u.id))
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .hover(|h| h.opacity(0.78))
            .child(
                bold(face.name, font, INK)
                    .truncate()
                    .line_height(px(15.))
                    .flex_shrink_0(),
            )
            .child(
                face.art(((width / CARD_RATIO - 56.) * 0.65).clamp(9., 37.))
                    .min_h_0()
                    .flex_1(),
            )
            .child(
                bold(hp, font, ink)
                    .line_height(px(14.))
                    .text_center()
                    .whitespace_nowrap(),
            );
        let title = if u.seat == 0 {
            s.draggable(title, Source::Unit(u.slot), Some(u.id), width, cx)
        } else {
            title
        };
        let gear = hit(cx, u.attached())
            .flex()
            .items_center()
            .justify_center()
            .gap(px(2.))
            .h(px(15.))
            .flex_shrink_0()
            .bg(rgba(0xffffffba))
            .rounded(px(3.))
            .hover(|d| d.bg(rgb(WHITE)))
            .child(bold(
                if width > 73. {
                    format!("能量 {energy}")
                } else {
                    format!("能{energy}")
                },
                10.,
                SLATE,
            ))
            .when(tools > 0, |d| {
                d.child(sigils::emblem("道具", 10., PURPLE)).child(bold(
                    tools.to_string(),
                    10.,
                    PURPLE,
                ))
            })
            .when(!narrow, |d| d.child(label("›", 11., SLATE)));
        face.frame(false)
            .w(px(width))
            .h(px(width / CARD_RATIO))
            .flex_shrink_0()
            .child(face.paper(false).px(px(2.)).child(title).child(gear))
    }

    fn bench_row(&self, s: &Session, seat: usize, field: &Field, m: &Layout, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let width = m.bench_width(field.places);
        let mut row_ = row()
            .gap(px(BENCH_GAP))
            .items_center()
            .justify_center()
            .w_full()
            .flex_shrink_0();
        for i in 0..field.places {
            let mut place = col().id(("bench", i)).relative().flex_shrink_0();
            if let Some(unit) = InPlay::at(v, seat, field.start + i) {
                let card = self.reserve(s, &unit, width, cx).relative();
                place = place
                    .child(s.target(card, Target::Unit(seat, unit.slot), cx))
                    .child(
                        bold((i + 1).to_string(), 10., NAV)
                            .absolute()
                            .top(px(-3.))
                            .right(px(-3.))
                            .bg(rgb(accent(seat)))
                            .rounded(px(4.))
                            .px(px(3.)),
                    );
            } else {
                let card = empty(width)
                    .relative()
                    .child(bold(format!("{:02}", i + 1), 14., 0x91a6bf))
                    .child(label("备战", 10., 0x9aaec2));
                place = place.child(if seat == 0 {
                    s.target(card, Target::Bench, cx)
                } else {
                    card
                });
            }
            row_ = row_.child(place);
        }
        row_
    }

    fn half(&self, s: &Session, seat: usize, m: &Layout, cx: &mut Cx) -> impl IntoElement {
        let v = &s.frame().view;
        let b = &v["boards"][seat];
        let field = Field::from_board(b);
        let bench = self.bench_row(s, seat, &field, m, cx);
        let active = self.active_row(s, seat, &field, m, cx);
        let middle = col()
            .flex_1()
            .h_full()
            .items_center()
            .justify_center()
            .gap(px(ROW_GAP));
        let prizes = self.prizes(s, seat, m, cx);
        let piles = self.piles(s, seat, m, cx);
        let rail = || div().h_full().w(px(1.)).bg(rgba(0xffffff1c));
        let row_ = row()
            .id(("half", seat))
            .w_full()
            .h(px(m.side))
            .flex_shrink_0();
        if seat == 0 {
            row_.child(prizes)
                .child(rail())
                .child(middle.child(active).child(bench))
                .child(rail())
                .child(piles)
        } else {
            row_.child(piles)
                .child(rail())
                .child(middle.child(bench).child(active))
                .child(rail())
                .child(prizes)
        }
    }

    fn stadium(&self, s: &Session, m: &Layout, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let w = m.stadium_width();
        let cards = stadium_cards(v);
        let paired = cards.len() == 2;
        let card_width = if paired { (w - 3.) * 0.5 } else { w };
        let height = card_width / CARD_RATIO + if paired { 22. } else { 0. };
        let dock = col()
            .absolute()
            .left(px(m.rail + 6.))
            .top(px((m.height - height) * 0.5))
            .w(px(w))
            .bg(rgb(0x18354a))
            .rounded(px(6.));
        if cards.is_empty() {
            let empty_dock = dock.child(empty(w).border_color(rgba(0x89adc683)).child(bold(
                "竞技场",
                11.,
                SUBTLE,
            )));
            return s.target(empty_dock, Target::Stadium, cx);
        }
        let mut strip = row().gap(px(3.));
        for (slot, id) in cards.into_iter().enumerate() {
            let face = self.lib.face(id);
            let mut card = card_box(card_width).p(px(2.)).bg(rgb(0xd2f3e3));
            if paired {
                card = card.child(face.art(card_width * 0.38).flex_1()).child(
                    bold(if slot == 0 { "左" } else { "右" }, 10., TEAL)
                        .line_height(px(12.))
                        .text_center(),
                );
            } else {
                card = card
                    .child(bold("竞技场", 10., TEAL).text_center())
                    .child(face.art((w * 0.43).min(32.)).flex_1())
                    .child(
                        bold(face.name, 11., INK)
                            .line_clamp(2)
                            .line_height(px(13.))
                            .text_center(),
                    );
            }
            let card = hit(cx, Cmd::Detail(id))
                .id(("venue", slot))
                .hover(|d| d.opacity(0.85))
                .child(card);
            strip = strip.child(s.draggable(card, Source::Stadium, Some(id), card_width, cx));
        }
        let dock = dock.child(strip).when(paired, |d| {
            d.child(
                bold("竞技场", 11., SUBTLE)
                    .text_center()
                    .line_height(px(22.)),
            )
        });
        s.target(dock, Target::Stadium, cx)
    }

    pub(super) fn mat(&self, s: &Session, m: &Layout, cx: &mut Cx) -> Div {
        let line = || div().h(px(1.)).flex_1().bg(rgba(RIM));
        let center = row()
            .flex_shrink_0()
            .gap(px(8.))
            .h(px(DIVIDER))
            .child(line())
            .child(bold("VS", 11., 0xd0d9e8).text_center())
            .child(line());
        col()
            .relative()
            .rounded(px(14.))
            .overflow_hidden()
            .w_full()
            .flex_shrink_0()
            .h(px(m.height))
            .py(px(MAT_INSET))
            .bg(shade(0x2e3256, 0x114744, 173.))
            .child(self.half(s, 1, m, cx))
            .child(center)
            .child(self.half(s, 0, m, cx))
            .child(self.stadium(s, m, cx))
            .when(s.accepts(Target::Play), |mat| {
                let w = (m.middle - 2. * m.stadium_width() - 32.).min(310.);
                let zone = row()
                    .absolute()
                    .left(px(m.rail + 1. + (m.middle - w) * 0.5))
                    .top(px(m.height * 0.5 - 26.))
                    .w(px(w))
                    .h(px(52.))
                    .rounded(px(9.))
                    .bg(rgb(0x0c4e50))
                    .justify_center()
                    .child(bold("松开使用", 16., WHITE));
                mat.child(s.target(zone, Target::Play, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mirrored_zones_fit_at_minimum_and_large_window_sizes() {
        for (width, height) in [
            (1080., 680.),
            (1080., 1000.),
            (1280., 720.),
            (1440., 900.),
            (1920., 1080.),
            (2560., 1440.),
        ] {
            for notice in [0., 45.] {
                let available = height - 127. - notice;
                let m = Layout::fit(width - 24., available);
                let total = m.height + HAND_GAP + HAND_TRIM + m.hand / CARD_RATIO;
                assert!((total - available).abs() < 0.01);
                assert!((m.flank() * 2. + m.active - m.middle).abs() < 0.01);
                assert!(m.flank() - m.stadium_width() > 100.);
                assert!(3. * m.prize_width() / CARD_RATIO + 33. <= m.side);
                assert!(2. * m.pile_width() / CARD_RATIO + 11. <= m.side);
                for slots in [3, 5, 8] {
                    let bench = m.bench_width(slots);
                    let row = bench * slots as f32 + BENCH_GAP * (slots - 1) as f32;
                    assert!(bench > 0. && row <= m.middle);
                    assert!((m.active + bench) / CARD_RATIO + ROW_GAP <= m.side + 0.01);
                }
            }
        }
    }

    #[test]
    fn vacant_active_slot_preserves_the_entire_bench_during_promotion_and_reduction() {
        let board = |count, limit, promote| {
            Field::from_board(&json!({
                "field": vec![json!({}); count],
                "field_limit": limit,
                "needs_promotion": promote
            }))
        };
        for (count, limit, promote, active, start, places) in [
            (0, 6, false, None, 0, 5),
            (6, 6, false, Some(0), 1, 5),
            (5, 6, true, None, 0, 5),
            (4, 4, false, Some(0), 1, 3),
            (6, 9, false, Some(0), 1, 8),
            (9, 6, false, Some(0), 1, 8),
            (8, 4, true, None, 0, 8),
        ] {
            let field = board(count, limit, promote);
            assert_eq!(
                (field.active, field.start, field.places),
                (active, start, places)
            );
        }
    }

    #[test]
    fn promotion_hint_requires_a_replacement_and_a_live_game() {
        let board = json!({"needs_promotion": true, "field": [{"stack": [2]}]});
        assert!(Field::awaiting_promotion(&board, &Value::Null));
        assert!(!Field::awaiting_promotion(&board, &json!({"winner":1})));
        let empty = json!({"needs_promotion": true, "field": []});
        assert!(!Field::awaiting_promotion(&empty, &Value::Null));
    }

    #[test]
    fn stadium_dock_keeps_the_order_of_individually_inspectable_halves() {
        assert!(stadium_cards(&json!({"stadium": null})).is_empty());
        assert_eq!(stadium_cards(&json!({"stadium": [0, 12]})), [12]);
        assert_eq!(
            stadium_cards(&json!({"stadium": [1, 12], "stadium_partner": 3})),
            [12, 3]
        );
    }
}
