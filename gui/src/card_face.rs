//! Native cards remain available as the fallback and readable rules view.
pub(crate) mod peek;
use super::*;
use gpui::{
    Background, BoxShadow, Div, ObjectFit, PathBuilder, canvas, div, linear_color_stop,
    linear_gradient, point, rgba,
};
use gpui_component::scroll::ScrollableElement;
use serde_json::Value;

/// Width / height of a standard 63 × 88 mm card, including its outer frame.
pub(super) const CARD_RATIO: f32 = 63.0 / 88.0;

use cardlab::card_art::{Palette, art_seed, highlights, palette, stripe_layout};

// Printed text always sits on light stock, independently of the desktop theme.
const PRINT: u32 = 0x10233f;
const FINE_PRINT: u32 = 0x455771;
const ABILITY: u32 = 0xb72c49;

// Above the grid's maximum size, scale the cover's lettering with the card.
fn print_scale(width: f32) -> f32 {
    (width / 186.).clamp(1., 1.32)
}

fn gradient(a: u32, b: u32, angle: f32) -> Background {
    linear_gradient(
        angle,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}

// Clip the foil pattern to its own window. The seed changes the stripes and
// glints between printings without any dependency on battle randomness.
fn foil(seed: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, win, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w < 1. || h < 1. {
                return;
            }
            // The SVG and the live face use the same 560 × 250 illustration
            // window. Render at the current size, avoiding decoded full-size
            // SVG textures for every card in the library.
            let pos = |x: f32, y: f32| {
                point(
                    bounds.origin.x + px((x - 35.) * w / 560.),
                    bounds.origin.y + px((y - 119.) * h / 250.),
                )
            };
            let (angle, pitch) = stripe_layout(seed);
            let (sin, cos) = (angle as f32).to_radians().sin_cos();
            let rotate = |x: f32, y: f32| pos(x * cos - y * sin, x * sin + y * cos);
            let mut pattern = PathBuilder::fill();
            for j in -14..=14 {
                for (offset, width) in [(0., 19.), (24., 3.)] {
                    let left = j as f32 * pitch as f32 + offset;
                    let right = left + width;
                    pattern.move_to(rotate(left, -720.));
                    pattern.line_to(rotate(right, -720.));
                    pattern.line_to(rotate(right, 720.));
                    pattern.line_to(rotate(left, 720.));
                    pattern.close();
                }
            }
            if let Ok(path) = pattern.build() {
                win.paint_path(path, rgba(0xffffff20))
            }
            // Soft facets on opposite edges, away from the central emblem.
            let mut facets = PathBuilder::fill();
            for points in [
                [(35., 119.), (338., 119.), (166., 165.), (35., 277.)],
                [(595., 369.), (300., 369.), (464., 316.), (595., 213.)],
            ] {
                let [(x, y), rest @ ..] = points;
                facets.move_to(pos(x, y));
                for (x, y) in rest {
                    facets.line_to(pos(x, y));
                }
                facets.close();
            }
            if let Ok(path) = facets.build() {
                win.paint_path(path, rgba(0xffffff34));
            }
            // Reference coordinates preserve each printing's constellation.
            // Scale glints uniformly even on a narrow hand or bench portrait.
            let mut glints = PathBuilder::fill();
            for (x, y, d) in highlights(seed) {
                let center = pos(x as f32, y as f32);
                let d = d as f32 * (w / 560.).min(h / 250.);
                let glint = |x: f32, y: f32| point(center.x + px(x * d), center.y + px(y * d));
                glints.move_to(glint(0., -1.25));
                for (x, y) in [
                    (0.25, -0.25),
                    (1., 0.),
                    (0.25, 0.25),
                    (0., 1.25),
                    (-0.25, 0.25),
                    (-1., 0.),
                    (-0.25, -0.25),
                ] {
                    glints.line_to(glint(x, y));
                }
                glints.close();
            }
            if let Ok(path) = glints.build() {
                win.paint_path(path, rgba(0xffffffdb))
            }
        },
    )
    .absolute()
    .inset_0()
}

#[derive(Clone, Copy)]
pub(super) enum Tiles {
    Deck(usize),
    Catalog,
    Zone,
}

