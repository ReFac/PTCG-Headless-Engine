//! Preview only. Picking display cards must not affect deck order or consume a game seed.
use super::*;
use cardlab::cards::Kind;
use gpui::{
    BoxShadow, Div, Image, ImageFormat, ObjectFit, StyledImage, div, img, linear_color_stop,
    linear_gradient, rgba,
};
use std::sync::Arc;

type Art = Arc<Image>;
fn svg(bytes: impl Into<Vec<u8>>) -> Art {
    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.into()))
}

#[derive(Clone, Copy)]
enum Icon {
    Play,
    Deck,
    Person,
    Monitor,
    Swap,
    List,
    Dice,
    Edit,
    Left,
    Right,
    Down,
    Globe,
}
fn icon(kind: Icon, size: f32, color: u32) -> impl IntoElement {
    let path = match kind {
        Icon::Play => "M6 3L21 12 6 21Z",
        Icon::Deck => "M2 7L12 2 22 7 12 12ZM2 12L12 17 22 12M2 17L12 22 22 17",
        Icon::Person => {
            "M16.5 7A4.5 4.5 0 1 0 7.5 7 4.5 4.5 0 1 0 16.5 7M4 21V19C4 12 20 12 20 19V21Z"
        }
        Icon::Monitor => {
            "M4 3H20Q22 3 22 5V15Q22 17 20 17H4Q2 17 2 15V5Q2 3 4 3ZM3 13.5H21M12 17V21M7 21H17"
        }
        Icon::Swap => "M3 7H20L16 3M21 17H4L8 21",
        Icon::List => "M4 5H5M4 12H5M4 19H5M10 5H21M10 12H21M10 19H21",
        Icon::Dice => {
            "M6 3H18Q21 3 21 6V18Q21 21 18 21H6Q3 21 3 18V6Q3 3 6 3ZM8 8V8.3M16 8V8.3M8 16V16.3M16 16V16.3M12 12V12.3"
        }
        Icon::Edit => "M3 21L4 16 17 3 21 7 8 20ZM14 6L18 10",
        Icon::Left => "M15 5L8 12 15 19",
        Icon::Right => "M9 5L16 12 9 19",
        Icon::Down => "M5 9L12 16 19 9",
        Icon::Globe => {
            "M22 12A10 10 0 1 0 2 12 10 10 0 1 0 22 12M2 12H22M12 2C5 7 5 17 12 22 19 17 19 7 12 2Z"
        }
    };
    let fill = if matches!(kind, Icon::Play) {
        "currentColor"
    } else {
        "none"
    };
    let data = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 24 24" color="#{color:06x}"><path d="{path}" fill="{fill}" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
    );
    img(svg(data)).size(px(size)).flex_shrink_0()
}

fn glow(color: u32, radius: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), rgba(color).into()).blur_radius(px(radius))
}

