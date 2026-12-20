//! Orthographic coin and die. The outcome is always decided by the engine
//! before rendering. Changing the presentation never rolls again.
use super::*;
use gpui::{PathBuilder, Pixels, Point, canvas, point};
use std::{
    f32::consts::{PI, TAU},
    time::Instant,
};
type Pos = Point<Pixels>;

pub(super) fn die_value(heads: bool, key: usize, i: usize) -> u8 {
    // Pick a stable face of the required parity for replay and both peers.
    let mut n = (key as u64).wrapping_add((i as u64).wrapping_mul(0x9e3779b97f4a7c15));
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    1 + u8::from(heads) + 2 * (((n ^ (n >> 31)) % 3) as u8)
}
fn face(heads: bool) -> &'static str {
    tr(if heads { "正面" } else { "反面" })
}
pub(super) fn short(heads: bool, dice: bool, key: usize, i: usize) -> String {
    if dice {
        format!("{} · {}", die_value(heads, key, i), face(heads))
    } else {
        face(heads).into()
    }
}
fn paint(win: &mut Window, points: impl IntoIterator<Item = Pos>, ink: u32) {
    let mut path = PathBuilder::fill();
    for (i, p) in points.into_iter().enumerate() {
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        win.paint_path(path, rgb(ink));
    }
}
fn circle(win: &mut Window, point: impl Fn(f32, f32) -> Pos, r: f32, ink: u32) {
    paint(
        win,
        (0..56).map(|j| {
            let a = j as f32 * TAU / 56.;
            point(r * a.cos(), r * a.sin())
        }),
        ink,
    );
}
// (name, heads(edge, base, rim, fill), tails(edge, base, rim, fill))
pub const COIN_SKINS: [(&str, [u32; 4], [u32; 4]); 5] = [
    ("星月金蓝", [0x975419, 0xffc34b, 0xffefac, 0xe89827], [0x36518c, 0x85c5ff, 0xf6fbff, 0x528bda]),
    ("曜石青霓", [0x114954, 0x3ef0ff, 0xe2ffff, 0x168da3], [0x262d42, 0x6f89b8, 0xdfe9ff, 0x3c4d73]),
    ("绯红龙纹", [0x6e1a26, 0xff7b85, 0xffe4b8, 0xc73645], [0x593617, 0xffcb5c, 0xfff5d4, 0xb8741e]),
    ("翡翠玉莲", [0x144f38, 0x52e0a5, 0xe8fff5, 0x1c9967], [0x2a4654, 0x90d1cf, 0xf0ffff, 0x458085]),
    ("紫晶星夜", [0x471d73, 0xc88aff, 0xffe3ff, 0x7b42b8], [0x4a2442, 0xffa6cb, 0xfff0f7, 0xa84d7a]),
];

// (name, border, bright, mid, dark, one_pip, other_pip)
pub const DIE_SKINS: [(&str, [u32; 6]); 5] = [
    ("冰蓝琉璃", [0x3158a0, 0xf8fcff, 0xb1d7ff, 0x739bea, 0xee3858, 0x122247]),
    ("象牙鎏金", [0x8c6326, 0xfffaf0, 0xf3e1bd, 0xd4b67e, 0xd93838, 0x3d2810]),
    ("赛博暗霓", [0x146d7a, 0x263547, 0x1a2636, 0x101824, 0xff4f87, 0x40f5ff]),
    ("赤焰琥珀", [0x8c2e19, 0x3d1c16, 0x2b120e, 0x1c0b09, 0xffd24d, 0xff7f42]),
    ("极光翡翠", [0x1c6952, 0xdffef2, 0x8be0c0, 0x48a888, 0xffc845, 0x0b3328]),
];

pub(crate) fn uses_die(frame: &serde_json::Value) -> bool {
    let mentions = |v: &serde_json::Value| {
        v.as_str().is_some_and(|s| {
            s.contains("骰子")
                || s.to_ascii_lowercase().contains("dice")
                || s.to_ascii_lowercase().contains("roll a die")
        })
    };
    if let Some(p) = frame.get("pending")
        && (mentions(p) || p.as_object().is_some_and(|m| m.values().any(mentions)))
    {
        return true;
    }
    frame
        .get("last_action")
        .is_some_and(mentions)
}

