//! Outcome presentation reads the same final observation as the history rail.
//! Its clock and confetti are local, independent of replay speed and game RNG.
use super::*;
use gpui::{FontWeight, PathBuilder, canvas, img, point};
use std::{sync::Arc, time::Instant};

pub(super) struct Verdict<'a> {
    title: &'static str,
    reason: &'a str,
    winner: Option<usize>,
    celebrate: bool,
}

impl Verdict<'_> {
    pub(super) fn summary(&self) -> String {
        format!("{}  ·  {}", tr(self.title), tr(self.reason))
    }
}

pub(super) fn verdict(v: &Value, mode: Mode) -> Verdict<'_> {
    let o = &v["outcome"];
    // Peer frames already mirror the board so that the local player is 0.
    let winner = o["winner"].as_u64().filter(|&i| i < 2).map(|i| i as usize);
    let title = match (mode, winner) {
        (Mode::Watch, Some(0)) => "01 获胜",
        (Mode::Watch, Some(_)) => "02 获胜",
        (Mode::Pair, Some(1)) => "好友获胜",
        (_, Some(0)) => "我方获胜",
        (_, Some(_)) => "对手获胜",
        (_, None) => "对局结束",
    };
    let reason = match read(&o["reason"]) {
        "prizes" => "拿完全部奖赏卡",
        "empty_field" => "对方场上没有宝可梦",
        "deck_out" => "对方无法抽牌",
        "simultaneous" => "同时达成胜利条件",
        "conceded" if v["timed_out"] == true => "操作超时",
        "conceded" if mode == Mode::Watch && winner == Some(0) => "02 认输",
        "conceded" if mode == Mode::Watch => "01 认输",
        "conceded" if winner == Some(0) => "对手认输",
        "conceded" => "我方认输",
        "step_limit" => "达到步数上限",
        "judge_required" => "需要裁判判定",
        "time" => "时间到",
        "tiebreak_required" => "需要加赛",
        "victory_symbol" => "达成特殊胜利条件",
        s => s,
    };
    Verdict {
        title,
        reason,
        winner,
        celebrate: winner.is_some_and(|i| i == 0 || mode == Mode::Watch),
    }
}

fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

