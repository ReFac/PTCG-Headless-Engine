//! One mirrored tabletop. Every zone reads the current *observation*, including
//! in replay. Face-down cards are drawn from counts, never from hidden IDs.
mod geometry;
use super::*;
use crate::card_face::energy_token;
use gpui::{
    Background, BoxShadow, PathBuilder, canvas, linear_color_stop, linear_gradient, point,
    relative, rgba,
};

const SUBTLE: u32 = 0xc1d3ef;
const NIGHT: u32 = 0x09162c;
const CARD_TEXT: u32 = 0x14263e;
const DIVIDER: f32 = 24.;
const ROW_GAP: f32 = 8.;
const MAT_INSET: f32 = 11.;
const BENCH_GAP: f32 = 7.;
const PILE_GAP: f32 = 11.;
const STADIUM_INSET: f32 = 6.;
const STADIUM_CAPTION: f32 = 22.;
const BACK_INSET: f32 = 8.;
const BACK_MIN_ROOM: f32 = 89.;
const BACK_CAPTION: f32 = 16.;
const BACK_GAP: f32 = 3.;
const BACK_DROP: f32 = 6.;
pub(super) const HAND_PADDING: f32 = 12.;
pub(super) const HAND_HEADER: f32 = 24.;

pub(super) fn hand_lift(j: usize, count: usize) -> f32 {
    let distance = (2. * j as f32 + 1. - count as f32) / count as f32;
    (4. + 8. * distance * distance).round()
}

