//! Transient presentation of a single observed transition. The simulation never
//! waits for a frame, and seeking never has to drain an animation queue.
use super::*;
use cardlab::client::Cue;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Zone {
    Deck(usize),
    Prize(usize, usize),
    Discard(usize),
    Active(usize),
    Bench(usize, usize),
    Hand(usize, usize),
    Stadium,
    StadiumPartner,
    Middle,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Spot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

mod fx;

// Local time in milliseconds. Flight and impact overlap within one AI tick.
const PLAY: f32 = 420.;
const PLAY_IMPACT: f32 = PLAY * 0.84;
const ATTACK: f32 = 490.;
const CONTACT: f32 = 0.48;
const HIT: f32 = ATTACK * CONTACT;
const DRAW: f32 = 350.;
const LAND: f32 = 190.;

#[derive(Debug, Clone, Copy)]
enum Effect {
    Prize {
        seat: usize,
        source: usize,
        slot: usize,
    },
    Toss,
    Play {
        seat: usize,
        hand: usize,
        card: usize,
        to: Zone,
        replaces: bool,
    },
    Draw {
        seat: usize,
        slot: usize,
    },
    Strike {
        seat: usize,
        to: Zone,
    },
    Damage {
        from: Zone,
        at: Zone,
        amount: usize,
    },
    Knockout {
        at: Zone,
        card: usize,
        amount: usize,
    },
}

struct Beat {
    effect: Effect,
    start: f32,
    length: f32,
}

pub(super) struct Motion {
    beats: Vec<Beat>,
    start: Instant,
    duration: Duration,
    span: f32,
    time: f32,
}

fn unit(view: &Value, seat: usize, slot: usize) -> Zone {
    if view["boards"][seat]["needs_promotion"] == true {
        Zone::Bench(seat, slot)
    } else if slot == 0 {
        Zone::Active(seat)
    } else {
        Zone::Bench(seat, slot - 1)
    }
}

fn destination(before: &Value, after: &Value, seat: usize, target: Target) -> Zone {
    match target {
        Target::Active(side) => Zone::Active(side),
        Target::Bench => unit(before, seat, list(&before["boards"][seat]["field"]).len()),
        Target::Unit(side, slot) => unit(before, side, slot),
        Target::Stadium => Zone::Stadium,
        Target::Discard => Zone::Discard(seat),
        Target::Deck => Zone::Deck(seat),
        Target::Hand => Zone::Hand(seat, list(&after["hand"]).len().saturating_sub(1)),
        Target::Play => Zone::Middle,
    }
}

impl Motion {
    pub(super) fn new(timeline: &Session, speed: usize) -> Option<Self> {
        let before = &timeline.previous_frame()?.view;
        let mut clip = Self::plan(before, &timeline.frame().view, timeline.cues(), speed)?;
        let mut slots = timeline.claimed_slots();
        for beat in &mut clip.beats {
            if let Effect::Prize { seat, source, .. } = &mut beat.effect
                && slots[*seat] != 0
            {
                *source = slots[*seat].trailing_zeros() as usize;
                slots[*seat] &= slots[*seat] - 1;
            }
        }
        Some(clip)
    }

    fn plan(before: &Value, after: &Value, cues: &[Cue], speed: usize) -> Option<Self> {
        let mut beats = Vec::new();
        let mut span: f32 = 0.;
        let mut push = |effect, start: f32, length: f32| {
            span = span.max(start + length);
            beats.push(Beat {
                effect,
                start,
                length,
            });
        };
        let attack = cues.iter().any(|c| matches!(c, Cue::Attack { .. }));
        let play = cues.iter().any(|c| matches!(c, Cue::Play { .. }));
        let impact = if attack {
            HIT
        } else if play {
            PLAY_IMPACT
        } else {
            0.
        };
        let mut plays = 0;
        for &cue in cues {
            match cue {
                Cue::Play {
                    seat,
                    hand,
                    card,
                    target,
                } => {
                    if before["turn"] == 0 && seat != num(&before["viewer"]) {
                        continue;
                    }
                    let mut to = destination(before, after, seat, target);
                    // An attached energy or tool should never hide its holder.
                    let replaces = match target {
                        Target::Unit(side, slot) => {
                            list(&after["boards"][side]["field"][slot]["stack"])
                                .last()
                                .and_then(Value::as_u64)
                                == Some(card as u64)
                        }
                        Target::Active(_) | Target::Bench => true,
                        Target::Stadium => {
                            if plays > 0 {
                                to = Zone::StadiumPartner;
                            }
                            true
                        }
                        _ => false,
                    };
                    push(
                        Effect::Play {
                            seat,
                            hand: hand.unwrap_or(usize::MAX),
                            card,
                            to,
                            replaces,
                        },
                        plays as f32 * 70.,
                        PLAY + LAND,
                    );
                    plays += 1;
                }
                Cue::Draw { seat, count } => {
                    // Never look up a drawn card by ID. Even for the viewer
                    // the new face is revealed by the hand tray on arrival.
                    let n = list(&after["hand"]).len();
                    let indexed = seat == num(&after["viewer"]) && n >= count;
                    let delay = 70_f32.min(430. / count.saturating_sub(1).max(1) as f32);
                    for i in 0..count {
                        let slot = if indexed { n - count + i } else { usize::MAX };
                        push(Effect::Draw { seat, slot }, impact + i as f32 * delay, DRAW);
                    }
                }
                Cue::Attack { seat } => {
                    let to = cues
                        .iter()
                        .filter_map(|c| match *c {
                            Cue::Damage {
                                seat: other, slot, ..
                            }
                            | Cue::Knockout {
                                seat: other, slot, ..
                            } if other != seat => Some(slot),
                            _ => None,
                        })
                        .min()
                        .map_or(Zone::Active(1 - seat), |slot| unit(before, 1 - seat, slot));
                    push(Effect::Strike { seat, to }, 0., ATTACK);
                }
                Cue::Damage {
                    seat,
                    slot,
                    after_slot,
                    amount,
                } => {
                    push(
                        Effect::Damage {
                            from: unit(before, seat, slot),
                            at: unit(after, seat, after_slot),
                            amount,
                        },
                        impact,
                        530.,
                    );
                }
                Cue::Knockout {
                    seat,
                    slot,
                    card,
                    amount,
                } => {
                    push(
                        Effect::Knockout {
                            at: unit(before, seat, slot),
                            card,
                            amount,
                        },
                        impact,
                        570.,
                    );
                }
            }
        }
        // The engine commits all selected prize positions atomically, even
        // when the player picked them one at a time. Prize cards do not count
        // as draws. Never infer or look up an opponent's hidden prize IDs.
        for seat in 0..2 {
            let old = num(&before["boards"][seat]["prize_count"]);
            let new = num(&after["boards"][seat]["prize_count"]);
            let count = old.saturating_sub(new).min(6);
            let draws: usize = cues
                .iter()
                .filter_map(|c| match c {
                    Cue::Draw { seat: s, count } if *s == seat => Some(*count),
                    _ => None,
                })
                .sum();
            let n = list(&after["hand"]).len().saturating_sub(draws);
            let visible = seat == num(&after["viewer"]) && n >= count;
            let start = if cues.iter().any(|c| matches!(c, Cue::Knockout { .. })) {
                impact + 155.
            } else {
                impact
            };
            for i in 0..count {
                let slot = if visible { n - count + i } else { usize::MAX };
                push(
                    Effect::Prize {
                        seat,
                        source: new + i,
                        slot,
                    },
                    start + 128. * i as f32,
                    585.,
                );
            }
        }
        if !list(&after["coins"]).is_empty() {
            push(Effect::Toss, 0., 830.);
        }
        if beats.is_empty() {
            return None;
        }
        let budget = RATES[speed].1 as f32;
        let duration =
            Duration::from_secs_f32((span * budget / RATES[1].1 as f32).min(budget * 0.92) / 1000.);
        Some(Self {
            beats,
            start: Instant::now(),
            duration,
            span,
            time: 0.,
        })
    }

    // The pointer already carried this card to the destination. Start at
    // landing without skipping any follow-up draws, hits or knockouts.
    pub(super) fn land_drop(&mut self) {
        if !self
            .beats
            .iter()
            .any(|b| matches!(b.effect, Effect::Play { .. }))
        {
            return;
        }
        let mut span: f32 = 0.;
        for beat in &mut self.beats {
            if matches!(beat.effect, Effect::Play { .. }) {
                beat.start -= PLAY;
            } else {
                beat.start = (beat.start - PLAY_IMPACT).max(0.);
            }
            span = span.max(beat.start + beat.length);
        }
        self.duration = self.duration.mul_f32(span / self.span);
        self.span = span;
    }

    // Negative time means this beat has not begun yet. Hold the old card
    // until impact, and keep newly arriving cards hidden until they land.
    fn sample(&self) -> impl Iterator<Item = (Effect, f32)> + '_ {
        self.beats.iter().filter_map(|b| {
            let t = (self.time - b.start) / b.length;
            (t < 1.).then_some((b.effect, t))
        })
    }
}