pub(super) struct CardFace<'a> {
    pub(super) photo: Option<art_mod::Photo>,
    pub name: &'a str,
    number: &'a str,
    mark: &'a str,
    release: Option<&'a str>,
    variants: usize,
    subtype: &'a str,
    kind: &'a str,
    group: Group,
    raw: &'a Value,
    p: Palette,
    seed: u32,
}
impl Desktop {
    pub(super) fn face(&self, i: usize) -> CardFace<'_> {
        let lib = &self.lib;
        let ix = &lib.index;
        let card = &lib.c.cards[i];
        let raw = lib.c.source(&card.id).expect("compiled card has a source");
        let subtype = ix.subtype(i);
        let kind = if ix.element(i).is_empty() {
            subtype
        } else {
            ix.element(i)
        };
        let seed = art_seed(lib.region, ix.printing(i));
        let print = lib.c.printing(i);
        CardFace {
            photo: self.art.photo(i),
            name: &card.name,
            number: ix.printing(i),
            mark: print.map_or_else(
                || read(&raw["regulation_mark"]),
                |p| p.regulation_mark.as_str(),
            ),
            release: print.and_then(|p| p.release_date.as_deref()),
            variants: lib.c.versions(i).len(),
            subtype,
            kind,
            group: ix.group(i),
            raw,
            p: palette(kind),
            seed,
        }
    }
}