pub(super) struct Layout {
    pub(super) hand: f32,
    pub(super) bottom: usize,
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
    pub(super) fn fit(width: f32, height: f32, inspector: bool) -> Self {
        let sidebar = if inspector {
            (width * 0.25).clamp(292., 370.)
        } else {
            0.
        };
        let board = if inspector {
            width - sidebar - INSPECTOR_GAP
        } else {
            width
        };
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
            bottom: 0,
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
    pub(super) fn board_width(&self) -> f32 {
        self.middle + 2. * self.rail + 2.
    }
    fn flank(&self) -> f32 {
        (self.middle - self.active) * 0.5
    }
    fn label_width(&self) -> f32 {
        (self.flank() - self.stadium_width() - 25.).min(196.)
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
    colors(seat).0
}

fn tint(seat: usize, alpha: u32) -> gpui::Rgba {
    rgba(accent(seat) << 8 | alpha)
}

fn paint(win: &mut Window, path: PathBuilder, color: impl Into<Background>) {
    if let Ok(path) = path.build() {
        win.paint_path(path, color);
    }
}

// The court markings follow the two live card rows, including on a resized
// board. This canvas sits behind the interactive zones and carries no hitboxes.
fn court(m: &Layout, grid_visible: bool) -> impl IntoElement + use<> {
    let bottom = m.bottom;
    let rail = m.rail;
    let radius = m.active * 1.33;
    canvas(
        |_, _, _| (),
        move |bounds, _, win, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let pos = |x: f32, y: f32| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            let (cx, cy) = (w * 0.5, h * 0.5);

            // A low-contrast hexagonal floor. Each edge is drawn just once.
            let size = (h / 15.).clamp(25., 48.);
            let pitch = size * 3_f32.sqrt();
            let mut grid = PathBuilder::stroke(px(0.9));
            for y in 0..=(h / (1.5 * size)).ceil() as usize {
                for x in 0..=(w / pitch).ceil() as usize {
                    let x = (x as f32 + (y % 2) as f32 * 0.5) * pitch;
                    let y = y as f32 * 1.5 * size;
                    grid.move_to(pos(x - pitch * 0.5, y - size * 0.5));
                    grid.line_to(pos(x - pitch * 0.5, y + size * 0.5));
                    grid.line_to(pos(x, y + size));
                    grid.line_to(pos(x + pitch * 0.5, y + size * 0.5));
                }
            }
            if grid_visible {
                paint(win, grid, rgba(0x99c8ff12));
            }

            for (seat, side) in [(0, 1.), (1, -1.)] {
                let mut tracks = PathBuilder::stroke(px(1.2));
                let mut markers = PathBuilder::stroke(px(3.));
                let mut lights = PathBuilder::fill();
                for dir in [-1., 1.] {
                    let at = |x: f32, y: f32| pos(cx + x * dir, cy + y * side);
                    let edge = cx - rail;
                    tracks.move_to(at(23., 1.5));
                    tracks.line_to(at(edge - 24., 1.5));
                    tracks.line_to(at(edge, 25.5));
                    tracks.line_to(at(edge, cy - 12.));
                    tracks.line_to(at(cx - 16., cy - 12.));
                    for i in 0..3 {
                        let x = 30. + i as f32 * 8.;
                        lights.move_to(at(x, 4.));
                        lights.line_to(at(x + 5., 4.));
                        lights.line_to(at(x + 1., 9.));
                        lights.line_to(at(x - 4., 9.));
                        lights.close();
                    }
                    // Luminous rails frame the prize and deck columns.
                    markers.move_to(at(cx - 2., cy * 0.25));
                    markers.line_to(at(cx - 2., cy * 0.75));
                }
                let polar = |r: f32, angle: f32| {
                    let (sin, cos) = angle.to_radians().sin_cos();
                    pos(cx + cos * r, cy + side * sin * r)
                };
                for r in [radius, radius + 8.] {
                    tracks.move_to(polar(r, 3.));
                    tracks.arc_to(
                        point(px(r), px(r)),
                        px(0.),
                        false,
                        seat == 0,
                        polar(r, 177.),
                    );
                }
                for deg in [8., 58., 102., 152.] {
                    markers.move_to(polar(radius, deg));
                    markers.arc_to(
                        point(px(radius), px(radius)),
                        px(0.),
                        false,
                        seat == 0,
                        polar(radius, deg + 20.),
                    );
                }
                let seat = seat ^ bottom;
                paint(win, tracks, tint(seat, 0x58));
                paint(win, markers, tint(seat, 0x9c));
                paint(win, lights, tint(seat, 0xdd));
            }
        },
    )
    .absolute()
    .inset_0()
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
        .border_color(rgba(0xb2d6ff4f))
        .bg(rgba(0x070f2382))
        .items_center()
        .justify_center()
}

// The same compass rose for every hidden card. Only the seat affects its colour.
fn facets(seat: usize) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, win, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let at =
                |x: f32, y: f32| point(bounds.origin.x + px(w * x), bounds.origin.y + px(h * y));
            let mut rims = PathBuilder::stroke(px(1.));
            let mut bright = PathBuilder::fill();
            let mut dark = PathBuilder::fill();
            for dx in [-1., 1.] {
                for dy in [-1., 1.] {
                    let p = |x: f32, y: f32| at(0.5 + dx * x, 0.5 + dy * y);
                    rims.move_to(p(0., 0.33));
                    rims.line_to(p(0.4, 0.12));
                    rims.line_to(p(0.4, 0.));
                    rims.move_to(p(0.2, 0.46));
                    rims.line_to(p(0.46, 0.46));
                    rims.line_to(p(0.46, 0.29));
                    let (left, right) = if dx == dy {
                        (&mut bright, &mut dark)
                    } else {
                        (&mut dark, &mut bright)
                    };
                    left.add_polygon(&[p(0., 0.), p(0., 0.27), p(0.09, 0.065)], true);
                    right.add_polygon(&[p(0., 0.), p(0.09, 0.065), p(0.30, 0.)], true);
                    right.add_polygon(&[p(0.42, 0.43), p(0.42, 0.35), p(0.3, 0.43)], true);
                }
            }
            paint(win, rims, tint(seat, 0xac));
            paint(win, bright, shade(0xffffff, 0xc3dafa, 137.));
            paint(win, dark, rgb(accent(seat)));
        },
    )
    .size_full()
}

pub(crate) fn card_back(width: f32, seat: usize, photo: Option<art_mod::Photo>) -> Div {
    // Only the selected sleeve and seat are inputs. Never use a hidden card ID.
    let native = original_back(width, seat);
    let Some(photo) = photo else {
        return native;
    };
    let radius = (width * 0.055).clamp(2., 10.);
    card_box(width)
        .rounded(px(radius))
        .child(photo.or(native, gpui::ObjectFit::Cover, radius))
}

