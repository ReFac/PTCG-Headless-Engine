use super::*;
use gpui::{Div, FontWeight, Stateful, div};

pub(super) fn ui_font(_cx: &App) -> &'static str {
    #[cfg(windows)]
    {
        super::windows::font(&_cx.text_system().all_font_names())
    }
    #[cfg(target_os = "macos")]
    {
        "PingFang SC"
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        "Noto Sans CJK SC"
    }
}

// GPUI renders this single-window client, its tooltips and drag previews
// on one UI thread. Keep the palette local to it, separate from card inks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skin {
    pub nav: u32,
    pub ink: u32,
    pub slate: u32,
    pub muted: u32,
    pub edge: u32,
    pub bg: u32,
    pub panel: u32,
    pub raised: u32,
    pub teal: u32,
    pub mint: u32,
    pub purple: u32,
    pub lilac: u32,
    pub gold: u32,
    pub danger: u32,
}
pub const CLASSIC: Skin = Skin {
    nav: 0x071128,
    ink: 0xf4f8ff,
    slate: 0xc0d4ed,
    muted: 0x96aecf,
    edge: 0x294465,
    bg: 0x091633,
    panel: 0x102443,
    raised: 0x193556,
    teal: 0x41dffa,
    mint: 0x103c58,
    purple: 0xff768c,
    lilac: 0x492742,
    gold: 0xffc747,
    danger: 0xff8794,
};
thread_local! { static PALETTE: std::cell::Cell<Skin> = const { std::cell::Cell::new(CLASSIC) }; }
pub fn skin() -> Skin {
    PALETTE.get()
}
impl Skin {
    pub fn apply(self) {
        PALETTE.set(self);
    }
    pub fn parse(raw: &str) -> Option<Self> {
        let fields: std::collections::BTreeMap<String, String> = serde_json::from_str(raw).ok()?;
        let color = |key: &str, default| {
            let Some(value) = fields.get(key) else {
                return Some(default);
            };
            let hex = value.trim_start_matches('#');
            if hex.len() != 6 || !hex.as_bytes().iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            u32::from_str_radix(hex, 16).ok()
        };
        if !fields.contains_key("panel") || !fields.contains_key("teal") {
            return None;
        }
        Some(Self {
            nav: color("nav", CLASSIC.nav)?,
            ink: color("ink", CLASSIC.ink)?,
            slate: color("slate", CLASSIC.slate)?,
            muted: color("muted", CLASSIC.muted)?,
            edge: color("edge", CLASSIC.edge)?,
            bg: color("bg", CLASSIC.bg)?,
            panel: color("panel", CLASSIC.panel)?,
            raised: color("raised", CLASSIC.raised)?,
            teal: color("teal", CLASSIC.teal)?,
            mint: color("mint", CLASSIC.mint)?,
            purple: color("purple", CLASSIC.purple)?,
            lilac: color("lilac", CLASSIC.lilac)?,
            gold: color("gold", CLASSIC.gold)?,
            danger: color("danger", CLASSIC.danger)?,
        })
    }
}
pub const WHITE: u32 = 0xffffff;
pub const GROUPS: [Group; 3] = [Group::Pokemon, Group::Trainer, Group::Energy];
pub const MODELS: [(&str, &str); 2] = [
    ("v27", "V27 · 4096"),
    ("greedy", "greedy"),
];
pub const SYMBOLS: [&str; 10] = ["草", "火", "水", "雷", "超", "斗", "恶", "钢", "龙", "无色"];
pub fn group_color(g: Group) -> u32 {
    match g {
        Group::Pokemon => 0x49cafa,
        Group::Trainer => 0xbb99ff,
        Group::Energy => 0x67e4ae,
    }
}
pub fn element_color(ty: &str) -> u32 {
    match ty {
        "草" => 0x82df79,
        "火" => 0xff875a,
        "水" => 0x5cbcfb,
        "雷" => 0xffd44f,
        "超" => 0xd299ff,
        "斗" => 0xf9a281,
        "恶" => 0xa5add8,
        "钢" => 0xb1c8d8,
        "龙" => 0xf0b963,
        _ => 0xb9c7e1,
    }
}
pub fn colors(side: usize) -> (u32, u32) {
    if side == 0 {
        (skin().teal, skin().mint)
    } else {
        (skin().purple, skin().lilac)
    }
}
pub fn row() -> Div {
    div().flex().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col().min_h_0().min_w_0()
}
pub fn spacer() -> Div {
    div().flex_1()
}
pub fn panel() -> Div {
    col()
        .bg(rgb(skin().panel))
        .rounded(px(12.))
        .border_1()
        .border_color(rgb(skin().edge))
        .overflow_hidden()
}
pub fn line_v() -> Div {
    div().mx(px(8.)).w(px(1.)).h(px(22.)).bg(rgb(0x3b4b61))
}
pub fn label(text: impl AsRef<str>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .line_height(px(size * 1.48))
        .text_color(rgb(color))
        .child(tr(text.as_ref()).to_owned())
}
pub fn bold(text: impl AsRef<str>, size: f32, color: u32) -> Div {
    label(text, size, color).font_weight(FontWeight::SEMIBOLD)
}
pub fn tag(text: impl AsRef<str>, fg: u32, bg: u32) -> Div {
    bold(text, 12., fg)
        .whitespace_nowrap()
        .flex_shrink_0()
        .rounded(px(5.))
        .px(px(8.))
        .py(px(3.))
        .bg(rgb(bg))
}
pub fn scroll(key: impl Into<SharedString>) -> Stateful<Div> {
    col().id(key.into()).flex_1().overflow_y_scroll()
}
pub fn hit(cx: &mut Cx, cmd: Cmd) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("{cmd:?}")))
        .cursor_pointer()
        .on_click(cx.listener(move |app, _, win, cx| app.dispatch(cmd, win, cx)))
}
#[derive(Clone, Copy)]
pub enum Tone {
    Primary,
    Outline,
    Plain,
    Selected,
    Dark,
    Red,
}
pub fn button(cx: &mut Cx, title: impl AsRef<str>, cmd: Cmd, t: Tone) -> Stateful<Div> {
    let (bg, fg, border, hover) = match t {
        Tone::Primary => (skin().gold, skin().nav, skin().gold, skin().gold),
        Tone::Outline => (skin().panel, skin().ink, skin().edge, skin().raised),
        Tone::Plain => (skin().panel, skin().slate, skin().panel, skin().raised),
        Tone::Selected => (skin().mint, skin().teal, skin().teal, skin().raised),
        Tone::Dark => (skin().panel, skin().ink, skin().edge, skin().raised),
        Tone::Red => (0xb53151, WHITE, 0xde5064, 0xd54258),
    };
    hit(cx, cmd)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .px(px(13.))
        .h(px(35.))
        .bg(rgb(bg))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(border))
        .hover(move |s| s.bg(rgb(hover)))
        .active(|s| s.opacity(0.75))
        .child(bold(title, 13., fg).whitespace_nowrap())
}
pub fn option(cx: &mut Cx, title: impl AsRef<str>, cmd: Cmd, selected: bool) -> Stateful<Div> {
    button(
        cx,
        title,
        cmd,
        if selected {
            Tone::Selected
        } else {
            Tone::Plain
        },
    )
    .h(px(31.))
    .px(px(10.))
}
pub fn input(state: &Entity<InputState>) -> Input {
    Input::new(state).h(px(36.))
}
pub fn read(v: &serde_json::Value) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn list(v: &serde_json::Value) -> &[serde_json::Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
pub fn num(v: &serde_json::Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}
