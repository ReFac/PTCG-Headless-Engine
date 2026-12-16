use super::*;
use gpui::{Div, FontWeight, Stateful, div};

#[cfg(target_os = "macos")]
pub const FONT: &str = "PingFang SC";
#[cfg(not(target_os = "macos"))]
pub const FONT: &str = "Noto Sans CJK SC";
pub const NAV: u32 = 0x122237;
pub const INK: u32 = 0x172940;
pub const SLATE: u32 = 0x465a73;
pub const MUTED: u32 = 0x64768d;
pub const EDGE: u32 = 0xdbe3eb;
pub const BG: u32 = 0xf1f5f9;
pub const WHITE: u32 = 0xffffff;
pub const TEAL: u32 = 0x087c70;
pub const MINT: u32 = 0xe2f5ef;
pub const PURPLE: u32 = 0x6456bb;
pub const LILAC: u32 = 0xeeeafd;
pub const DANGER: u32 = 0xbb4634;
pub const GROUPS: [Group; 3] = [Group::Pokemon, Group::Trainer, Group::Energy];
pub const POLICIES: [(&str, &str); 2] = [("greedy", "贪心策略"), ("random", "随机策略")];
pub const SYMBOLS: [&str; 10] = ["草", "火", "水", "雷", "超", "斗", "恶", "钢", "龙", "无色"];
pub fn group_color(g: Group) -> u32 {
    match g {
        Group::Pokemon => 0x3786d7,
        Group::Trainer => 0x8a6ed1,
        Group::Energy => 0x19a18a,
    }
}
pub fn element_color(ty: &str) -> u32 {
    match ty {
        "草" => 0x458047,
        "火" => 0xd75236,
        "水" => 0x2878bb,
        "雷" => 0xac7506,
        "超" => 0x9359be,
        "斗" => 0xb35e32,
        "恶" => 0x394767,
        "钢" => 0x577183,
        "龙" => 0x996926,
        _ => 0x738199,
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
        .bg(rgb(WHITE))
        .rounded(px(14.))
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
pub fn marker(text: impl AsRef<str>, bg: u32) -> Div {
    row()
        .size(px(27.))
        .flex_shrink_0()
        .rounded(px(7.))
        .justify_center()
        .bg(rgb(bg))
        .child(bold(text, 12., WHITE))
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
        Tone::Primary => (TEAL, WHITE, TEAL, 0x096659),
        Tone::Outline => (WHITE, SLATE, EDGE, 0xf0f5f8),
        Tone::Plain => (BG, SLATE, BG, 0xe4eaf1),
        Tone::Selected => (MINT, TEAL, 0xb4e2d8, 0xc7eee4),
        Tone::Dark => (0x263a51, WHITE, 0x3a5068, 0x334963),
        Tone::Red => (DANGER, WHITE, DANGER, 0xa5382a),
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
pub fn nav_btn(cx: &mut Cx, title: &str, cmd: Cmd, selected: bool) -> Stateful<Div> {
    hit(cx, cmd)
        .flex()
        .items_center()
        .h(px(37.))
        .px(px(14.))
        .rounded(px(8.))
        .when(selected, |d| d.bg(rgb(0x284158)))
        .hover(|s| s.bg(rgb(0x29465d)))
        .child(bold(title, 14., if selected { 0x8aefda } else { 0xc3cfdb }))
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