// Each piece launches from a side of the table, spins around its long axis
// and falls under gravity. Batch all fragments of a colour into a single path.
fn confetti(t: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, win, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            for (batch, ink) in [skin().gold, 0xffefad, skin().teal, skin().purple, 0xa49aff]
                .into_iter()
                .enumerate()
            {
                let mut shapes = PathBuilder::fill();
                for i in 0..30 {
                    let n = batch + i * 5;
                    let mix = |factor| (n * factor % 151usize) as f32 / 151.;
                    let side = if n % 2 == 0 { 1. } else { -1. };
                    let age = t - 0.09 - mix(23) * 0.46;
                    if age < 0. {
                        continue;
                    }
                    let u = age / 1.8;
                    let spin = mix(89) * std::f32::consts::TAU + age * (3. + 5. * mix(61));
                    let x = 0.5 + side * (0.47 - (0.09 + 0.68 * mix(67)) * u);
                    let y = 0.83 - (2.45 + 1.92 * mix(101)) * u + 3.91 * u * u;
                    if !(-0.03..=1.03).contains(&y) {
                        continue;
                    }
                    let center = bounds.origin + point(px(x * w + 13. * spin.sin()), px(y * h));
                    let long = 3.5 + 4. * mix(37);
                    let short = 2.7 * (2.3 * spin).cos();
                    let (sin, cos) = spin.sin_cos();
                    let a = point(px(long * cos), px(long * sin));
                    let b = point(px(-short * sin), px(short * cos));
                    shapes.add_polygon(
                        &[
                            center - a - b,
                            center + a - b,
                            center + a + b,
                            center - a + b,
                        ],
                        true,
                    );
                }
                if let Ok(path) = shapes.build() {
                    win.paint_path(path, rgb(ink).opacity(1. - ease((t - 2.10) / 0.34)));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

fn trophy(t: f32, cx: &App) -> Div {
    static IMAGE: OnceLock<Arc<gpui::RenderImage>> = OnceLock::new();
    let image = IMAGE.get_or_init(|| {
        cx.svg_renderer()
            .render_single_frame(include_bytes!("../../assets/victory.svg"), 1.)
            .expect("bundled victory SVG")
    });
    let p = ((t - 0.05) / 0.58).clamp(0., 1.) - 1.;
    let scale = 1. + 2.7 * p.powi(3) + 1.7 * p.powi(2);
    row()
        .w_full()
        .justify_center()
        .h(px(126.))
        .flex_shrink_0()
        .child(img(image.clone()).w(px(216. * scale)).h(px(124.2 * scale)))
}

fn metric(title: &str, value: String, color: u32) -> Div {
    col()
        .flex_1()
        .items_center()
        .gap(px(3.))
        .child(label(title, 13., skin().slate))
        .child(bold(value, 21., color))
}

impl Desktop {
    pub(crate) fn result_screen(&self, start: Instant, win: &Window, cx: &mut Cx) -> Div {
        let Some(s) = self.session.as_ref() else {
            return div();
        };
        let v = &s.frame().view;
        let result = verdict(v, self.mode);
        let t = if self.motion_enabled {
            start.elapsed().as_secs_f32()
        } else {
            3.
        };
        let celebrating = result.celebrate && t < 2.45;
        if celebrating || t < 0.48 {
            self.frame_pacer.request(self.prefs.fps, win, cx);
        }
        let (ink, caption) = if result.celebrate {
            (skin().gold, "V I C T O R Y")
        } else if result.winner.is_some() {
            (skin().purple, "D E F E A T")
        } else {
            (skin().teal, "G A M E   O V E R")
        };
        let line = |reverse| {
            div().h(px(1.)).w(px(84.)).bg(linear_gradient(
                if reverse { 270. } else { 90. },
                linear_color_stop(rgb(ink).opacity(0.), 0.),
                linear_color_stop(rgb(ink), 1.),
            ))
        };
        let header = row()
            .justify_center()
            .gap_3()
            .child(line(false))
            .child(bold(caption, 14., ink))
            .child(line(true));
        let prizes = |i: usize| num(&v["boards"][i]["prize_count"]).to_string();
        let stats = row()
            .w_full()
            .py_3()
            .rounded(px(10.))
            .bg(rgba(0x040b2180))
            .child(metric("对战回合", num(&v["turn"]).to_string(), skin().ink))
            .child(line_v())
            .child(metric("行动步数", s.cursor().to_string(), skin().ink))
            .child(line_v())
            .child(
                col()
                    .flex_1()
                    .items_center()
                    .gap(px(3.))
                    .child(label("剩余奖赏卡", 13., skin().slate))
                    .child(
                        row()
                            .gap_2()
                            .child(bold(prizes(0), 21., skin().teal))
                            .child(label("/", 16., skin().muted))
                            .child(bold(prizes(1), 21., skin().purple)),
                    ),
            );
        let actions = row()
            .justify_center()
            .gap_3()
            .child(button(cx, "查看牌桌", Cmd::Close, Tone::Dark))
            .child(button(cx, "回看全局", Cmd::Jump(0), Tone::Outline))
            .when(self.mode != Mode::Pair && !s.is_replay(), |r| {
                r.child(button(cx, "再来一局", Cmd::Rematch, Tone::Primary))
            });
        let card = col()
            .id("match-result")
            .relative()
            .top(px((1. - ease(t / 0.38)) * 42.))
            .w(px(484.))
            .px(px(30.))
            .py(px(26.))
            .gap(px(15.))
            .items_center()
            .rounded(px(21.))
            .border_1()
            .border_color(rgb(ink).opacity(0.75))
            .bg(linear_gradient(
                155.,
                linear_color_stop(rgb(0x183553), 0.),
                linear_color_stop(rgb(0x08132c), 1.),
            ))
            .shadow(vec![
                BoxShadow::new(px(0.), px(12.), rgba(0x010416af).into()).blur_radius(px(50.)),
                BoxShadow::new(px(0.), px(0.), rgb(ink).opacity(0.17).into()).blur_radius(px(50.)),
            ])
            .child(header)
            .when(result.celebrate, |d| d.child(trophy(t, cx)))
            .child(
                col()
                    .items_center()
                    .gap(px(5.))
                    .opacity(ease((t - 0.10) / 0.30))
                    .child(
                        bold(result.title, 38., WHITE)
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(49.)),
                    )
                    .child(label(result.reason, 16., ink)),
            )
            .child(stats)
            .child(actions);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x01081ec7))
            .opacity(ease(t / 0.26))
            .when(celebrating, |d| d.child(confetti(t)))
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_local_wins_and_decisive_spectator_games_celebrate() {
        let win = json!({"outcome":{"winner":0,"reason":"conceded"}});
        let loss = json!({"outcome":{"winner":1,"reason":"prizes"}});
        let draw = json!({"outcome":{"winner":null,"reason":"step_limit"}});
        for mode in [Mode::Pair, Mode::Human, Mode::Watch] {
            assert!(verdict(&win, mode).celebrate);
            assert!(!verdict(&draw, mode).celebrate);
            assert_eq!(verdict(&loss, mode).celebrate, mode == Mode::Watch);
        }
        assert_eq!(verdict(&win, Mode::Pair).summary(), "我方获胜  ·  对手认输");
        assert_eq!(verdict(&loss, Mode::Pair).title, "好友获胜");
        assert_eq!(verdict(&loss, Mode::Watch).title, "02 获胜");
    }
}