impl Session {
    pub(crate) fn stop_motion(&mut self) {
        self.motion = None;
    }

    pub(crate) fn tick(&mut self) -> bool {
        if let Some(m) = &mut self.motion {
            let elapsed = m.start.elapsed();
            if elapsed >= m.duration {
                self.stop_motion();
            } else {
                m.time = m.span * elapsed.as_secs_f32() / m.duration.as_secs_f32();
                return true;
            }
        }
        false
    }

    pub(super) fn hand_opacity(&self, seat: usize, slot: usize) -> f32 {
        let Some(m) = &self.motion else { return 1. };
        m.sample()
            .find_map(|(e, t)| match e {
                Effect::Prize {
                    seat: side,
                    slot: i,
                    ..
                }
                | Effect::Draw {
                    seat: side,
                    slot: i,
                } if side == seat && slot == i => Some(reveal(t)),
                _ => None,
            })
            .unwrap_or(1.)
    }

    // Count only the backs already at rest. No private hand order is used.
    pub(super) fn settled_backs(&self, seat: usize, count: usize) -> usize {
        let Some(m) = &self.motion else {
            return count;
        };
        let pending = m
            .sample()
            .filter(|(e, t)| {
                matches!(e, Effect::Draw { seat: side, .. } | Effect::Prize{seat:side,..} if *side == seat) && *t < 0.90
            })
            .count();
        count.saturating_sub(pending)
    }