impl Desktop {
    pub(super) fn nav(&self, cx: &mut Cx) -> impl IntoElement {
        let playing = self.page == Page::Match;
        let mods = button(
            cx,
            "Mod 管理器",
            Cmd::ArtMods(ArtTab::Faces),
            if self.art.enabled() {
                Tone::Selected
            } else {
                Tone::Dark
            },
        );
        let mut bar = row()
            .h(px(if playing { 52. } else { 68. }))
            .flex_shrink_0()
            .px(px(16.))
            .gap(px(8.))
            .bg(rgb(skin().nav))
            .border_b_1()
            .border_color(rgb(skin().edge))
            .child(
                row()
                    .gap(px(6.))
                    .child(img(svg(include_bytes!("../assets/icon.svg").as_slice())).size(px(41.)))
                    .child(bold("PTCG-headless", 16., skin().teal).whitespace_nowrap()),
            )
            .child(line_v());
        if playing {
            bar = bar
                .child(bold(self.mode.label(), 14., skin().ink))
                .when(
                    self.session.as_ref().is_some_and(Session::is_replay),
                    |bar| bar.child(tag("回放", skin().teal, skin().mint)),
                )
                .when(self.mode == Mode::Watch, |d| {
                    d.when_some(self.session.as_ref().and_then(Session::seed), |d, seed| {
                        d.child(
                            label(
                                ui_format!("种子  {seed}", "Seed  {seed}"),
                                12.,
                                skin().muted,
                            )
                            .truncate()
                            .max_w(px(112.)),
                        )
                    })
                })
                .child(spacer())
                .child(label(
                    if self.lib.region == "en" {
                        "英文标准"
                    } else {
                        "CN 标准"
                    },
                    13.,
                    skin().slate,
                ))
                .child(button(
                    cx,
                    if self.motion_enabled {
                        "动效开"
                    } else {
                        "动效关"
                    },
                    Cmd::ToggleMotion,
                    if self.motion_enabled {
                        Tone::Selected
                    } else {
                        Tone::Dark
                    },
                ))
                .when(!self.mode.human(), |bar| {
                    bar.child(button(
                        cx,
                        if self.wide_mat {
                            "显示侧栏"
                        } else {
                            "全宽牌桌"
                        },
                        Cmd::ToggleSidebar,
                        if self.wide_mat {
                            Tone::Selected
                        } else {
                            Tone::Dark
                        },
                    ))
                });
        } else {
            for (title, page, glyph) in [
                ("对战中心", Page::Setup, Icon::Play),
                ("卡组管理", Page::Editor, Icon::Deck),
            ] {
                let on = self.page == page;
                let color = if on { skin().teal } else { skin().slate };
                bar = bar.child(
                    hit(cx, Cmd::Page(page))
                        .h_full()
                        .flex()
                        .items_center()
                        .px(px(18.))
                        .gap(px(9.))
                        .border_b_2()
                        .border_color(if on {
                            rgb(skin().teal)
                        } else {
                            rgb(skin().nav)
                        })
                        .when(on, |d| {
                            d.bg(linear_gradient(
                                180.,
                                linear_color_stop(rgb(skin().nav), 0.),
                                linear_color_stop(rgb(skin().mint), 1.),
                            ))
                        })
                        .hover(|s| s.bg(rgb(skin().panel)))
                        .child(icon(glyph, 18., color))
                        .child(bold(title, 16., color)),
                );
            }
            let mut switch = row()
                .rounded(px(8.))
                .bg(rgb(skin().panel))
                .p(px(3.))
                .gap(px(2.));
            for (lang, r) in [("CN", "zh-CN"), ("EN", "en")] {
                let on = self.lib.region == r;
                switch = switch.child(
                    hit(cx, Cmd::Switch(Switch::Region(r)))
                        .px(px(15.))
                        .py(px(5.))
                        .rounded(px(6.))
                        .when(on, |d| d.bg(rgb(skin().raised)))
                        .hover(|s| s.bg(rgb(skin().raised)))
                        .child(bold(lang, 13., if on { WHITE } else { skin().muted })),
                );
            }
            bar = bar
                .child(spacer())
                .child(button(
                    cx,
                    "卡牌管理器",
                    Cmd::Set(Setting::Tab(Section::Cards)),
                    Tone::Dark,
                ))
                .child(mods)
                .child(icon(Icon::Globe, 17., skin().muted))
                .when(!self.prefs.stats, |d| {
                    d.child(label("标准环境", 13., skin().slate))
                })
                .child(switch)
        }
        if self.prefs.stats {
            let rtt = self
                .connection
                .as_ref()
                .and_then(|c| c.peer.latency_ms())
                .map_or_else(|| "—".into(), |ms| ms.to_string());
            bar = bar.child(
                label(
                    format!("{} FPS  ·  {rtt} ms", self.meter.fps),
                    12.,
                    skin().teal,
                )
                .whitespace_nowrap(),
            );
        }
        bar.child(button(cx, "设置", Cmd::Preferences, Tone::Dark))
            .when(playing, |bar| {
                let title = if self.session.as_ref().is_some_and(Session::is_replay) {
                    "结束回放"
                } else {
                    "离开对局"
                };
                bar.child(
                    button(cx, title, Cmd::Ask(Confirmation::Leave), Tone::Red)
                        .bg(rgb(0xc52c4d))
                        .border_color(rgb(0xff8396))
                        .shadow_md(),
                )
            })
    }
}

