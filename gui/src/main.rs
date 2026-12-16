//! Local desktop client. The engine remains usable without desktop dependencies.

mod card_face;
mod collection;
mod prints;
mod sigils;
mod style;
mod table;

use card_face::Faces;
use cardlab::client::decks;
use cardlab::{Catalog, Deck};
use decks::{Arrangement, Group};
use gpui::{
    App, Bounds, Context, Entity, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowOptions, prelude::*, px, rgb, size,
};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{Input, InputEvent, InputState},
};
use std::{path::PathBuf, sync::OnceLock};
use style::*;
use table::{Session, drag::drag_preview};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Setup,
    Editor,
    Match,
}

#[derive(Clone, Copy, Debug)]
enum Switch {
    Region(&'static str),
    Draft(Option<usize>),
    Lineup(usize),
}

#[derive(Clone, Copy, Debug)]
enum Confirmation {
    Replace(usize),
    Discard(Switch),
    Leave,
    Concede,
}

#[derive(Debug, PartialEq, Eq)]
enum SaveIntent {
    Create,
    Ask(usize),
    Overwrite,
}

// A confirmation is valid only for the specific custom deck that was shown.
fn save_intent(existing: Option<usize>, confirmed: Option<usize>) -> Result<SaveIntent, String> {
    match (existing, confirmed) {
        (None, None) => Ok(SaveIntent::Create),
        (Some(i), None) => Ok(SaveIntent::Ask(i)),
        (Some(i), Some(j)) if i == j => Ok(SaveIntent::Overwrite),
        _ => Err("保存目标已更改，请重新确认卡组名称".into()),
    }
}

#[derive(Clone, Debug)]
enum Modal {
    Pick(usize),
    Detail(usize, Option<Box<Modal>>),
    Confirm(Confirmation),
    Cards(String, Vec<(String, Vec<usize>)>),
    Prints(Option<usize>, usize),
    Drop { frame: usize, actions: Vec<usize> },
}

#[derive(Clone, Copy, Debug)]
enum Cmd {
    Arrange(Arrangement),
    Grid(bool),
    Page(Page),
    Switch(Switch),
    Close,
    Confirm(Confirmation),
    Ask(Confirmation),
    Mode(bool),
    Pick(usize),
    Choose(usize, usize),
    SelectPolicy(usize, usize),
    Seed,
    Start,
    Group(Option<Group>),
    Type(Option<&'static str>),
    Element(Option<&'static str>),
    Browse(usize),
    Detail(usize),
    Prints(Option<usize>, usize),
    ReplacePrint(Option<usize>, usize, usize, usize),
    Add(usize),
    Remove(usize),
    Save,
    UseDraft(usize),
    Act(usize, usize),
    Advance,
    Previous,
    Live,
    Play,
    Speed(usize),
    Jump(usize),
    Zone(table::Zone),
}

fn catalog(region: &str) -> Result<&'static Catalog, String> {
    // Game borrows its card database. Each region is loaded at most once.
    static ZH: OnceLock<Result<Catalog, String>> = OnceLock::new();
    static EN: OnceLock<Result<Catalog, String>> = OnceLock::new();
    (if region == "en" { &EN } else { &ZH })
        .get_or_init(|| {
            Catalog::standard(region, Default::default()).and_then(Catalog::with_printings)
        })
        .as_ref()
        .map_err(Clone::clone)
}

type Library = decks::Library<'static>;
fn open_library(root: &std::path::Path, region: &'static str) -> Result<Library, String> {
    Library::open(root, region, catalog(region)?)
}

struct Desktop {
    root: PathBuf,
    lib: Library,
    page: Page,
    modal: Option<Modal>,
    human: bool,
    policy: [usize; 2],
    seed: Entity<InputState>,
    query: Entity<InputState>,
    filter: Entity<InputState>,
    picker_filter: Entity<InputState>,
    name: Entity<InputState>,
    draft: Deck,
    draft_base: Option<usize>,
    draft_title: String,
    arrangement: Arrangement,
    grid: bool,
    group: Option<Group>,
    subtype: Option<&'static str>,
    element: Option<&'static str>,
    page_no: usize,
    notice: Option<(bool, String)>,
    session: Option<Session>,
    timer: u64,
}

type Cx<'a> = Context<'a, Desktop>;

fn set_text(
    input: &Entity<InputState>,
    text: impl Into<SharedString>,
    win: &mut Window,
    cx: &mut Cx,
) {
    input.update(cx, |state, cx| state.set_value(text.into(), win, cx));
}

impl Desktop {
    fn new(root: PathBuf, lib: Library, win: &mut Window, cx: &mut Cx) -> Self {
        let query = cx.new(|cx| InputState::new(win, cx).placeholder("搜索卡名、编号、招式或效果"));
        let filter = cx.new(|cx| InputState::new(win, cx).placeholder("搜索卡组名称"));
        let picker_filter = cx.new(|cx| InputState::new(win, cx).placeholder("搜索卡组名称"));
        let name = cx.new(|cx| InputState::new(win, cx).placeholder("给卡组命名"));
        let seed = cx.new(|cx| InputState::new(win, cx).default_value("42"));
        cx.subscribe(&query, |app, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                app.page_no = 0;
                cx.notify()
            }
        })
        .detach();
        for field in [&filter, &picker_filter, &name] {
            cx.subscribe(field, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
        }
        Self {
            root,
            lib,
            page: Page::Setup,
            modal: None,
            human: true,
            policy: [0, 0],
            seed,
            query,
            filter,
            picker_filter,
            name,
            draft: Deck::new(),
            draft_base: None,
            draft_title: String::new(),
            arrangement: Arrangement::Category,
            grid: true,
            group: None,
            subtype: None,
            element: None,
            page_no: 0,
            notice: None,
            session: None,
            timer: 0,
        }
    }
    fn dirty(&self, cx: &Cx) -> bool {
        self.name.read(cx).value().as_ref() != self.draft_title
            || self.draft_base.map_or(!self.draft.is_empty(), |i| {
                self.draft != self.lib.entries[i].deck
            })
    }
    fn switch(&mut self, what: Switch, win: &mut Window, cx: &mut Cx) -> Result<(), String> {
        let source = match what {
            Switch::Region(lang) => {
                self.lib = open_library(&self.root, lang)?;
                self.group = None;
                self.subtype = None;
                self.element = None;
                self.page_no = 0;
                set_text(&self.query, "", win, cx);
                set_text(&self.filter, "", win, cx);
                None
            }
            Switch::Lineup(side) => {
                self.page = Page::Editor;
                Some(self.lib.selected[side])
            }
            Switch::Draft(i) => {
                self.page = Page::Editor;
                i
            }
        };
        self.draft_base = source;
        (self.draft, self.draft_title) = source.map_or_else(Default::default, |i| {
            let d = &self.lib.entries[i];
            (
                d.deck.clone(),
                if d.custom {
                    d.name.clone()
                } else {
                    format!("{} 副本", d.name)
                },
            )
        });
        if let Switch::Lineup(side) = what {
            self.draft = self.lib.lineups[side].clone();
        }
        set_text(&self.name, self.draft_title.clone(), win, cx);
        Ok(())
    }
    fn save(
        &mut self,
        confirmed: Option<usize>,
        win: &mut Window,
        cx: &mut Cx,
    ) -> Result<(), String> {
        let name = self.name.read(cx).value().trim().to_owned();
        let old = self
            .lib
            .entries
            .iter()
            .position(|d| d.custom && d.name == name);
        let overwrite = match save_intent(old, confirmed)? {
            SaveIntent::Create => false,
            SaveIntent::Overwrite => true,
            SaveIntent::Ask(index) => {
                self.modal = Some(Modal::Confirm(Confirmation::Replace(index)));
                return Ok(());
            }
        };
        let index = self.lib.save(&self.root, &name, &self.draft, overwrite)?;
        self.draft_title = name.clone();
        set_text(&self.name, name.clone(), win, cx);
        self.draft = self.lib.entries[index].deck.clone();
        self.draft_base = Some(index);
        self.notice = Some((true, format!("已保存「{name}」")));
        Ok(())
    }
    fn dispatch(&mut self, cmd: Cmd, win: &mut Window, cx: &mut Cx) {
        let (page, had_modal) = (self.page, self.modal.is_some());
        self.notice = None;
        if let Err(e) = self.execute(cmd, win, cx) {
            self.notice = Some((false, e))
        }
        // Occlusion blocks pointer events, but a text field retains keyboard focus.
        if self.page != page || self.modal.is_some() != had_modal {
            win.blur(cx);
        }
        cx.notify()
    }
    fn execute(&mut self, cmd: Cmd, win: &mut Window, cx: &mut Cx) -> Result<(), String> {
        match cmd {
            Cmd::Page(page) => self.page = page,
            Cmd::Switch(s) => {
                if matches!(s,Switch::Region(r) if r==self.lib.region) {
                    return Ok(());
                }
                if self.dirty(cx) {
                    self.modal = Some(Modal::Confirm(Confirmation::Discard(s)))
                } else {
                    self.switch(s, win, cx)?
                }
            }
            Cmd::Mode(h) => self.human = h,
            Cmd::Pick(side) => {
                set_text(&self.picker_filter, "", win, cx);
                self.modal = Some(Modal::Pick(side))
            }
            Cmd::Choose(side, id) => {
                self.lib.choose(side, id)?;
                self.modal = None
            }
            Cmd::SelectPolicy(side, id) => self.policy[side] = id,
            Cmd::Seed => set_text(&self.seed, rand::random::<u32>().to_string(), win, cx),
            Cmd::Grid(on) => self.grid = on,
            Cmd::Arrange(order) => self.arrangement = order,
            Cmd::Group(g) => {
                self.group = g;
                self.element = None;
                self.subtype = None;
                self.page_no = 0
            }
            Cmd::Type(s) => {
                self.subtype = s;
                self.page_no = 0
            }
            Cmd::Element(e) => {
                self.element = e;
                self.page_no = 0
            }
            Cmd::Browse(n) => self.page_no = n,
            Cmd::Add(i) => decks::add(self.lib.c, &mut self.draft, i)?,
            Cmd::Remove(i) => {
                decks::remove(self.lib.c, &mut self.draft, i);
            }
            Cmd::Save => self.save(None, win, cx)?,
            Cmd::UseDraft(side) => {
                if self.dirty(cx) {
                    return Err("请先保存当前卡组".into());
                }
                let i = self.draft_base.ok_or("请先保存当前卡组")?;
                self.lib.choose(side, i)?;
                self.page = Page::Setup;
            }
            Cmd::Prints(side, i) => self.modal = Some(Modal::Prints(side, i)),
            Cmd::ReplacePrint(side, from, to, n) => {
                let deck = match side {
                    Some(seat) => &mut self.lib.lineups[seat],
                    None => &mut self.draft,
                };
                decks::replace_print(self.lib.c, deck, from, to, n)?;
                self.modal = None;
            }
            Cmd::Detail(i) => {
                let parent = self.modal.take().map(Box::new);
                self.modal = Some(Modal::Detail(i, parent));
                self.stop_timer()
            }
            Cmd::Close => {
                if let Some(Modal::Detail(_, Some(parent))) = self.modal.take() {
                    self.modal = Some(*parent);
                }
                self.schedule(cx)
            }
            Cmd::Ask(what) => {
                self.modal = Some(Modal::Confirm(what));
                self.stop_timer()
            }
            Cmd::Confirm(what) => {
                self.modal = None;
                match what {
                    Confirmation::Replace(index) => self.save(Some(index), win, cx)?,
                    Confirmation::Discard(s) => self.switch(s, win, cx)?,
                    Confirmation::Leave => {
                        self.session = None;
                        self.page = Page::Setup;
                        self.stop_timer()
                    }
                    Confirmation::Concede => self.forfeit()?,
                }
            }
            _ => self.match_command(cmd, cx)?,
        }
        Ok(())
    }
    fn nav(&self, cx: &mut Cx) -> impl IntoElement {
        let mut bar = row()
            .h(px(if self.page == Page::Match { 58. } else { 66. }))
            .flex_shrink_0()
            .px(px(28.))
            .gap(px(13.))
            .bg(rgb(NAV));
        let icon = gpui::div()
            .relative()
            .size(px(32.))
            .child(
                gpui::div()
                    .absolute()
                    .top(px(2.))
                    .left(px(2.))
                    .w(px(20.))
                    .h(px(25.))
                    .rounded(px(4.))
                    .border_2()
                    .border_color(rgb(0x73e3cc)),
            )
            .child(
                col()
                    .absolute()
                    .left(px(9.))
                    .top(px(7.))
                    .w(px(21.))
                    .h(px(25.))
                    .rounded(px(4.))
                    .border_2()
                    .border_color(rgb(NAV))
                    .bg(rgb(0x73e3cc))
                    .items_center()
                    .justify_center()
                    .child(gpui::div().size(px(7.)).bg(rgb(NAV)).rounded_full()),
            );
        bar = bar
            .child(icon)
            .child(bold("PTCG", 20., WHITE))
            .child(label("HEADLESS", 11., 0x93a7bd))
            .child(line_v());
        if self.page == Page::Match {
            bar = bar
                .child(bold(
                    if self.human {
                        "人机对战"
                    } else {
                        "AI 观战"
                    },
                    15.,
                    WHITE,
                ))
                .child(spacer())
                .child(label(
                    if self.lib.region == "en" {
                        "英文标准"
                    } else {
                        "简中标准"
                    },
                    13.,
                    0xb5c5d5,
                ))
                .child(button(
                    cx,
                    "离开对局",
                    Cmd::Ask(Confirmation::Leave),
                    Tone::Dark,
                ));
        } else {
            for (title, page) in [("对战中心", Page::Setup), ("卡组管理", Page::Editor)] {
                bar = bar.child(nav_btn(cx, title, Cmd::Page(page), self.page == page));
            }
            bar = bar.child(spacer()).child(label("标准环境", 12., 0xaabcd0));
            for (lang, r) in [("简中", "zh-CN"), ("EN", "en")] {
                bar = bar.child(nav_btn(
                    cx,
                    lang,
                    Cmd::Switch(Switch::Region(r)),
                    self.lib.region == r,
                ));
            }
        }
        bar
    }
}

impl Render for Desktop {
    fn render(&mut self, win: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let width = f32::from(win.viewport_size().width);
        let page = match self.page {
            Page::Setup => self.setup(width, cx).into_any_element(),
            Page::Editor => self.editor(width, cx).into_any_element(),
            Page::Match => self.board(win, cx).into_any_element(),
        };
        col()
            .size_full()
            .relative()
            .bg(rgb(BG))
            .font_family(FONT)
            .text_color(rgb(INK))
            .text_size(px(14.))
            .line_height(px(21.))
            .child(self.nav(cx))
            .when_some(self.notice.as_ref(), |d, (ok, s)| {
                d.child(
                    row()
                        .flex_shrink_0()
                        .px(px(28.))
                        .py(px(5.))
                        .bg(rgb(if *ok { MINT } else { 0xffede6 }))
                        .child(label(s.clone(), 13., if *ok { TEAL } else { DANGER }))
                        .child(spacer())
                        .child(button(cx, "关闭", Cmd::Close, Tone::Plain)),
                )
            })
            .child(page)
            .when_some(self.modal.as_ref(), |d, m| {
                d.child(self.overlay(m, win, cx))
            })
    }
}

fn main() {
    let root = cardlab::library::project_root();
    let lib = open_library(&root, "zh-CN").unwrap_or_else(|e| {
        eprintln!("加载卡库失败：{e}");
        std::process::exit(1)
    });
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        cx.intercept_keystrokes(|event, win, cx| {
            if event.keystroke.key == "escape" && cx.stop_active_drag(win) {
                cx.stop_propagation();
            }
        })
        .detach();
        Theme::change(ThemeMode::Light, None, cx);
        Theme::global_mut(cx).font_family = FONT.into();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1080.), px(680.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("PTCG Headless Engine  ·  本地对战室".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |win, cx| {
                let view = cx.new(|cx| Desktop::new(root, lib, win, cx));
                cx.new(|cx| Root::new(view, win, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::{SaveIntent, save_intent};

    #[test]
    fn overwrite_requires_the_original_confirmation_target() {
        assert_eq!(save_intent(None, None), Ok(SaveIntent::Create));
        assert_eq!(save_intent(Some(2), None), Ok(SaveIntent::Ask(2)));
        assert_eq!(save_intent(Some(2), Some(2)), Ok(SaveIntent::Overwrite));
        assert!(save_intent(Some(3), Some(2)).is_err());
        assert!(save_intent(None, Some(2)).is_err());
    }
}