    pub(super) fn pose(&self, zone: Zone, mut node: Div, width: f32) -> Div {
        let Some(m) = &self.motion else { return node };
        for (effect, t) in m.sample() {
            match effect {
                Effect::Play {
                    to, replaces: true, ..
                } if zone == to && t * (PLAY + LAND) < PLAY => {
                    return node.opacity(0.);
                }
                Effect::Strike { seat, .. } if zone == Zone::Active(seat) => {
                    let direction = if seat == num(&self.frame().view["viewer"]) {
                        -1.
                    } else {
                        1.
                    };
                    let lunge = if t < 0.20 {
                        -0.08 * smooth(t / 0.20)
                    } else if t < CONTACT {
                        -0.08 + 0.40 * smooth((t - 0.20) / (CONTACT - 0.20))
                    } else {
                        0.32 * (1. - smooth((t - CONTACT) / (1. - CONTACT)))
                    };
                    node = node.relative().top(px(width * direction * lunge));
                }
                // The backing row may have already compacted into the old
                // slot. Reveal the replacement only as the old face fades.
                Effect::Knockout { at, .. } if at == zone => {
                    node = node.opacity(smooth((t - 0.26) / 0.32));
                }
                Effect::Damage { at, .. } if at == zone && (0.0..0.5).contains(&t) => {
                    node = node.relative().left(px(shake(t) * width));
                }
                _ => {}
            }
        }
        node
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn shake(t: f32) -> f32 {
    (t * std::f32::consts::TAU * 5.).sin() * 0.075 * (1. - 2. * t).max(0.)
}

fn reveal(t: f32) -> f32 {
    smooth((t - 0.80) / 0.20)
}

// Smooth lift and settle. Re-evaluate both ends on every render to follow
// window resizing and the inspector without storing stale pixel positions.
fn flight(a: Spot, b: Spot, t: f32) -> Spot {
    let k = smooth(t);
    let lift = 4. * k * (1. - k);
    let scale = a.w.max(b.w);
    Spot {
        x: a.x + (b.x - a.x) * k,
        y: a.y + (b.y - a.y) * k - scale * 0.80 * lift,
        w: a.w + (b.w - a.w) * k + scale * 0.18 * lift,
    }
}

fn face(app: &Desktop, card: usize, w: f32) -> Div {
    let f = app.face(card);
    if w >= 64. || f.photo.is_some() {
        f.held(w)
    } else {
        f.frame(false)
            .w(px(w))
            .h(px(w / CARD_RATIO))
            .p(px(2.))
            .child(f.art(w * 0.52).size_full())
    }
}

fn floating(card: Div, p: Spot, color: u32, opacity: f32) -> Div {
    card.absolute()
        .left(px(p.x - p.w * 0.5))
        .top(px(p.y - p.w * 0.5 / CARD_RATIO))
        .opacity(opacity)
        .shadow(vec![
            BoxShadow::new(px(0.), px(5.), rgba(0x030819ca).into()).blur_radius(px(15.)),
            BoxShadow::new(px(0.), px(0.), rgb(color).opacity(0.78).into())
                .blur_radius(px(10.))
                .spread_radius(px(1.)),
        ])
}

fn popup(at: Spot, t: f32, amount: Option<usize>) -> Div {
    let (text, ink, bg) = match amount {
        Some(n) => (format!("−{n}"), skin().gold, 0x301c29),
        None => ("昏厥".into(), WHITE, 0xb82551),
    };
    let size = (at.w * 0.245).clamp(14., 24.) * (1. + 0.18 * (1. - smooth(t * 3.)));
    let rise = if amount.is_some() {
        0.48 + 0.43 * t
    } else {
        t * 0.20
    };
    row()
        .absolute()
        .left(px(at.x - 58.))
        .top(px((at.y - size * 0.78 - rise * at.w).max(2.)))
        .w(px(116.))
        .justify_center()
        .opacity(1. - smooth((t - 0.64) / 0.36))
        .child(
            bold(text, size, ink)
                .line_height(px(size * 1.42))
                .px(px(9.))
                .bg(rgb(bg))
                .border_1()
                .border_color(rgb(ink))
                .rounded(px(7.))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(3.), rgba(0x030514de).into()).blur_radius(px(7.)),
                ]),
        )
}