fn original_back(width: f32, seat: usize) -> Div {
    let (light, shadow) = if seat == 0 {
        (0x126299, 0x0d244c)
    } else {
        (0x993757, 0x361840)
    };
    card_box(width)
        .border_1()
        .border_color(tint(seat, 0xd0))
        .bg(shade(light, shadow, 155.))
        .p(px((width * 0.055).clamp(1., 5.)))
        .child(
            col()
                .size_full()
                .rounded(px(3.))
                .border_1()
                .border_color(rgba(0xffffff50))
                .bg(shade(shadow, light, 158.))
                .child(facets(seat)),
        )
}

pub(crate) struct InPlay<'a> {
    pub(crate) unit: &'a Value,
    seat: usize,
    slot: usize,
    pub(crate) id: usize,
    pub(crate) hp: usize,
    pub(crate) remaining: usize,
}
impl<'a> InPlay<'a> {
    pub(crate) fn at(v: &'a Value, seat: usize, slot: usize) -> Option<Self> {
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
    pub(crate) fn condition(&self) -> String {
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
        conditions
            .into_iter()
            .map(tr)
            .collect::<Vec<_>>()
            .join(" · ")
    }
    fn tools(&self) -> usize {
        usize::from(self.unit["tool"].is_number()) + list(&self.unit["extra_tools"]).len()
    }
    fn attached(&self) -> Cmd {
        Cmd::Zone(Zone::Unit(self.seat, self.slot))
    }
    pub(crate) fn equipment(&self) -> (Vec<usize>, Vec<usize>) {
        let mut tools = ids(&self.unit["extra_tools"]);
        if let Some(id) = self.unit["tool"].as_u64() {
            tools.insert(0, id as usize);
        }
        (ids(&self.unit["energy"]), tools)
    }
    pub(crate) fn health(&self) -> Div {
        let portion = (self.remaining as f32 / self.hp.max(1) as f32).min(1.);
        let fill = if portion <= 0.25 {
            shade(0xff5435, 0xff9267, 90.)
        } else if portion <= 0.5 {
            shade(0xff982d, skin().gold, 90.)
        } else {
            shade(0x2ce0a8, 0xa3f9a6, 90.)
        };
        div()
            .h(px(6.))
            .flex_shrink_0()
            .rounded_full()
            .bg(rgba(0xb3c6e63b))
            .child(div().w(relative(portion)).h_full().rounded_full().bg(fill))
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
                    let face = self.face(id);
                    card_box(w)
                        .bg(rgb(WHITE))
                        .p(px(2.))
                        .child(face.portrait((w * 0.46).min(24.)).flex_1())
                        .child(bold(format!("#{}", slot + 1), 10., CARD_TEXT).text_center())
                } else {
                    self.back(w, seat)
                };
                let node = div()
                    .id(("prize", slot))
                    .when_some(face_up.filter(|_| slot < n), |d, id| {
                        d.card_tip(id, cx)
                            .cursor_pointer()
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
                    let usable_prize = s.can_drag(Source::Prize(slot));
                    let node = node.when(claiming && usable_prize, |d| {
                        d.rounded(px(6.)).border_2().border_color(rgb(USABLE_COLOR))
                    });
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
            .child(bold(n.to_string(), 14., accent(seat)).line_height(px(18.)));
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
                        .child(self.back(w, seat)),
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
                .gap(px(4.))
                .child(bold(name, if w < 64. { 10. } else { 12. }, WHITE))
                .child(bold(
                    count.to_string(),
                    if w < 64. { 11. } else { 13. },
                    accent(seat),
                ))
        };
        let deck = stack.child(caption("牌库", deck_count));
        let mut trash = if let Some(id) = discard.last().and_then(Value::as_u64) {
            let face = self.face(id as usize);
            card_box(w)
                .relative()
                .bg(rgb(WHITE))
                .p(px(3.))
                .child(bold(face.name, 11., CARD_TEXT).truncate().flex_shrink_0())
                .child(face.portrait(w * 0.40).flex_1().mb(px(23.)))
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
            .id((
                "discard",
                discard
                    .last()
                    .and_then(Value::as_u64)
                    .map_or(0, |id| id as usize + 1),
            ))
            .when_some(discard.last().and_then(Value::as_u64), |d, id| {
                d.card_tip(id as usize, cx)
            })
            .hover(|s| s.opacity(0.8))
            .child(trash);
        let area = col()
            .w(px(m.rail))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(px(PILE_GAP));
        if seat == m.bottom {
            area.child(deck).child(discard)
        } else {
            area.child(discard).child(deck)
        }
    }

    fn player_label(&self, s: &Session, seat: usize, m: &Layout, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let b = &v["boards"][seat];
        let acting = num(&v["actor"]) == seat && v["outcome"].is_null();
        let who = &s.names[seat];
        let name = if self.mode == Mode::Pair && seat == 1 {
            "联机对手"
        } else {
            &s.decks[seat]
        };
        let tone = accent(seat);
        let mut hand = row()
            .gap(px(6.))
            .child(label("手牌", 12., SUBTLE))
            .child(bold(num(&b["hand_count"]).to_string(), 13., WHITE));
        if Zone::has_public(b) {
            hand = hand.child(
                hit(cx, Cmd::Zone(Zone::Public(seat)))
                    .hover(|h| h.opacity(0.7))
                    .child(bold("公开 ›", 12., tone)),
            );
        }
        let title = row()
            .gap(px(5.))
            .child(
                bold(format!("0{}", seat + 1), 12., NIGHT)
                    .rounded(px(4.))
                    .bg(rgb(tone))
                    .px(px(5.))
                    .line_height(px(20.))
                    .flex_shrink_0(),
            )
            .child(bold(who, 14., WHITE).truncate())
            .when(acting, |d| {
                if m.label_width() >= 184. {
                    d.child(
                        bold("行动中", 10., skin().gold)
                            .px(px(4.))
                            .rounded(px(4.))
                            .bg(rgba(0xffc74720))
                            .whitespace_nowrap(),
                    )
                } else {
                    d.child(div().size(px(7.)).rounded_full().bg(rgb(skin().gold)))
                }
            });
        col()
            .w(px(m.flank()))
            .flex_shrink_0()
            .pl(px(m.stadium_width() + 15.))
            .pr(px(10.))
            .items_end()
            .justify_center()
            .child(
                col()
                    .w(px(m.label_width()))
                    .gap(px(3.))
                    .px(px(9.))
                    .py(px(6.))
                    .border_l_2()
                    .border_color(if acting { rgb(skin().gold) } else { rgb(tone) })
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(rgba(0x071633eb), 0.),
                        linear_color_stop(rgba(0x071633b0), 1.),
                    ))
                    .child(title)
                    .child(label(name, 12., SUBTLE).truncate())
                    .child(hand),
            )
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
        let caption = if condition.is_empty() {
            bold("战斗位", 11., tone)
        } else {
            bold(condition, 11., 0xffc77f)
        };
        let energy = ids(&u.unit["energy"]);
        let mut attachments = hit(cx, u.attached())
            .unit_tip(u.seat, u.slot, cx)
            .flex()
            .gap(px(3.))
            .items_center()
            .flex_shrink_0()
            .rounded(px(5.))
            .px(px(5.))
            .py(px(3.))
            .bg(rgba(0xffffff14))
            .hover(|h| h.bg(rgba(0xffffff27)))
            .child(bold(
                ui_format!("能量 {}", "Energy {}", energy.len()),
                11.,
                WHITE,
            ));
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
        attachments = attachments.child(
            label(
                ui_format!("  道具 {}  ›", "  Tool {}  ›", u.tools()),
                11.,
                WHITE,
            )
            .whitespace_nowrap(),
        );
        let max_info_width = (m.flank() - 24.).min(242.);
        let info = col()
            .w(px(max_info_width))
            .gap(px(if m.active < 80. { 2. } else { 4. }))
            .rounded(px(8.))
            .px(px(9.))
            .py(px(if m.active < 80. { 3. } else { 7. }))
            .bg(rgba((skin().nav << 8) | 0xd4))
            .child(
                row()
                    .justify_between()
                    .gap(px(4.))
                    .child(caption.truncate())
                    .child(
                        bold(format!("HP {}/{}", u.remaining, u.hp), 12., WHITE)
                            .whitespace_nowrap()
                            .flex_shrink_0(),
                    ),
            )
            .child(bold(&self.lib.c.cards[u.id].name, 14., WHITE).truncate())
            .child(u.health())
            .child(row().child(attachments));
        box_.child(info)
    }