fn coin(win: &mut Window, center: Pos, w: f32, heads: bool, spin: f32, skin_id: u8) {
    let theta = spin * TAU * 3. + if heads { 0. } else { PI };
    let (s, c) = theta.sin_cos();
    let gold = c >= 0.;
    let (_, heads_pal, tails_pal) = COIN_SKINS
        .get(usize::from(skin_id))
        .copied()
        .unwrap_or(COIN_SKINS[0]);
    let [edge, base, rim, fill] = if gold { heads_pal } else { tails_pal };
    let r = w * 0.335;
    let (a, b) = (spin * 5.).sin_cos();
    let pt = |x: f32, y: f32, z: f32| {
        let y = c.abs() * y + z * s;
        center + point(px(r * (x * b - y * a)), px(r * (y * b + x * a)))
    };
    for i in 0..=8 {
        circle(
            win,
            |x, y| pt(x, y, i as f32 * 0.02 - 0.08),
            1.,
            if i == 8 { base } else { edge },
        );
    }
    let top = |x, y| pt(x, y, 0.08);
    circle(win, top, 0.95, rim);
    circle(win, top, 0.91, base);
    circle(win, top, 0.80, edge);
    circle(win, top, 0.765, fill);
    for i in 0..32 {
        let a = i as f32 * TAU / 32.;
        circle(
            win,
            |x, y| top(0.856 * a.sin() + x, 0.856 * a.cos() + y),
            0.023,
            rim,
        );
    }
    if gold {
        for (d, ink) in [(0.053, edge), (0., rim)] {
            paint(
                win,
                (0..10).map(|i| {
                    let a = i as f32 * PI / 5.;
                    let r = if i % 2 == 0 { 0.65 } else { 0.29 };
                    top(r * a.sin(), d - r * a.cos())
                }),
                ink,
            );
        }
    } else {
        circle(win, top, 0.56, rim);
        circle(win, |x, y| top(x + 0.18, y - 0.1), 0.49, fill);
        paint(
            win,
            [
                (0.17, -0.34),
                (0.23, -0.13),
                (0.4, -0.07),
                (0.23, 0.),
                (0.17, 0.23),
                (0.11, 0.),
                (-0.06, -0.07),
                (0.11, -0.13),
            ]
            .map(|(x, y)| top(x, y)),
            rim,
        );
    }
}

fn die(win: &mut Window, center: Pos, w: f32, value: u8, spin: f32, skin_id: u8) {
    let (_, [border, bright, mid, dark, one_pip, other_pip]) = DIE_SKINS
        .get(usize::from(skin_id))
        .copied()
        .unwrap_or(DIE_SKINS[0]);
    let (sa, ca) = (0.31 + spin * TAU * 2.).sin_cos();
    let (sb, cb) = (-0.37 + spin * TAU * 1.5).sin_cos();
    let (sc, cc) = (spin * TAU).sin_cos();
    let rotate = |[x, y, z]: [f32; 3]| {
        let (y, z) = (ca * y - sa * z, sa * y + ca * z);
        let (x, z) = (cb * x + sb * z, cb * z - sb * x);
        [cc * x - sc * y, sc * x + cc * y, z]
    };
    // Use one physical cube. Rotate the face labels with it, keeping
    // opposite faces complementary and the same handedness on every throw.
    let labels = match value {
        1 => [3, 2, 1],
        2 => [3, 6, 2],
        3 => [6, 2, 3],
        4 => [1, 2, 4],
        5 => [3, 1, 5],
        _ => [4, 2, 6],
    };
    for (axis, label) in labels.into_iter().enumerate() {
        let mut normal = [0.; 3];
        normal[axis] = 1.;
        let n = rotate(normal);
        let sign = n[2].signum();
        let dots = if sign > 0. { label } else { 7 - label };
        let project = |x: f32, y: f32| {
            let mut p = normal;
            p[axis] = sign;
            p[(axis + 1) % 3] = x;
            p[(axis + 2) % 3] = y;
            let [x, y, _] = rotate(p);
            center + point(px(x * w * 0.242), px(y * w * 0.242))
        };
        let light = (n[2].abs() - sign * (n[1] * 0.4 + n[0] * 0.3)).clamp(0., 1.);
        for (r, ink) in [
            (1., border),
            (
                0.972,
                if light > 0.75 {
                    bright
                } else if light > 0.35 {
                    mid
                } else {
                    dark
                },
            ),
        ] {
            paint(
                win,
                [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(x, y)| project(x, y)),
                ink,
            );
        }
        for y in -1i32..=1 {
            for x in -1i32..=1 {
                let on = match (x, y) {
                    (0, 0) => dots % 2 == 1,
                    (0, _) => false,
                    (_, 0) => dots == 6,
                    _ => dots >= 4 || (dots >= 2 && x == y),
                };
                if on {
                    circle(
                        win,
                        |u, v| project(x as f32 * 0.56 + u, y as f32 * 0.56 + v),
                        if dots == 1 { 0.235 } else { 0.144 },
                        if dots == 1 { one_pip } else { other_pip },
                    );
                }
            }
        }
    }
}