impl Session {
    pub(super) fn overlay(&self, app: &Desktop, layout: &playmat::Layout) -> Option<Div> {
        let motion = self.motion.as_ref()?;
        let before = &self.previous_frame()?.view;
        let after = &self.frame().view;
        let old = |zone| layout.anchor(before, zone);
        let now = |zone| layout.anchor(after, zone);
        let mut layer = div().absolute().inset_0();
        // Keep the defender visible between the declaration and the hit.
        for (effect, t) in motion.sample() {
            if let Effect::Knockout { at, card, .. } = effect {
                let mut p = old(at);
                let k = t.max(0.);
                p.x += p.w * shake(k);
                p.y += p.w * 0.22 * k;
                p.w *= 1. - smooth(k * 2.) * 0.35;
                if k < 0.50 {
                    layer = layer.child(floating(
                        face(app, card, p.w),
                        p,
                        skin().purple,
                        1. - smooth(k * 2.),
                    ));
                }
            }
        }
        for (effect, t) in motion.sample().filter(|(_, t)| *t >= 0.) {
            match effect {
                Effect::Prize { seat, source, slot } => {
                    let start = old(Zone::Prize(seat, source));
                    let dest = now(Zone::Hand(seat, slot));
                    let mut p = flight(start, dest, t);
                    p.w *= 1. + 0.44 * (t * std::f32::consts::PI).sin();
                    let mask = 1. - reveal(t);
                    let color = skin().gold;
                    layer = layer.child(fx::land(start, t, color));
                    for i in 1..=5 {
                        let trail = flight(start, dest, (t - i as f32 * 0.024).max(0.));
                        layer = layer.child(
                            div()
                                .absolute()
                                .left(px(trail.x))
                                .top(px(trail.y))
                                .size(px(11. - i as f32))
                                .rounded_full()
                                .bg(rgb(color))
                                .opacity(mask * 0.74),
                        );
                    }
                    layer = layer
                        .child(floating(app.back(p.w, seat), p, color, mask))
                        .child(
                            row()
                                .absolute()
                                .left(px(p.x - 50.))
                                .top(px(p.y - p.w * 0.72 - 20.))
                                .w(px(100.))
                                .justify_center()
                                .opacity(mask)
                                .child(tag("奖赏 +1", skin().nav, color)),
                        );
                    if t > 0.66 {
                        layer = layer.child(fx::land(dest, (t - 0.66) / 0.34, color));
                    }
                }
                Effect::Toss => {
                    let coins = list(&after["coins"]);
                    let mut icons = row().justify_center();
                    let mut labels = Vec::new();
                    let die = toss::uses_die(after);
                    for (i, c) in coins.iter().take(6).enumerate() {
                        icons = icons.child(toss::piece_styled(
                            c == true,
                            die,
                            self.cursor(),
                            i,
                            t / 0.68,
                            74.,
                            if die { app.prefs.die_skin } else { app.prefs.coin_skin },
                        ));
                        labels.push(toss::short(c == true, die, self.cursor(), i));
                    }
                    if coins.len() > 6 {
                        labels.push(format!("+{}", coins.len() - 6));
                    }
                    let at = now(Zone::Middle);
                    layer = layer.child(
                        col()
                            .absolute()
                            .left(px(0.))
                            .w_full()
                            .items_center()
                            .top(px(at.y - 59.))
                            .opacity(1. - smooth((t - 0.91) / 0.09))
                            .child(
                                col()
                                    .items_center()
                                    .px_4()
                                    .pb_2()
                                    .rounded(px(14.))
                                    .bg(rgba(0x060c23ee))
                                    .child(icons)
                                    .child(
                                        bold(labels.join("   "), 14., skin().gold)
                                            .opacity(if t >= 0.68 { 1. } else { 0. }),
                                    ),
                            ),
                    );
                }
                Effect::Draw { seat, slot } => {
                    let p = flight(old(Zone::Deck(seat)), now(Zone::Hand(seat, slot)), t);
                    layer = layer.child(floating(
                        app.back(p.w, seat),
                        p,
                        colors(seat).0,
                        1. - reveal(t),
                    ));
                }
                Effect::Play {
                    seat,
                    hand,
                    card,
                    to,
                    replaces,
                } => {
                    let dest = now(to);
                    let ms = t * (PLAY + LAND);
                    let color = colors(seat).0;
                    if ms < PLAY {
                        let p = flight(old(Zone::Hand(seat, hand)), dest, ms / PLAY);
                        layer = layer.child(floating(face(app, card, p.w), p, color, 1.));
                    } else {
                        let k = (ms - PLAY) / LAND;
                        if !replaces {
                            layer = layer.child(floating(
                                face(app, card, dest.w),
                                dest,
                                color,
                                1. - smooth(k),
                            ));
                        }
                        layer = layer.child(fx::land(dest, k, color));
                    }
                }
                Effect::Strike { seat, to } => {
                    layer = layer.child(fx::strike(
                        old(Zone::Active(seat)),
                        old(to),
                        t,
                        colors(seat).0,
                    ));
                }
                Effect::Damage { from, at, amount } => {
                    // Simultaneous KOs can move this survivor into the slot of
                    // a departing card. Keep their damage numbers separate.
                    let p = if from != at
                        && motion.sample().any(
                            |(other, _)| matches!(other, Effect::Knockout { at: z, .. } if z == at),
                        ) {
                        old(from)
                    } else {
                        now(at)
                    };
                    layer = layer.child(popup(p, t, Some(amount)));
                }
                Effect::Knockout { at, amount, .. } => {
                    let p = old(at);
                    layer = layer.child(fx::shatter(p, t, skin().purple));
                    if amount > 0 {
                        layer = layer.child(popup(p, t, Some(amount)));
                    }
                    if t > 0.14 {
                        layer = layer.child(popup(p, (t - 0.14) / 0.86, None));
                    }
                }
            }
        }
        Some(layer)
    }
}

#[cfg(test)]
mod tests;