impl CardFace<'_> {
    fn full_card(&self, native: Div, width: f32) -> Div {
        let Some(photo) = &self.photo else {
            return native;
        };
        let radius = width * 0.055;
        div()
            .w(px(width))
            .h(px(width / CARD_RATIO))
            .flex_shrink_0()
            .rounded(px(radius))
            .child(photo.or(native, ObjectFit::Contain, radius))
    }

    // The playmat also has small portrait slots next to live HP, tools and energy.
    pub(super) fn portrait(&self, diameter: f32) -> Div {
        let native = self.art(diameter);
        let Some(photo) = &self.photo else {
            return native;
        };
        div()
            .overflow_hidden()
            .child(photo.or(native.size_full(), ObjectFit::Cover, 3.))
    }

    pub(super) fn frame(&self, large: bool) -> Div {
        col()
            .rounded(px(if large { 21. } else { 10. }))
            .p(px(if large { 7. } else { 3. }))
            .border_1()
            .border_color(rgb(0xcad9ed))
            .bg(gradient(0xffffff, 0x819bbd, 140.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(2.), rgba(0x050c2366).into()).blur_radius(px(5.)),
            ])
    }
    pub(super) fn paper(&self, large: bool) -> Div {
        col()
            .size_full()
            .overflow_hidden()
            .rounded(px(if large { 14. } else { 6. }))
            .border_1()
            .border_color(rgb(self.p.ink).opacity(0.36))
            .bg(gradient(self.p.paper, 0xfffefb, 160.))
    }
    pub(super) fn art(&self, diameter: f32) -> Div {
        let p = self.p;
        let radius = if self.group == Group::Trainer {
            diameter * 0.23
        } else {
            diameter
        };
        let seal = row()
            .size(px(diameter))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(radius))
            .border_color(rgba(0xfffffff0))
            .border_1()
            .bg(gradient(p.mid, p.ink, 158.))
            .shadow(vec![
                BoxShadow::new(
                    px(0.),
                    px(diameter * 0.045),
                    rgb(p.ink).opacity(0.65).into(),
                )
                .blur_radius(px(diameter * 0.105)),
            ])
            .child(sigils::emblem(self.kind, diameter * 0.69, WHITE));
        let halo = row()
            .rounded(px(radius * 1.16))
            .justify_center()
            .size(px(diameter * 1.16))
            .flex_shrink_0()
            .border_1()
            .border_color(rgba(0xffffffb8))
            .bg(gradient(WHITE, p.light, 152.).opacity(0.65))
            .child(seal);
        row()
            .relative()
            .justify_center()
            .overflow_hidden()
            .rounded(px(4.))
            .bg(gradient(p.light, p.mid, 136.))
            .child(foil(self.seed))
            .child(halo)
    }
    pub(super) fn thumbnail(&self) -> Div {
        let native = col()
            .flex_shrink_0()
            .w(px(25.))
            .h(px(25. / CARD_RATIO))
            .p(px(2.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(0xd4dff1))
            .bg(gradient(self.p.paper, WHITE, 135.))
            .child(div().w(px(10.)).h(px(2.)).bg(rgb(self.p.ink)).mb(px(2.)))
            .child(
                row()
                    .justify_center()
                    .rounded(px(2.))
                    .h(px(17.))
                    .bg(gradient(self.p.mid, self.p.ink, 160.))
                    .child(sigils::emblem(self.kind, 13., WHITE)),
            )
            .child(div().mt(px(3.)).h(px(2.)).bg(rgb(self.p.mid)));
        self.full_card(native, 25.)
    }
    fn chip(&self, size: f32) -> Div {
        bold(self.subtype, size, WHITE)
            .bg(rgb(self.p.ink))
            .rounded_full()
            .px(px(size * 0.48))
            .line_height(px(size * 1.48))
            .flex_shrink_0()
            .whitespace_nowrap()
    }

    fn hp(&self, size: f32) -> Div {
        row()
            .flex_shrink_0()
            .gap(px(size * 0.13))
            .when_some(self.raw["hp"].as_u64(), |d, hp| {
                d.child(bold("HP", size * 0.62, self.p.ink).line_height(px(size)))
                    .child(bold(hp.to_string(), size, PRINT).line_height(px(size * 1.1)))
            })
            .child(energy_token(self.kind, size * 1.04))
    }

    fn small_title(&self, width: f32, held: bool) -> Div {
        let scale = print_scale(width);
        let size = if held {
            (width * 0.145).clamp(10., 12.)
        } else {
            (width * 0.093).clamp(12., 15. * scale)
        };
        let mut title = col().flex_shrink_0().gap(px(1.));
        if held && self.group == Group::Pokemon && width < 80. {
            title = title.child(
                row()
                    .justify_between()
                    .child(bold(self.subtype, 8., self.p.ink))
                    .child(self.hp(8.)),
            );
        } else if self.group == Group::Pokemon {
            title = title.child(
                row()
                    .justify_between()
                    .child(self.chip(if held { 8. } else { 9.5 * scale }))
                    .child(self.hp(if held { 9. } else { 13. * scale })),
            );
        } else {
            let mut line = row().justify_between();
            if !held {
                line = line.child(bold(
                    if self.group == Group::Trainer {
                        "TRAINER"
                    } else {
                        "ENERGY"
                    },
                    10. * scale,
                    self.p.ink,
                ));
            }
            title = title.child(line.child(self.chip(if held { 8. } else { 9.5 * scale })));
        }
        title.child(
            bold(self.name, size, PRINT)
                .line_height(px(size * 1.2))
                .whitespace_normal()
                .line_clamp(2),
        )
    }

    // The picture window is a recessed frame around a locally drawn abstract pattern.
    fn picture(&self, diameter: f32, rim: f32) -> Div {
        col()
            .rounded(px(rim + 3.))
            .p(px(rim))
            .border_1()
            .border_color(rgb(self.p.ink).opacity(0.45))
            .bg(gradient(WHITE, 0x9eb2cb, 145.))
            .child(self.art(diameter).size_full())
    }

    // Some basic Energy records only repeat the name in their text field.
    fn effect(&self) -> String {
        let card_text = read(&self.raw["text"]);
        if self.group == Group::Energy && self.kind != self.subtype && card_text == self.name {
            let kind = read(&self.raw["types"][0]);
            if !kind.is_empty() && kind.is_ascii() {
                format!("Provides 1 {kind} Energy.")
            } else {
                ui_format!("提供 1 个【{}】能量。", "Provides 1 {} Energy.", self.kind)
            }
        } else {
            card_text.to_owned()
        }
    }
    // Card-sized summary. The zoomed view shows all moves and rules.
    fn summary(&self, width: f32) -> Div {
        let scale = print_scale(width);
        let mut text = col()
            .justify_center()
            .flex_shrink_0()
            .h(px(34. * scale))
            .overflow_hidden();
        if self.group != Group::Pokemon {
            let effect = list(&self.raw["rules"])
                .first()
                .map(|v| read(v).to_string())
                .unwrap_or_else(|| self.effect());
            return text.child(
                label(effect, 11. * scale, PRINT)
                    .line_height(px(15. * scale))
                    .line_clamp(2),
            );
        }
        for (ability, part) in list(&self.raw["abilities"])
            .iter()
            .map(|v| (true, v))
            .chain(list(&self.raw["attacks"]).iter().map(|v| (false, v)))
            .take(2)
        {
            let mut line = row().gap(px(3.)).flex_shrink_0().h(px(16. * scale));
            if ability {
                line = line.child(
                    bold("特性", 9. * scale, WHITE)
                        .px(px(3.))
                        .rounded_full()
                        .bg(rgb(ABILITY)),
                );
            } else {
                let cost = list(&part["cost"]);
                let diameter = if width < 147. || cost.len() > 3 {
                    9.
                } else {
                    11.
                };
                let mut payment = row().gap(px(1.)).flex_shrink_0();
                if cost.is_empty() {
                    payment = payment.child(bold("0", 10., self.p.ink))
                }
                for kind in cost {
                    payment = payment.child(energy_token(read(kind), diameter * scale));
                }
                line = line.child(payment);
            }
            text = text.child(
                line.child(
                    bold(read(&part["name"]), 11. * scale, PRINT)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(bold(read(&part["damage"]), 12. * scale, PRINT).whitespace_nowrap()),
            );
        }
        text
    }

    fn small_stats(&self) -> Div {
        let mut line = row()
            .flex_shrink_0()
            .justify_between()
            .h(px(17.))
            .border_t_1()
            .border_color(rgba(0x19273830));
        for (key, caption) in [("weaknesses", "弱"), ("resistances", "抗")] {
            let mut block = row().gap(px(1.)).child(bold(caption, 9., self.p.ink));
            if let Some(ty) = list(&self.raw[key]).first() {
                block = block
                    .child(energy_token(read(&ty["type"]), 10.))
                    .child(bold(read(&ty["value"]), 9., PRINT));
            } else {
                block = block.child(label("—", 9., FINE_PRINT));
            }
            line = line.child(block);
        }
        line.child(
            row()
                .gap(px(2.))
                .child(bold("撤", 9., self.p.ink))
                .child(bold(num(&self.raw["retreat"]).to_string(), 10., PRINT)),
        )
    }

    pub(super) fn tile(&self, i: usize, width: f32, count: usize, mode: Tiles, cx: &mut Cx) -> Div {
        let edit = matches!(mode, Tiles::Catalog);
        let height = width / CARD_RATIO;
        let p = self.p;
        let mut footer = row()
            .gap(px(3.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgba(0x10204023))
            .h(px(if edit { 26. } else { 20. }));
        footer = footer.child(label(self.number, 10., p.ink).flex_1().truncate());
        if count > 0 {
            let number = if matches!(mode, Tiles::Zone) {
                format!("#{count}")
            } else {
                format!("×{count}")
            };
            footer = footer.child(bold(number, 12., p.ink).whitespace_nowrap());
        }
        if let Tiles::Deck(side) = mode
            && self.variants > 1
        {
            footer = footer.child(
                hit(cx, Cmd::Prints(Some(side), i))
                    .px(px(4.))
                    .rounded(px(3.))
                    .bg(rgb(p.ink))
                    .hover(|d| d.bg(rgb(PRINT)))
                    .child(bold("换图", 10., WHITE)),
            );
        }
        if edit {
            footer = footer.child(
                button(cx, "＋", Cmd::Add(i), Tone::Primary)
                    .size(px(22.))
                    .px_0()
                    .rounded(px(6.)),
            );
        }
        let extra = if self.group == Group::Pokemon {
            0.
        } else {
            17.
        };
        let visual = if edit {
            collection::EditorPane::Catalog.details(i, width, cx)
        } else {
            hit(cx, Cmd::Detail(i))
        }
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .card_tip(i, cx)
        .hover(|s| s.opacity(0.83));
        let native = col()
            .size_full()
            .child(self.small_title(width, false))
            .child(
                self.picture(((height - 144. + extra) * 0.66).clamp(18., 76.), 1.5)
                    .flex_1()
                    .min_h_0()
                    .my(px(2.)),
            )
            .child(self.summary(width))
            .when(self.group == Group::Pokemon, |d| {
                d.child(self.small_stats())
            });
        let visual = match &self.photo {
            Some(photo) => visual.child(photo.or(native, ObjectFit::Contain, 5.)),
            None => visual.child(native),
        };
        self.frame(false)
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .child(
                self.paper(false)
                    .px(px(5.))
                    .pt(px(3.))
                    .child(visual)
                    .child(footer),
            )
    }
    /// Non-interactive deck cover. The entire stack shares one click target.
    pub(super) fn showcase(&self, width: f32) -> Div {
        let rim = width * 0.022;
        let scale = print_scale(width);
        let footer = row()
            .h(px(19. * scale))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgba(0x10204023))
            .child(
                bold(self.number, 10. * scale, self.p.ink)
                    .flex_1()
                    .truncate(),
            )
            .when(!self.mark.is_empty(), |line| {
                line.child(
                    bold(self.mark, 9. * scale, WHITE)
                        .px(px(4.))
                        .rounded(px(3.))
                        .bg(rgb(self.p.ink)),
                )
            });
        let native = self
            .frame(false)
            .w(px(width))
            .h(px(width / CARD_RATIO))
            .flex_shrink_0()
            .p(px(rim))
            .rounded(px(3.2 * rim))
            .border_color(rgb(WHITE))
            .bg(gradient(WHITE, 0x93aace, 154.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(9.), rgba(0x02091bc0).into()).blur_radius(px(18.)),
                BoxShadow::new(px(0.), px(0.), rgb(self.p.light).opacity(0.38).into())
                    .blur_radius(px(20.)),
            ])
            .child(
                self.paper(false)
                    .rounded(px(2.2 * rim))
                    .px(px(1.55 * rim))
                    .pt(px(rim))
                    .child(self.small_title(width, false))
                    .child(
                        self.picture(((width - 70.) * 0.56).max(18.), rim * 0.46)
                            .flex_1()
                            .min_h_0()
                            .my(px(rim * 0.78)),
                    )
                    .child(self.summary(width))
                    .when(self.group == Group::Pokemon, |d| {
                        d.child(self.small_stats())
                    })
                    .child(footer),
            );
        self.full_card(native, width)
    }

    pub(super) fn held(&self, width: f32) -> Div {
        let height = width / CARD_RATIO;
        let native = self
            .frame(false)
            .p(px(2.))
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .child(
                self.paper(false)
                    .px(px(3.))
                    .py(px(2.))
                    .child(self.small_title(width, true))
                    .child(
                        self.art(((height - 66.) * 0.70).clamp(12., 48.))
                            .flex_1()
                            .min_h_0()
                            .my(px(2.)),
                    )
                    .child(
                        label(self.number, if width < 85. { 8. } else { 10. }, self.p.ink)
                            .line_height(px(12.))
                            .truncate()
                            .flex_shrink_0(),
                    ),
            );
        self.full_card(native, width)
    }
}