pub(crate) fn piece_styled(
    heads: bool,
    dice: bool,
    key: usize,
    i: usize,
    t: f32,
    w: f32,
    skin_id: u8,
) -> impl IntoElement {
    let t = t.clamp(0., 1.);
    canvas(
        |_, _, _| (),
        move |b, _, win, _| {
            let mut center = b.origin + point(px(w * 0.5), px(w * 0.54));
            let arc = if t < 0.74 {
                let k = t / 0.74;
                4. * k * (1. - k)
            } else {
                ((t - 0.74) * PI * 2. / 0.26).sin().abs() * 0.14 * (1. - t) / 0.26
            };
            let spin = (1. - t).powf(1.22);
            circle(
                win,
                |x, y| center + point(px(x * w * (0.31 - 0.11 * arc)), px(w * (0.35 + y * 0.055))),
                1.,
                0x060b1b,
            );
            center.y -= px(w * 0.24 * arc);
            if dice {
                die(win, center, w, die_value(heads, key, i), spin, skin_id);
            } else {
                coin(win, center, w, heads, spin, skin_id);
            }
        },
    )
    .size(px(w))
}

impl Desktop {
    pub(crate) fn opening_choice(&self, cx: &mut Cx) -> Div {
        let mut choices = row().gap_3();
        for heads in [true, false] {
            let color = if heads { skin().gold } else { skin().teal };
            choices = choices.child(
                hit(cx, Cmd::Toss(heads))
                    .flex_1()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(skin().edge))
                    .bg(rgb(skin().bg))
                    .hover(move |h| h.border_color(rgb(color)).bg(rgb(skin().raised)))
                    .child(
                        col()
                            .items_center()
                            .gap_1()
                            .pb_4()
                            .pt_2()
                            .child(piece_styled(
                                heads,
                                false,
                                0,
                                0,
                                1.,
                                116.,
                                self.prefs.coin_skin,
                            ))
                            .child(bold(face(heads), 20., color))
                            .child(label(
                                if heads { "星徽" } else { "弯月" },
                                13.,
                                skin().slate,
                            )),
                    ),
            );
        }
        col()
            .px_5()
            .pb_5()
            .gap_3()
            .child(
                label(
                    "选择正面或反面，猜中的一方决定先攻或后攻。",
                    14.,
                    skin().slate,
                )
                .whitespace_normal(),
            )
            .child(choices)
    }
    pub(crate) fn show_toss(&mut self, called: bool, cx: &mut Cx) {
        let s = self.session.as_ref().unwrap();
        let winner = num(&s.frame().view["actor"]);
        let heads = called == (winner == 0);
        let start = Instant::now();
        self.audio.stop();
        self.audio.play(Sound::toss(false));
        self.modal = Some(Modal::Toss {
            heads,
            called,
            winner,
            start,
        });
        self.stop_timer();
        let ms = if self.motion_enabled { 1960 } else { 1000 };
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ms))
                .await;
            let _ = this.update(cx, |app, cx| {
                if matches!(app.modal,Some(Modal::Toss{start:t,..}) if t==start) {
                    app.modal = None;
                    app.schedule(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn toss_screen(
        &self,
        heads: bool,
        called: bool,
        winner: usize,
        start: Instant,
        win: &Window,
        cx: &mut Cx,
    ) -> Div {
        let t = if self.motion_enabled {
            start.elapsed().as_secs_f32() / 0.92
        } else {
            1.
        };
        if t < 1. {
            self.frame_pacer.request(self.prefs.fps, win, cx);
        }
        let key = self
            .session
            .as_ref()
            .and_then(|s| s.seed().or_else(|| s.frame().view["roll_style"].as_u64()))
            .unwrap_or_default() as usize;
        let title = if t < 1. {
            tr("抛币中…").to_owned()
        } else {
            short(heads, false, key, 0)
        };
        let who = match (self.mode, winner) {
            (Mode::Watch, 0) => "01 决定先后攻",
            (Mode::Watch, _) => "02 决定先后攻",
            (_, 0) => "由你决定先后攻",
            _ => "对手决定先后攻",
        };
        let call = if self.mode == Mode::Watch {
            "01"
        } else {
            self.player()
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x030917de))
            .flex()
            .items_center()
            .justify_center()
            .child(
                panel()
                    .id("opening-toss")
                    .w(px(438.))
                    .p_5()
                    .items_center()
                    .gap_2()
                    .shadow_lg()
                    .child(bold(
                        format!("{call}  ·  {}", face(called)),
                        15.,
                        skin().slate,
                    ))
                    .child(piece_styled(
                        heads,
                        false,
                        key,
                        0,
                        t,
                        180.,
                        self.prefs.coin_skin,
                    ))
                    .child(bold(title, 28., skin().gold))
                    .child(bold(who, 16., skin().ink).opacity(if t >= 1. { 1. } else { 0. }))
                    .child(
                        button(
                            cx,
                            if t < 1. { "跳过" } else { "继续" },
                            Cmd::Close,
                            Tone::Selected,
                        )
                        .mt_2(),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn die_agrees_with_engine_and_never_rerolls_on_review() {
        for i in 0..2048 {
            for heads in [true, false] {
                let n = die_value(heads, i, 2);
                assert!((1..=6).contains(&n));
                assert_eq!(n.is_multiple_of(2), heads);
                assert_eq!(die_value(heads, i, 2), n);
            }
        }
    }
}
