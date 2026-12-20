//! Crisp, skippable startup splash animation. Honors motion preferences.
use super::*;
use gpui::{BoxShadow, Div, Image, ImageFormat, Stateful, div, img, linear_color_stop, linear_gradient, relative, rgba};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const SPLASH_DURATION: f32 = 1.9;

pub(super) struct Splash {
    started: Instant,
    done: bool,
}

impl Splash {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            started: Instant::now(),
            done: !enabled,
        }
    }

    pub(super) fn active(&self) -> bool {
        !self.done && self.started.elapsed().as_secs_f32() < SPLASH_DURATION
    }

    pub(super) fn skip(&mut self) {
        self.done = true;
    }

    pub(super) fn progress(&self) -> f32 {
        (self.started.elapsed().as_secs_f32() / SPLASH_DURATION).clamp(0.0, 1.0)
    }
}

fn emblem() -> Arc<Image> {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../assets/icon.svg").to_vec(),
    ))
}

fn ease_out(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

impl Desktop {
    pub(super) fn tick_splash(&mut self, win: &Window, cx: &mut Cx) {
        if self.splash.active() {
            self.frame_pacer.request(self.prefs.fps, win, cx);
        } else if !self.splash.done {
            self.splash.skip();
            cx.notify();
        }
    }

    pub(super) fn splash_overlay(&self, cx: &mut Cx) -> Option<Stateful<Div>> {
        if !self.splash.active() {
            return None;
        }
        let p = self.splash.progress();
        let intro = ease_out(p / 0.35);
        let fade = if p > 0.78 {
            1.0 - ((p - 0.78) / 0.22).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let bar = ease_out((p / 0.78).clamp(0.0, 1.0));
        let ring_size = 112. + 46. * ease_out(p);
        let icon_size = 78. + 18. * intro;
        let alpha_bg = (0xf2 as f32 * fade).round() as u32;
        let alpha_glow = (0x66 as f32 * fade * (0.4 + 0.6 * (p * std::f32::consts::PI).sin())).round() as u32;
        let bg = (skin().nav << 8) | alpha_bg.min(0xff);
        let glow = (skin().teal << 8) | alpha_glow.min(0xff);
        let inner_bg = (skin().bg << 8) | (0xdd as f32 * fade).round() as u32;
        let mut root = div()
            .id("splash-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .bg(linear_gradient(
                145.,
                linear_color_stop(rgba(bg), 0.),
                linear_color_stop(rgba(inner_bg), 1.),
            ))
            .on_click(cx.listener(|app, _, _, cx| {
                app.splash.skip();
                cx.notify();
            }));

        root = root
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(172.))
                    .child(
                        div()
                            .absolute()
                            .size(px(ring_size))
                            .rounded_full()
                            .border_2()
                            .border_color(rgba(glow))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(0.), rgba(glow).into())
                                    .blur_radius(px(28. + 16. * intro)),
                            ]),
                    )
                    .child(
                        img(emblem())
                            .size(px(icon_size))
                            .opacity(fade),
                    ),
            )
            .child(
                col()
                    .items_center()
                    .gap(px(6.))
                    .opacity(fade * intro)
                    .child(bold("PTCG-headless", 28., skin().ink))
                    .child(label(
                        ui_format!(
                            "CN 20.0 · 桌面端 v{}",
                            "CN 20.0 · Desktop v{}",
                            env!("CARGO_PKG_VERSION")
                        ),
                        13.,
                        skin().teal,
                    )),
            )
            .child(
                div()
                    .w(px(220.))
                    .h(px(4.))
                    .rounded_full()
                    .overflow_hidden()
                    .opacity(fade)
                    .bg(rgba((skin().edge << 8) | 0x99))
                    .child(
                        div()
                            .h_full()
                            .w(relative(bar))
                            .rounded_full()
                            .bg(rgb(skin().teal)),
                    ),
            )
            .child(
                label("点击或按任意键跳过", 11., skin().muted)
                    .opacity(fade * 0.72),
            );
        let _ = Duration::from_millis(0);
        Some(root)
    }
}
