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

pub const NAV: u32 = 0x071128;
pub const INK: u32 = 0xf4f8ff;
pub const SLATE: u32 = 0xc0d4ed;
pub const MUTED: u32 = 0x96aecf;
pub const EDGE: u32 = 0x294465;
pub const BG: u32 = 0x091633;
pub const PANEL: u32 = 0x102443;
pub const RAISED: u32 = 0x193556;
pub const WHITE: u32 = 0xffffff;
pub const TEAL: u32 = 0x41dffa;
pub const MINT: u32 = 0x103c58;
pub const PURPLE: u32 = 0xff768c;
pub const LILAC: u32 = 0x492742;
pub const GOLD: u32 = 0xffc747;
pub const DANGER: u32 = 0xff8794;
pub const GROUPS: [Group; 3] = [Group::Pokemon, Group::Trainer, Group::Energy];
pub const POLICIES: [(&str, &str); 2] = [("greedy", "贪心策略"), ("random", "随机策略")];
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
        (TEAL, MINT)
    } else {
        (PURPLE, LILAC)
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
        .bg(rgb(PANEL))
        .rounded(px(12.))
        .border_1()
        .border_color(rgb(EDGE))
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
        .child(text.as_ref().to_owned())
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
        Tone::Primary => (GOLD, NAV, 0xffdd79, 0xffdf79),
        Tone::Outline => (PANEL, INK, 0x476889, 0x224368),
        Tone::Plain => (PANEL, SLATE, PANEL, RAISED),
        Tone::Selected => (MINT, TEAL, 0x207593, 0x135473),
        Tone::Dark => (0x132948, INK, 0x365377, 0x24466b),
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