    // Stack public attachments over the card edges. The middle stays free for
    // dragging, while each strip opens the complete equipment list.
    fn stack_gear(&self, u: &InPlay, width: f32, active: bool, cx: &mut Cx) -> Div {
        let (energy, tools) = u.equipment();
        let h = width / CARD_RATIO;
        let mut layer = div().absolute().inset_0();
        for (right, cards, accent) in [(false, energy, 0x49e5c1), (true, tools, 0xffc864)] {
            if cards.is_empty() {
                continue;
            }
            let n = cards.len().min(if active { 5 } else { 3 });
            let dy = ((h - 42.) / n as f32).clamp(3., 14.);
            let stack_h = 38. + dy * (n - 1) as f32;
            let offset = if active { -13. } else { -3. };
            let mut stack = hit(cx, u.attached())
                .id(format!("attached-{}-{}-{right}", u.seat, u.slot))
                .absolute()
                .top(px(((h - stack_h) * 0.5).max(1.)))
                .w(px(27.))
                .h(px(stack_h))
                .unit_tip(u.seat, u.slot, cx)
                .hover(|s| s.opacity(0.84));
            stack = if right {
                stack.right(px(offset))
            } else {
                stack.left(px(offset))
            };
            for (j, &id) in cards.iter().take(n).enumerate() {
                stack = stack.child(
                    div()
                        .absolute()
                        .top(px(dy * j as f32))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(rgb(accent))
                        .bg(rgb(NIGHT))
                        .shadow_md()
                        .child(self.face(id).thumbnail()),
                );
            }
            let badge = if right {
                div().child(sigils::emblem("道具", 12., NIGHT))
            } else {
                let ix = &self.lib.index;
                let key = if ix.element(cards[0]).is_empty() {
                    ix.subtype(cards[0])
                } else {
                    ix.element(cards[0])
                };
                energy_token(key, 12.)
            };
            layer = layer.child(
                stack.child(
                    row()
                        .absolute()
                        .bottom(px(-3.))
                        .justify_center()
                        .gap(px(1.))
                        .rounded(px(5.))
                        .bg(rgb(accent))
                        .w(px(27.))
                        .child(badge)
                        .child(bold(cards.len().to_string(), 10., NIGHT).line_height(px(14.))),
                ),
            );
        }
        layer
    }
    fn active_row(&self, s: &Session, seat: usize, field: &Field, m: &Layout, cx: &mut Cx) -> Div {
        let v = &s.frame().view;
        let active = field.active.and_then(|slot| InPlay::at(v, seat, slot));
        let mut slot = col()
            .relative()
            .rounded(px(9.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), tint(seat, 0x65).into())
                    .blur_radius(px(24.))
                    .spread_radius(px(1.)),
            ])
            .flex_shrink_0()
            .w(px(m.active))
            .h(px(m.active / CARD_RATIO))
            .justify_center()
            .items_center();
        if let Some(u) = &active {
            let card = hit(cx, Cmd::Detail(u.id))
                .id(("active", seat))
                .unit_tip(seat, u.slot, cx)
                .hover(|s| s.opacity(0.82))
                .child(s.pose(
                    motion::Zone::Active(seat),
                    self.face(u.id).held(m.active),
                    m.active,
                ));
            slot = slot.child(if seat == 0 {
                let usable = s.can_drag(Source::Unit(u.slot));
                let card = card.when(s.human_turn(), |d| {
                    d.rounded(px(9.))
                        .border_2()
                        .border_color(if usable {
                            rgb(USABLE_COLOR)
                        } else {
                            rgba(0xf05c6ebb)
                        })
                        .when(usable, |glow| {
                            glow.shadow(vec![
                                BoxShadow::new(px(0.), px(0.), rgba(0x2ee89e88).into())
                                    .blur_radius(px(12.))
                                    .spread_radius(px(1.)),
                            ])
                        })
                });
                s.draggable(card, Source::Unit(u.slot), Some(u.id), m.active, cx)
            } else {
                card
            });
            slot = s
                .target(slot, Target::Unit(seat, u.slot), cx)
                .child(self.stack_gear(u, m.active, true, cx));
        } else {
            slot = slot.child(
                empty(m.active)
                    .border_color(tint(seat, 0xc0))
                    .bg(rgba(0x0b1531ce))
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
        let face = self.face(u.id);
        let energy = list(&u.unit["energy"]).len();
        let tools = u.tools();
        let ink = if u.remaining < u.hp {
            0xc44035
        } else {
            CARD_TEXT
        };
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
                bold(face.name, font, CARD_TEXT)
                    .truncate()
                    .line_height(px(15.))
                    .flex_shrink_0(),
            )
            .child(
                face.portrait(((width / CARD_RATIO - 56.) * 0.65).clamp(9., 37.))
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
        let usable = u.seat == 0 && s.can_drag(Source::Unit(u.slot));
        let mark_turn = u.seat == 0 && s.human_turn();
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
                    ui_format!("能量 {energy}", "E {energy}")
                } else {
                    ui_format!("能{energy}", "E{energy}")
                },
                10.,
                0x304266,
            ))
            .when(tools > 0, |d| {
                d.child(sigils::emblem("道具", 10., 0x6656bc)).child(bold(
                    tools.to_string(),
                    10.,
                    0x6656bc,
                ))
            })
            .when(!narrow, |d| d.child(label("›", 11., 0x304266)));
        face.frame(false)
            .w(px(width))
            .h(px(width / CARD_RATIO))
            .flex_shrink_0()
            .when(mark_turn, |d| {
                d.border_2()
                    .border_color(if usable {
                        rgb(USABLE_COLOR)
                    } else {
                        rgba(0xf05c6ebb)
                    })
                    .when(usable, |glow| {
                        glow.shadow(vec![
                            BoxShadow::new(px(0.), px(0.), rgba(0x2ee89e77).into())
                                .blur_radius(px(9.))
                                .spread_radius(px(1.)),
                        ])
                    })
            })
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
            let mut place = col()
                .id(("bench", field.start + i))
                .relative()
                .flex_shrink_0();
            if let Some(unit) = InPlay::at(v, seat, field.start + i) {
                let card = s.pose(
                    motion::Zone::Bench(seat, i),
                    self.reserve(s, &unit, width, cx).relative(),
                    width,
                );
                place = place
                    .unit_tip(seat, unit.slot, cx)
                    .child(s.target(card, Target::Unit(seat, unit.slot), cx))
                    .child(self.stack_gear(&unit, width, false, cx))
                    .child(
                        bold((i + 1).to_string(), 10., NIGHT)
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
                    .border_color(tint(seat, 0x61))
                    .child(bold(
                        format!("{:02}", i + 1),
                        (width * 0.2).clamp(12., 17.),
                        0xa8bad3,
                    ))
                    .child(label("备战", 10., 0x9aaec2));
                place = place.child(if seat == 0 {
                    s.target(card, Target::Bench, cx)
                } else {
                    card
                });
            }
            row_ = row_.child(place);
        }
        // Only the seat whose hand is not in the tray needs a second indicator.
        // Reserve the exact width of every bench slot before placing any backs.
        let n = num(&v["boards"][seat]["hand_count"]);
        let room = m.back_room(field.places);
        if seat != num(&v["viewer"]) && room >= BACK_MIN_ROOM && n != 0 {
            let w = m.back_width(field.places);
            let shown = s.settled_backs(seat, n).min(10);
            let pitch = ((room - w) / shown.saturating_sub(1).max(1) as f32).min(w * 0.42);
            let mut backs = row()
                .relative()
                .h(px(w / CARD_RATIO + BACK_DROP))
                .w(px(w + pitch * shown.saturating_sub(1) as f32));
            for j in 0..shown {
                let dy = (j as f32 - (shown - 1) as f32 * 0.5).abs() * 1.15;
                backs = backs.child(
                    self.back(w, seat)
                        .absolute()
                        .left(px(j as f32 * pitch))
                        .top(px(dy)),
                );
            }
            row_ = row_.relative().child(
                col()
                    .absolute()
                    .left(px(BACK_INSET))
                    .w(px(room))
                    .items_center()
                    .gap(px(BACK_GAP))
                    .child(backs)
                    .child(
                        label(
                            ui_format!("0{} 手牌  × {n}", "0{} hand  × {n}", seat + 1),
                            11.,
                            SUBTLE,
                        )
                        .line_height(px(BACK_CAPTION)),
                    ),
            );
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
        let rail = || div().h_full().w(px(1.));
        let row_ = row()
            .id(("half", seat))
            .w_full()
            .h(px(m.side))
            .flex_shrink_0();
        if seat == m.bottom {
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
        let height = card_width / CARD_RATIO + if paired { STADIUM_CAPTION } else { 0. };
        let dock = col()
            .absolute()
            .left(px(m.rail + STADIUM_INSET))
            .top(px((m.height - height) * 0.5))
            .w(px(w))
            .bg(rgb(0x15233e))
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
            let face = self.face(id);
            let mut card = card_box(card_width).p(px(2.)).bg(rgb(0xd2f3e3));
            if paired {
                card = card.child(face.portrait(card_width * 0.38).flex_1()).child(
                    bold(if slot == 0 { "左" } else { "右" }, 10., 0x0c6b68)
                        .line_height(px(12.))
                        .text_center(),
                );
            } else {
                card = card
                    .child(bold("竞技场", 10., 0x0c6b68).text_center())
                    .child(face.portrait((w * 0.43).min(32.)).flex_1())
                    .child(
                        bold(face.name, 11., CARD_TEXT)
                            .line_clamp(2)
                            .line_height(px(13.))
                            .text_center(),
                    );
            }
            let zone = if slot == 0 {
                motion::Zone::Stadium
            } else {
                motion::Zone::StadiumPartner
            };
            let card = s.pose(zone, card, card_width);
            let usable_stadium = s.can_drag(Source::Stadium);
            let card = hit(cx, Cmd::Detail(id))
                .id(("venue", id))
                .card_tip(id, cx)
                .when(s.human_turn(), |d| {
                    d.rounded(px(7.))
                        .border_2()
                        .border_color(if usable_stadium {
                            rgb(USABLE_COLOR)
                        } else {
                            rgba(0xf05c6eaa)
                        })
                })
                .hover(|d| d.opacity(0.85))
                .child(card);
            strip = strip.child(s.draggable(card, Source::Stadium, Some(id), card_width, cx));
        }
        let dock = dock.child(strip).when(paired, |d| {
            d.child(
                bold("竞技场", 11., SUBTLE)
                    .text_center()
                    .line_height(px(STADIUM_CAPTION)),
            )
        });
        s.target(dock, Target::Stadium, cx)
    }

    pub(super) fn mat(&self, s: &Session, m: &Layout, cx: &mut Cx) -> Div {
        let (accent, base) = phase_colors(&s.frame().view);
        let center = row().flex_shrink_0().justify_center().h(px(DIVIDER)).child(
            bold("VS", 12., accent)
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_center()
                .rounded(px(5.))
                .w(px(42.))
                .bg(rgb(base))
                .border_1()
                .border_color(rgb(accent)),
        );
        let scene = self.art.playmat();
        let grid_visible = scene.is_none();
        col()
            .relative()
            .rounded(px(14.))
            .overflow_hidden()
            .w_full()
            .flex_shrink_0()
            .h(px(m.height))
            .py(px(MAT_INSET))
            .bg(shade(0x3e203c, 0x093c66, 180.))
            .children(scene)
            .child(court(m, grid_visible))
            .child(self.half(s, 1 - m.bottom, m, cx))
            .child(center)
            .child(self.half(s, m.bottom, m, cx))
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
                let available = height - 118. - notice;
                for inspector in [true, false] {
                    let m = Layout::fit(width - 24., available, inspector);
                    let extras = if inspector {
                        m.sidebar + INSPECTOR_GAP
                    } else {
                        0.
                    };
                    assert!((m.board_width() + extras + 24. - width).abs() < 0.01);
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
    fn preview_uses_the_exact_stack_and_all_public_equipment() {
        let view = json!({
            "boards": [{"field": [
                {"stack":[1,9], "energy":[6,6,8], "tool":0, "extra_tools":[12,14],
                 "damage":50, "status":{"poisoned":true,"special":"Confused"}},
                {"stack":[9], "energy":[], "tool":null, "damage":300}
            ]}, {"field":[]}],
            "max_hp": [[210,190], []]
        });
        let a = InPlay::at(&view, 0, 0).unwrap();
        let b = InPlay::at(&view, 0, 1).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!((a.remaining, a.hp, b.remaining), (160, 210, 0));
        assert_eq!(a.equipment(), (vec![6, 6, 8], vec![0, 12, 14]));
        assert_eq!(b.equipment(), (vec![], vec![]));
        assert_eq!(a.condition(), "中毒 · 混乱");
        assert!(InPlay::at(&view, 1, 0).is_none());
        assert!(InPlay::at(&json!({"hand":[9]}), 0, 0).is_none());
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