// Prefer Pokémon named by the deck, then frequent types and high HP.
// The stable catalogue order breaks ties; split arts aren't merged or rewritten.
pub(super) fn featured(lib: &Library, deck: &Deck, title: &str) -> Vec<usize> {
    let title = title.to_lowercase();
    let mut entries = lib.index.entries(deck);
    let mut by_type = std::collections::HashMap::<_, usize>::new();
    for &(i, n) in &entries {
        if lib.index.group(i) == Group::Pokemon {
            *by_type.entry(lib.index.element(i)).or_default() += n;
        }
    }
    entries.sort_by_cached_key(|&(i, n)| {
        let s = match &lib.c.cards[i].kind {
            Kind::Pokemon(stats) => {
                let name = lib.c.cards[i]
                    .name
                    .trim_end_matches("ex")
                    .trim()
                    .to_lowercase();
                // Use the first named Pokémon. 火伊布 should precede 伊布.
                let rank = title.find(&name).map_or(2, |pos| 3 + title.len() - pos);
                (rank, by_type[lib.index.element(i)], stats.hp, n)
            }
            Kind::Trainer(_) => (1, 0, 0, n),
            _ => (0, 0, 0, n),
        };
        std::cmp::Reverse(s)
    });
    entries.into_iter().take(3).map(|(i, _)| i).collect()
}

// The neutral card renderer owns all text, colors and print identifiers. Only
// the outer viewport and orientation change for a card behind the front one.
fn wing(lib: &Library, i: usize, left: bool) -> Option<Art> {
    let print = lib.c.printing(i)?;
    let raw = lib.c.source(&lib.c.cards[i].id)?;
    let face =
        cardlab::card_art::render(lib.region, &print.official_id, &print.regulation_mark, raw)
            .ok()?;
    let turn = if left { -16 } else { 16 };
    Some(svg(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="590" height="708" viewBox="0 0 900 1080"><g transform="rotate({turn} 450 540) translate(135 100)">{face}</g></svg>"#
    )))
}

#[derive(Default)]
pub(super) struct Spread {
    ids: Vec<usize>,
    wings: Vec<(usize, Art)>,
}
impl Spread {
    pub(super) fn refresh(&mut self, lib: &Library, side: usize) {
        let ids = featured(
            lib,
            &lib.lineups[side],
            &lib.entries[lib.selected[side]].name,
        );
        if ids == self.ids {
            return;
        }
        self.wings = ids
            .iter()
            .skip(1)
            .enumerate()
            .filter_map(|(n, &i)| wing(lib, i, n == 0).map(|art| (i, art)))
            .collect();
        self.ids = ids;
    }
}

fn podium(side: usize) -> Art {
    let tint = if side == 0 { "#27ebff" } else { "#ff637f" };
    svg(include_str!("../assets/podium.svg").replace("currentColor", tint))
}

