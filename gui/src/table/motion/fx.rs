//! Local, deterministic effects. The canvas does not install pointer hitboxes.
use super::Spot;
use crate::card_face::CARD_RATIO;
use gpui::{IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px, rgba};
use std::f32::consts::{FRAC_PI_2, TAU};

type Pos = Point<Pixels>;

fn layer(at: Spot, draw: impl FnOnce(&mut Window, Pos) + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), win, _| draw(win, bounds.origin + point(px(at.x), px(at.y))),
    )
    .absolute()
    .inset_0()
}

fn paint(win: &mut Window, path: PathBuilder, color: u32, alpha: f32) {
    let a = (255. * alpha.clamp(0., 1.)) as u32;
    if a != 0
        && let Ok(path) = path.build()
    {
        win.paint_path(path, rgba((color << 8) | a));
    }
}

fn polar(angle: f32, length: f32) -> Pos {
    let (y, x) = angle.sin_cos();
    point(px(x * length), px(y * length))
}

// Batch fragments into one path per ink without allocating a Vec per shard.
fn polygon<const N: usize>(path: &mut PathBuilder, points: [Pos; N]) {
    path.move_to(points[0]);
    for p in &points[1..] {
        path.line_to(*p);
    }
    path.close();
}

// A broad translucent rim and thin white-hot edge, with gaps like the
// markings at the centre of the mat. Only their perimeter lights up.
fn ripple(win: &mut Window, center: Pos, r: f32, t: f32, color: u32) {
    for (width, ink, opacity) in [
        (0.09, color, 0.36),
        (0.028, color, 1.),
        (0.011, 0xffffff, 0.95),
    ] {
        let mut arcs = PathBuilder::stroke(px((width * r).max(0.85)));
        for i in 0..4 {
            let angle = i as f32 * FRAC_PI_2 + t * 0.84;
            arcs.move_to(center + polar(angle, r));
            arcs.arc_to(
                point(px(r), px(r)),
                px(0.),
                false,
                true,
                center + polar(angle + 1.40, r),
            );
        }
        paint(win, arcs, ink, opacity * (1. - t));
    }
}

pub(super) fn strike(from: Spot, to: Spot, t: f32, color: u32) -> impl IntoElement {
    layer(to, move |win, center| {
        const HIT: f32 = super::CONTACT;
        let w = from.w.min(to.w);
        let delta = point(px(from.x - to.x), px(from.y - to.y));
        let normal = polar((from.y - to.y).atan2(from.x - to.x) + FRAC_PI_2, w);
        // Both sides track a parabola. Offset the second Bézier control
        // point in each direction to widen the ribbon near the front.
        let head = (t / HIT).min(1.);
        let tail = ((t - 0.16) / 0.49).clamp(0., 1.);
        if tail < head {
            for (bend, size, ink, a) in [
                (0.19, 0.18, color, 0.34),
                (-0.09, 0.025, color, 0.82),
                (0.19, 0.085, color, 0.98),
                (0.19, 0.036, 0xffffff, 0.98),
            ] {
                let arc = normal * (4. * bend);
                let pos = |u: f32| center + delta * (1. - u) + arc * (u * (1. - u));
                let tangent = |u: f32| (arc * (1. - 2. * u) - delta) * ((head - tail) / 3.);
                let start = pos(tail);
                let end = pos(head);
                let a_ctrl = start + tangent(tail);
                let b_ctrl = end - tangent(head);
                let spread = normal * (size * 2.25);
                let mut path = PathBuilder::fill();
                path.move_to(start);
                path.cubic_bezier_to(end, a_ctrl, b_ctrl + spread);
                path.cubic_bezier_to(start, b_ctrl - spread, a_ctrl);
                path.close();
                paint(win, path, ink, a * ((head - tail) * 4.).min(1.));
            }
        }
        if t < HIT {
            return;
        }
        let p = (t - HIT) / (1. - HIT);
        let spread = 1. - (1. - p).powi(3);
        ripple(win, center, w * (0.21 + 0.74 * spread), p, color);
        let mut rays = PathBuilder::fill();
        let mut stars = PathBuilder::fill();
        for i in 0..16 {
            let theta = TAU * i as f32 / 16. + 0.2;
            let d = w * (0.20 + spread * (0.48 + (i * 7 % 9) as f32 * 0.062));
            let long = i % 2 == 0;
            let path = if long { &mut rays } else { &mut stars };
            let len = w * (1. - p) * if long { 0.42 } else { 0.24 };
            let c = center + polar(theta, d);
            let edge = polar(theta + FRAC_PI_2, len * 0.082);
            polygon(
                path,
                [
                    c - polar(theta, len * 0.26),
                    c + edge,
                    c + polar(theta, len),
                    c - edge,
                ],
            );
        }
        paint(win, rays, 0xffde77, 1. - p * p);
        paint(win, stars, 0xffffff, 1. - p);
    })
}

pub(super) fn shatter(at: Spot, t: f32, color: u32) -> impl IntoElement {
    layer(at, move |win, center| {
        let w = at.w;
        let flight = t * (2. - t);
        let fade = (t * 10.).min(1.) * (1. - t * t);
        let mut faces = PathBuilder::fill();
        let mut edges = PathBuilder::fill();
        // Sustain the same fragment paths across scrubbing, resizing and
        // repeated playback. Project the launch points onto the card edges.
        for i in 0..22 {
            let theta = TAU * i as f32 / 22. + 0.13;
            let r = 0.46 / theta.cos().abs().max(theta.sin().abs() * CARD_RATIO);
            let speed = 0.34 + (i * 7 % 11) as f32 * 0.048;
            let c = center
                + polar(theta, w * (r + flight * speed))
                + point(px(0.), px(w * (0.88 * t * t - 0.33 * t)));
            let spin = theta + (i % 5) as f32 + t * if i % 2 == 0 { 4.2 } else { -3. };
            let len = w * (0.04 + (i * 3 % 7) as f32 * 0.014) * (1. - t * 0.85);
            let a = c + polar(spin, len);
            let b = c + polar(spin + 2.3, len * 0.85);
            polygon(&mut faces, [a, b, c + polar(spin - 2.2, len * 0.6)]);
            polygon(&mut edges, [a, b, c]);
        }
        paint(win, faces, color, fade);
        paint(win, edges, 0xffffff, fade * 0.82);
    })
}

pub(super) fn land(at: Spot, t: f32, color: u32) -> impl IntoElement {
    layer(at, move |win, center| {
        let w = at.w;
        let expand = t * (2. - t);
        let mut brackets = PathBuilder::stroke(px((w * 0.034).clamp(1.5, 4.)));
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let corner = center
                    + point(
                        px(x * w * (0.51 + expand * 0.14)),
                        px(y * w * (0.50 / CARD_RATIO + expand * 0.14)),
                    );
                let leg = px(w * (0.20 - 0.14 * t));
                brackets.move_to(corner - point(leg * x, px(0.)));
                brackets.line_to(corner);
                brackets.line_to(corner - point(px(0.), leg * y));
            }
        }
        paint(win, brackets, 0xffffff, 1. - t);
        ripple(win, center, w * (0.37 + 0.52 * expand), t, color);
    })
}