fn energy(key: &str) -> &str {
    match key {
        "Grass" => "草",
        "Fire" => "火",
        "Water" => "水",
        "Lightning" => "雷",
        "Psychic" => "超",
        "Fighting" => "斗",
        "Darkness" => "恶",
        "Metal" => "钢",
        "Dragon" => "龙",
        "Colorless" => "无色",
        k => k,
    }
}

pub(super) fn energy_token(kind: &str, diameter: f32) -> Div {
    let k = energy(kind);
    let p = palette(k);
    row()
        .justify_center()
        .size(px(diameter))
        .rounded_full()
        .flex_shrink_0()
        .bg(gradient(p.mid, p.ink, 155.))
        .child(sigils::emblem(k, diameter * 0.72, WHITE))
}

impl CardFace<'_> {
    fn rules(&self) -> impl IntoElement {
        let p = self.p;
        let mut content = col()
            .id(SharedString::from(format!("rules-{}", self.number)))
            .flex_1()
            .py(px(8.))
            .pr(px(8.));
        for key in ["abilities", "attacks"] {
            for part in list(&self.raw[key]) {
                let cost = list(&part["cost"]);
                let mut payment = row().gap(px(3.)).flex_shrink_0();
                if key == "abilities" {
                    payment = payment.child(tag("特性", WHITE, ABILITY).rounded_full());
                } else if cost.is_empty() {
                    payment = payment.child(tag("无需能量", p.ink, WHITE));
                } else {
                    for e in cost {
                        let kind = read(e);
                        payment = payment.child(
                            col()
                                .items_center()
                                .child(energy_token(kind, 22.))
                                .child(bold(energy(kind), 10., FINE_PRINT).whitespace_nowrap()),
                        );
                    }
                }
                let title = row()
                    .gap(px(10.))
                    .flex_shrink_0()
                    .child(payment)
                    .child(
                        bold(read(&part["name"]), 18., PRINT)
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal(),
                    )
                    .child(bold(read(&part["damage"]), 23., PRINT).whitespace_nowrap());
                let mut section = col()
                    .gap(px(5.))
                    .flex_shrink_0()
                    .py(px(9.))
                    .border_b_1()
                    .border_color(rgba(0x19273835))
                    .child(title);
                if !read(&part["text"]).is_empty() {
                    section =
                        section.child(label(read(&part["text"]), 14., PRINT).whitespace_normal());
                }
                content = content.child(section);
            }
        }
        let rules = list(&self.raw["rules"]);
        if rules.is_empty() && self.group != Group::Pokemon {
            content = content.child(label(self.effect(), 15., PRINT).py_2().flex_shrink_0());
        }
        for (index, rule) in rules.iter().enumerate() {
            let prominent = self.group != Group::Pokemon && index == 0;
            content = content.child(
                label(
                    read(rule),
                    if prominent { 16. } else { 13. },
                    if prominent { PRINT } else { FINE_PRINT },
                )
                .whitespace_normal()
                .py(px(7.))
                .flex_shrink_0(),
            );
        }
        content.overflow_y_scrollbar()
    }
    fn stats(&self) -> Div {
        let mut stats = row()
            .justify_between()
            .flex_shrink_0()
            .py(px(6.))
            .px(px(8.))
            .rounded(px(6.))
            .bg(gradient(self.p.paper, WHITE, 180.))
            .border_1()
            .border_color(rgba(0x19273835));
        for (key, caption) in [("weaknesses", "弱点"), ("resistances", "抵抗")] {
            let mut block = row().gap(px(4.)).child(bold(caption, 13., self.p.ink));
            let types = list(&self.raw[key]);
            if types.is_empty() {
                block = block.child(label("—", 13., FINE_PRINT));
            }
            for ty in types {
                let k = read(&ty["type"]);
                block = block.child(energy_token(k, 18.)).child(bold(
                    format!("{}{}", k, read(&ty["value"])),
                    13.,
                    PRINT,
                ));
            }
            stats = stats.child(block);
        }
        let retreat = num(&self.raw["retreat"]);
        let mut cost = row().gap(px(2.)).child(bold("撤退", 13., self.p.ink));
        if retreat == 0 {
            cost = cost.child(label("0", 13., FINE_PRINT));
        }
        for _ in 0..retreat {
            cost = cost.child(energy_token("无色", 17.));
        }
        stats.child(cost)
    }

    fn title(&self) -> Div {
        let name = bold(self.name, 23., PRINT)
            .whitespace_normal()
            .line_height(px(29.));
        let mut header = col().flex_shrink_0().mb(px(7.)).gap(px(4.));
        match self.group {
            Group::Pokemon => {
                let stage = self.chip(13.);
                let line = row()
                    .gap(px(8.))
                    .child(stage)
                    .child(name.flex_1().min_w_0())
                    .child(self.hp(26.));
                header = header.child(line);
                let from = read(&self.raw["evolves_from"]);
                if !from.is_empty() {
                    header = header.child(label(
                        ui_format!("由 {from} 进化", "Evolves from {from}"),
                        12.,
                        self.p.ink,
                    ));
                }
            }
            Group::Trainer | Group::Energy => {
                let category = if self.group == Group::Energy {
                    "ENERGY"
                } else {
                    "TRAINER"
                };
                header = header
                    .child(
                        row()
                            .justify_between()
                            .child(bold(category, 15., self.p.ink))
                            .child(self.chip(13.)),
                    )
                    .child(name);
            }
        }
        header
    }

    pub(super) fn zoom(&self, win: &Window, back: bool, text: bool, cx: &mut Cx) -> Div {
        let p = self.p;
        let viewport = win.viewport_size();
        // Let large windows show more of the original scan. Leave room on
        // either side for the controls even if the window is unusually tall.
        let available =
            (f32::from(viewport.height) - 50.).min((f32::from(viewport.width) - 210.) / CARD_RATIO);
        let h = if self.photo.is_some() {
            available
        } else {
            available.min(703.)
        };
        let w = h * CARD_RATIO;
        let hero_h = match self.group {
            Group::Energy if self.kind != self.subtype => h * 0.51,
            Group::Energy | Group::Trainer => h * 0.36,
            Group::Pokemon => h * 0.31,
        };
        let card = self
            .frame(true)
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .shadow(vec![
                BoxShadow::new(px(0.), px(18.), rgba(0x000416aa).into()).blur_radius(px(40.)),
                BoxShadow::new(px(0.), px(0.), rgb(p.light).opacity(0.38).into())
                    .blur_radius(px(55.)),
            ])
            .child(
                self.paper(true)
                    .px(px(14.))
                    .pt(px(10.))
                    .pb(px(9.))
                    .child(self.title())
                    .child(
                        self.picture(hero_h * 0.62, 4.)
                            .h(px(hero_h))
                            .flex_shrink_0(),
                    )
                    .child(self.rules())
                    .when(self.group == Group::Pokemon, |d| d.child(self.stats()))
                    .child(
                        row()
                            .mt(px(7.))
                            .gap(px(6.))
                            .flex_shrink_0()
                            .child(bold(self.number, 13., p.ink))
                            .when(!self.mark.is_empty(), |r| {
                                r.child(
                                    bold(self.mark, 11., WHITE)
                                        .px(px(5.))
                                        .rounded(px(3.))
                                        .bg(rgb(p.ink)),
                                )
                            })
                            .child(spacer())
                            .when_some(self.release, |r, day| {
                                r.child(label(
                                    ui_format!("发行日期 {day}", "Released {day}"),
                                    12.,
                                    FINE_PRINT,
                                ))
                                .child(spacer())
                            })
                            .child(bold(self.group.name(), 12., p.ink)),
                    ),
            );
        let card = if text { card } else { self.full_card(card, w) };
        let close = button(
            cx,
            if back { "返回" } else { "关闭" },
            Cmd::Close,
            Tone::Outline,
        );
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x02091adb))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div().relative().child(card).child(
                    col()
                        .absolute()
                        .top_0()
                        .right(px(-93.))
                        .gap_2()
                        .child(close)
                        .when(self.photo.is_some(), |controls| {
                            controls.child(button(
                                cx,
                                if text { "看卡图" } else { "看卡文" },
                                Cmd::ToggleCardText,
                                Tone::Selected,
                            ))
                        }),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use decks::CardIndex;
    use std::path::Path;

    #[test]
    fn thumbnail_hand_and_cover_keep_the_printed_outer_ratio() {
        let raw = serde_json::json!({"hp": 150});
        let face = CardFace {
            photo: None,
            name: "Example",
            number: "TEST-001",
            mark: "H",
            release: None,
            variants: 1,
            subtype: "基础",
            kind: "水",
            group: Group::Pokemon,
            raw: &raw,
            p: palette("水"),
            seed: 1,
        };
        let check = |mut card: Div, width: f32| {
            let size = &card.style().size;
            assert_eq!(size.width, Some(px(width).into()));
            assert_eq!(size.height, Some(px(width / (63. / 88.)).into()));
        };
        check(face.thumbnail(), 25.);
        for width in [62., 63., 80., 105.] {
            check(face.held(width), width);
        }
        for width in [146., 186., 244.] {
            check(face.showcase(width), width);
        }
    }

    #[test]
    fn bilingual_cards_have_faces_and_recognized_energy_costs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        for region in ["zh-CN", "en"] {
            let catalog =
                Catalog::from_library(root.join("data"), region, Default::default()).unwrap();
            let index = CardIndex::new(&catalog);
            for (i, card) in catalog.cards.iter().enumerate() {
                let raw = catalog.source(&card.id).unwrap();
                assert!(!index.printing(i).is_empty());
                assert!(!index.subtype(i).is_empty());
                for movement in list(&raw["attacks"]) {
                    for cost in list(&movement["cost"]) {
                        assert!(SYMBOLS.contains(&energy(read(cost))), "{}: {cost}", card.id);
                    }
                }
            }
        }
    }
}