impl Desktop {
    fn seat(&self, side: usize, narrow: bool, cx: &mut Cx) -> impl IntoElement {
        let manual = self.mode == Mode::Pair || self.mode.human() && side == 0;
        let (color, base) = colors(side);
        let label = match (self.mode, side) {
            (Mode::Human, 0) => self.player(),
            (Mode::Human, _) => "Computer",
            (Mode::Watch, 0) => "Computer I",
            (Mode::Watch, _) => "Computer II",
            (Mode::Pair, 0) => self.player(),
            (Mode::Pair, _) => "好友",
        };
        let mut plate = row()
            .gap(px(if narrow { 6. } else { 12. }))
            .child(
                row()
                    .justify_center()
                    .rounded_full()
                    .size(px(if narrow { 33. } else { 41. }))
                    .border_1()
                    .border_color(rgb(color))
                    .bg(rgb(base))
                    .child(icon(
                        if manual { Icon::Person } else { Icon::Monitor },
                        if narrow { 19. } else { 23. },
                        color,
                    )),
            )
            .child(
                bold(label, if narrow { 15. } else { 18. }, skin().ink)
                    .truncate()
                    .max_w(px(164.)),
            );
        if !manual {
            plate = plate.child(
                hit(cx, Cmd::Settings(side))
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 3. } else { 7. }))
                    .px(px(if narrow { 5. } else { 11. }))
                    .py(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(rgb(skin().edge))
                    .bg(rgb(skin().panel))
                    .hover(|s| s.bg(rgb(skin().raised)))
                    .child(
                        bold(
                            POLICIES[self.strategy_index(side)].1,
                            if narrow { 12. } else { 13. },
                            color,
                        )
                        .max_w(px(if narrow { 92. } else { 145. }))
                        .truncate(),
                    )
                    .child(icon(Icon::Down, 14., color)),
            );
        }
        plate
    }

    fn modes(&self, cx: &mut Cx) -> Div {
        let mut buttons = row()
            .bg(rgb(0x050e24))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(skin().edge))
            .p(px(4.));
        for (mode, glyph) in [
            (Mode::Human, Icon::Person),
            (Mode::Watch, Icon::Monitor),
            (Mode::Pair, Icon::Globe),
        ] {
            let title = mode.label();
            let on = self.mode == mode;
            let color = if on { WHITE } else { skin().muted };
            buttons = buttons.child(
                hit(cx, Cmd::Mode(mode))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .rounded(px(9.))
                    .h(px(41.))
                    .w(px(match mode {
                        Mode::Human => 186.,
                        Mode::Watch => 206.,
                        Mode::Pair => 159.,
                    }))
                    .border_1()
                    .border_color(rgb(if on { skin().teal } else { 0x050e24 }))
                    .when(on, |d| {
                        d.bg(linear_gradient(
                            180.,
                            linear_color_stop(rgb(skin().raised), 0.),
                            linear_color_stop(rgb(skin().mint), 1.),
                        ))
                    })
                    .when(!on, |d| d.hover(|s| s.bg(rgb(skin().panel))))
                    .child(icon(glyph, 19., color))
                    .child(bold(title, 14., color)),
            );
        }
        buttons
    }

    fn podium(&self, side: usize, width: f32, cx: &mut Cx) -> Div {
        let spread = &self.spreads[side];
        let h = width / card_face::CARD_RATIO;
        let w = width * 2.32;
        let mut fan = hit(cx, Cmd::Preview(side))
            .id(("fan", side))
            .relative()
            .w(px(w))
            .h(px(h * 1.23))
            .child(
                img(podium(side))
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w(px(w))
                    .h(px(w * 0.255)),
            );
        for (idx, (id, pic)) in spread.wings.iter().enumerate() {
            let face = self.face(*id);
            if face.photo.is_some() {
                let offset = if idx == 0 { -0.52 } else { 0.52 } * width;
                fan = fan.child(
                    face.showcase(width * 0.9)
                        .id(("wing", *id))
                        .card_tip(*id, cx)
                        .absolute()
                        .left(px((w - width * 0.9) * 0.5 + offset))
                        .top(px(h * 0.13)),
                );
                continue;
            }
            let x = (w - width * 1.2) * 0.5 + if idx == 0 { -0.49 } else { 0.49 } * width;
            fan = fan.child(
                img(pic.clone())
                    .id(("wing", *id))
                    .card_tip(*id, cx)
                    .absolute()
                    .left(px(x))
                    .top(px(h * 0.056))
                    .w(px(width * 1.2))
                    .h(px(width * 1.44)),
            );
        }
        if let Some(&front) = spread.ids.first() {
            fan = fan.child(
                div()
                    .id(("cover", front))
                    .card_tip(front, cx)
                    .absolute()
                    .top(px(3.))
                    .left(px((w - width) * 0.5))
                    .rounded(px(11.))
                    .shadow(vec![glow(0x02051edb, 20.)])
                    .hover(|s| s.top_0().shadow(vec![glow(0xdaf8ff9a, 21.)]))
                    .child(self.face(front).showcase(width)),
            );
        }
        row().justify_center().child(fan)
    }

    fn lineup(&self, side: usize, width: f32, compact: bool, cx: &mut Cx) -> Div {
        if self.blind[side] {
            return col()
                .flex_1()
                .h_full()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    hit(cx, Cmd::Pick(side)).child(
                        self.back((width * 0.78).clamp(100., 177.), side)
                            .shadow_lg(),
                    ),
                )
                .child(bold("随机卡组", 24., WHITE))
                .child(tag("仅从 32 强抽取", skin().teal, skin().mint))
                .child(button(cx, "更换卡组", Cmd::Pick(side), Tone::Dark));
        }
        let id = self.lib.selected[side];
        let n = self.lib.entries.len();
        let (accent, _) = colors(side);
        let arrow = |dir: usize, cx: &mut Cx| {
            let next = if dir == 0 {
                (id + n - 1) % n
            } else {
                (id + 1) % n
            };
            hit(cx, Cmd::Choose(side, next))
                .id(("cycle", side * 2 + dir))
                .flex()
                .items_center()
                .justify_center()
                .size(px(40.))
                .rounded_full()
                .border_1()
                .border_color(rgba(0xa7d5ff66))
                .bg(rgba(0x0a193d9e))
                .hover(move |s| s.bg(rgb(skin().raised)).border_color(rgb(accent)))
                .child(icon(
                    if dir == 0 { Icon::Left } else { Icon::Right },
                    22.,
                    WHITE,
                ))
        };
        let mut stats = row().gap(px(16.)).justify_center();
        for (g, n) in GROUPS
            .into_iter()
            .zip(self.lib.index.totals(&self.lib.lineups[side]))
        {
            stats = stats.child(
                row()
                    .gap(px(6.))
                    .child(div().size(px(7.)).rounded_full().bg(rgb(group_color(g))))
                    .child(label(g.name(), 13., skin().slate))
                    .child(bold(n.to_string(), 14., WHITE)),
            );
        }
        let mut actions = row().gap(px(9.)).justify_center();
        for (glyph, title, cmd) in [
            (Icon::Swap, "更换卡组", Cmd::Pick(side)),
            (Icon::List, "牌表", Cmd::Preview(side)),
            (Icon::Edit, "编辑", Cmd::Switch(Switch::Lineup(side))),
        ] {
            actions = actions.child(
                hit(cx, cmd)
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .h(px(if compact { 32. } else { 37. }))
                    .px(px(15.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgba(0x9dc3ea57))
                    .bg(rgba((skin().panel << 8) | 0xdd))
                    .hover(move |s| s.bg(rgb(skin().raised)).border_color(rgb(accent)))
                    .child(icon(glyph, 16., accent))
                    .child(bold(title, 13., skin().ink)),
            );
        }
        col()
            .flex_1()
            .h_full()
            .items_center()
            .child(
                row()
                    .flex_1()
                    .gap(px(8.))
                    .justify_center()
                    .child(arrow(0, cx))
                    .child(self.podium(side, width, cx))
                    .child(arrow(1, cx)),
            )
            .child(
                col()
                    .flex_shrink_0()
                    .w_full()
                    .gap(px(if compact { 5. } else { 9. }))
                    .items_center()
                    .child(
                        bold(
                            &self.lib.entries[id].name,
                            if compact { 22. } else { 26. },
                            WHITE,
                        )
                        .truncate()
                        .max_w_full()
                        .px(px(14.)),
                    )
                    .child(stats)
                    .child(actions.mt(px(4.))),
            )
    }

    fn launch_bar(&self, cx: &mut Cx, compact: bool) -> Div {
        let play = hit(cx, Cmd::Start)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(13.))
            .w(px(if compact { 248. } else { 296. }))
            .h(px(if compact { 48. } else { 58. }))
            .rounded(px(13.))
            .border_2()
            .border_color(rgb(skin().gold))
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(skin().gold), 0.),
                linear_color_stop(
                    rgb(if skin() == CLASSIC {
                        0xffae21
                    } else {
                        skin().teal
                    }),
                    1.,
                ),
            ))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), rgb(0xa9580e).into()),
                glow(0xffb01f40, 25.),
            ])
            .hover(|s| s.bg(rgb(0xffdc64)))
            .active(|s| s.bg(rgb(skin().gold)))
            .child(icon(Icon::Play, 21., 0x36220b))
            .child(bold("Start", 21., 0x261b0b));
        row()
            .w_full()
            .flex_shrink_0()
            .h(px(if compact { 78. } else { 100. }))
            .px(px(34.))
            .border_t_1()
            .border_color(rgb(0x233958))
            .bg(rgba((skin().nav << 8) | 0xd0))
            .child(
                row()
                    .flex_1()
                    .gap(px(10.))
                    .child(button(
                        cx,
                        "对战记录",
                        Cmd::Set(Setting::Tab(Section::Records)),
                        Tone::Dark,
                    ))
                    .child(label(
                        ui_format!(
                            "{} 副卡组   ·   {} 个印刷版本",
                            "{} decks   ·   {} prints",
                            self.lib.entries.len(),
                            self.lib.c.cards.len()
                        ),
                        13.,
                        skin().slate,
                    )),
            )
            .child(play)
            .child(
                row()
                    .flex_1()
                    .gap(px(9.))
                    .justify_end()
                    .child(label("随机种子", 13., skin().slate))
                    .child(
                        div()
                            .w(px(125.))
                            .child(input(&self.seed).disabled(self.modal.is_some())),
                    )
                    .child(
                        hit(cx, Cmd::Seed)
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(36.))
                            .rounded(px(8.))
                            .bg(rgb(skin().raised))
                            .hover(|s| s.bg(rgb(0x294972)))
                            .child(icon(Icon::Dice, 20., skin().ink)),
                    ),
            )
    }

    pub(super) fn setup(&mut self, win: &Window, cx: &mut Cx) -> impl IntoElement {
        let w = f32::from(win.viewport_size().width);
        let h = f32::from(win.viewport_size().height);
        let compact = h < 765.;
        for (side, spread) in self.spreads.iter_mut().enumerate() {
            spread.refresh(&self.lib, side);
        }
        let width = ((h - if compact { 352. } else { 422. }) * card_face::CARD_RATIO / 1.23)
            .min((w * 0.43 - 100.) / 2.32)
            .clamp(138., 244.)
            .floor();
        let vs = (w * 0.122).clamp(110., 210.);
        col()
            .flex_1()
            .relative()
            .overflow_hidden()
            .child(
                img(self.arena.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            .when(skin() != CLASSIC, |d| {
                d.child(div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(rgb(skin().nav).opacity(0.83), 0.),
                    linear_color_stop(rgb(skin().mint).opacity(0.58), 1.),
                )))
            })
            .child(
                row()
                    .relative()
                    .px(px(19.))
                    .flex_shrink_0()
                    .h(px(if compact { 76. } else { 99. }))
                    .child(row().flex_1().child(self.seat(0, w < 1190., cx)))
                    .child(self.modes(cx))
                    .child(
                        row()
                            .flex_1()
                            .justify_end()
                            .child(self.seat(1, w < 1190., cx)),
                    ),
            )
            .child(
                row()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .px(px(15.))
                    .pb(px(if compact { 17. } else { 27. }))
                    .child(self.lineup(0, width, compact, cx))
                    .child(
                        col().w(px(vs)).flex_shrink_0().mb(px(117.)).child(
                            img(svg(include_bytes!("../assets/versus.svg").as_slice()))
                                .w(px(vs))
                                .h(px(vs * 1.05)),
                        ),
                    )
                    .child(if self.mode == Mode::Pair {
                        self.pair_lobby(compact, cx)
                    } else {
                        self.lineup(1, width, compact, cx)
                    }),
            )
            .child(
                if self.mode == Mode::Pair {
                    self.pair_notice(compact)
                } else {
                    self.launch_bar(cx, compact)
                }
                .relative(),
            )
    }
    pub(super) fn strategy_slot(&self, side: usize) -> (usize, usize) {
        (
            usize::from(self.lib.region == "en"),
            if self.mode == Mode::Watch {
                side + 1
            } else {
                0
            },
        )
    }

    pub(super) fn strategy_index(&self, side: usize) -> usize {
        let (pool, slot) = self.strategy_slot(side);
        let selected = &self.prefs.strategies[pool][slot];
        POLICIES
            .iter()
            .position(|(key, _)| *key == selected)
            .unwrap_or(0)
    }

    pub(super) fn strategies(&self, side: usize, cx: &mut Cx) -> Div {
        let mut body = col().px_5().pb_5().gap(px(6.));
        let selected = self.strategy_index(side);
        for (i, (_, title)) in POLICIES.iter().enumerate() {
            body =
                body.child(option(cx, title, Cmd::SelectPolicy(side, i), selected == i).h(px(43.)));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displayed_cards_are_from_the_actual_regional_list_and_order_is_unchanged() {
        let root = cardlab::library::project_root();
        for region in ["zh-CN", "en"] {
            let lib = open_library(&root, region).unwrap();
            for d in &lib.entries {
                let prints = lib.index.entries(&d.deck);
                let display = featured(&lib, &d.deck, &d.name);
                assert_eq!(display.len(), prints.len().min(3));
                assert_eq!(lib.index.group(display[0]), Group::Pokemon);
                for (n, &id) in display.iter().enumerate() {
                    assert!(prints.iter().any(|&(i, _)| i == id));
                    assert!(!display[..n].contains(&id));
                    if n > 0 {
                        assert!(wing(&lib, id, n == 1).is_some());
                    }
                }
                assert_eq!(lib.index.entries(&d.deck), prints);
            }
        }
    }

    #[test]
    fn exact_named_attacker_is_preferred_to_the_shorter_name() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let d = lib
            .entries
            .iter()
            .find(|e| e.name.contains("火伊布"))
            .unwrap();
        let front = featured(&lib, &d.deck, &d.name)[0];
        assert!(lib.c.cards[front].name.starts_with("火伊布"));
    }
}
