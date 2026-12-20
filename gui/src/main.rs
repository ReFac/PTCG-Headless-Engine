//! Local desktop client. The engine remains usable without desktop dependencies.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Keep the engine's Chinese protocol and card catalog independent of UI language.
macro_rules! ui_format {
    ($zh:literal,$en:literal $(, $value:expr)* $(,)?) => {
        if crate::i18n::english() {format!($en $(,$value)*)} else {format!($zh $(,$value)*)}
    }
}
mod archive;
mod art_mod;
mod audio;
mod console;
mod i18n;
mod manager;
mod music;
mod preferences;
mod splash;
use audio::{Audio, Sound};
use i18n::tr;
use preferences::{Prefs, Section, Setting};
mod card_face;
mod collection;
mod lobby;
mod pair;
mod prints;
mod sigils;
mod style;
mod table;
mod weights;
#[cfg(any(windows, test))]
mod windows;

use art_mod::{ArtMods, ArtTab};
use card_face::peek::CardTip;
use cardlab::client::decks;
use cardlab::{Catalog, Deck};
use decks::{Arrangement, Group};
use gpui::{
    App, Bounds, Context, Entity, SharedString, TitlebarOptions, Window, WindowBounds,
    WindowOptions, prelude::*, px, rgb, size,
};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{Input, InputEvent, InputState, TextareaState},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Mode {
    Human,
    Watch,
    Pair,
}
impl Mode {
    fn human(self) -> bool {
        self != Self::Watch
    }
    fn label(self) -> &'static str {
        match self {
            Self::Human => "Player VS Computer",
            Self::Watch => "Computer VS Computer",
            Self::Pair => "Player VS Player",
        }
    }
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
    Preferences,
    ImportDeck,
    Gallery(usize),
    Opening,
    Toss {
        heads: bool,
        called: bool,
        winner: usize,
        start: std::time::Instant,
    },
    Result(std::time::Instant),
    Pairing,
    Pick(usize),
    Preview(usize),
    Settings(usize),
    Detail(usize, Option<Box<Modal>>, bool),
    Confirm(Confirmation),
    Cards(String, Vec<(String, Vec<usize>)>),
    Prints(Option<usize>, usize),
    Drop {
        frame: usize,
        actions: Vec<usize>,
    },
}

#[derive(Clone, Copy, Debug)]
enum Cmd {
    Preferences,
    Set(Setting),
    Manage(manager::Command),
    Toss(bool),
    ShowResult,
    ArtMods(ArtTab),
    RefreshArt,
    OpenArtDir(ArtTab),
    BackSide(usize),
    ChooseBack(usize, Option<usize>),
    Style(ArtTab, Option<usize>),
    ChooseArt(Option<usize>),
    ToggleCardText,
    ToggleSidebar,
    ToggleMotion,
    Arrange(Arrangement),
    Grid(bool),
    Page(Page),
    Switch(Switch),
    Close,
    Confirm(Confirmation),
    Ask(Confirmation),
    Mode(Mode),
    Pair(pair::Command),
    Pick(usize),
    Preview(usize),
    Settings(usize),
    Choose(usize, usize),
    Blind(usize),
    Rematch,
    Weights(weights::Command),
    Seed,
    Start,
    Group(Option<Group>),
    DeckGroup(Option<&'static str>),
    PickerGroup(Option<&'static str>),
    CreateGroup,
    DeleteGroup(usize),
    SetDeckGroup,
    SetDeckGroupTo(Option<usize>),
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
    DropAction(usize, usize),
    Advance,
    Previous,
    Live,
    Play,
    Speed(usize),
    Jump(usize),
    Zone(table::Zone),
    DismissOverlay,
    ShowOverlay,
    ConsoleToggle,
    ConsoleRun,
    ConsoleClear,
    OpenImport,
    ImportPaste,
    ImportApply,
    ToggleCheats,
    CheatUndo,
    CheatPeekHand,
    CheatPeekPrizes,
    CheatPeekTop,
    CheatDraw,
    CheatHeal,
    CheatWin,
}

fn format_region(key: &str) -> &'static str {
    if key == "en" { "en" } else { "zh-CN" }
}
fn format_label(key: &str) -> &'static str {
    match key {
        "zh-CN-20.0" => "CN 20.0",
        "en" => "英文标准",
        _ => "CN 19.0",
    }
}
fn lib_format_key(lib: &Library) -> &'static str {
    if lib.c.environment().preview == Some(cardlab::environment::Preview::Subway20) {
        "zh-CN-20.0"
    } else {
        lib.region
    }
}

fn catalog(region: &str) -> Result<&'static Catalog, String> {
    // Game borrows its card database. Each format is loaded at most once.
    static ZH20: OnceLock<Result<Catalog, String>> = OnceLock::new();
    static ZH: OnceLock<Result<Catalog, String>> = OnceLock::new();
    static EN: OnceLock<Result<Catalog, String>> = OnceLock::new();
    match region {
        "en" => EN
            .get_or_init(|| {
                Catalog::standard("en", Default::default()).and_then(Catalog::with_printings)
            })
            .as_ref()
            .map_err(Clone::clone),
        "zh-CN-20.0" => ZH20
            .get_or_init(|| {
                let path = cardlab::library::project_root().join("configs/subway-20.json");
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("无法读取 {} · {e}", path.display()))?;
                let env = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("解析 20.0 配置失败 · {e}"))?;
                Catalog::standard("zh-CN", env).and_then(Catalog::with_printings)
            })
            .as_ref()
            .map_err(Clone::clone),
        _ => ZH
            .get_or_init(|| {
                Catalog::standard("zh-CN", Default::default()).and_then(Catalog::with_printings)
            })
            .as_ref()
            .map_err(Clone::clone),
    }
}

type Library = decks::Library<'static>;
fn open_library(root: &std::path::Path, format_key: &'static str) -> Result<Library, String> {
    Library::desktop(root, format_region(format_key), catalog(format_key)?)
}

struct Desktop {
    root: PathBuf,
    format_key: &'static str,
    lib: Library,
    art: ArtMods,
    back_side: usize,
    prefs: Prefs,
    section: Section,
    managers: manager::Managers,
    nickname: Entity<InputState>,
    card_query: Entity<InputState>,
    frame_pacer: preferences::FramePacer,
    original_lib: Option<Library>,
    audio: Audio,
    songs: Vec<String>,
    page: Page,
    modal: Option<Modal>,
    mode: Mode,
    pair_address: Entity<InputState>,
    pair_link: Entity<InputState>,
    pair_code: Entity<InputState>,
    lan: pair::Lobby,
    blind: [bool; 2],
    meter: preferences::Meter,
    connection: Option<pair::Connection>,
    wide_mat: bool,
    motion_enabled: bool,
    weights: weights::Manager,
    seed: Entity<InputState>,
    query: Entity<InputState>,
    filter: Entity<InputState>,
    picker_filter: Entity<InputState>,
    custom_group: Entity<InputState>,
    new_group: Entity<InputState>,
    import_text: Entity<TextareaState>,
    import_preview: Option<decks::ParsedDeck>,
    console: console::Console,
    splash: splash::Splash,
    deck_group: Option<&'static str>,
    picker_group: Option<&'static str>,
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
    overlay_dismissed_frame: Option<usize>,
    drag_toast: Option<(String, u64)>,
    drag_toast_token: u64,
    spreads: [lobby::Spread; 2],
    arena: std::sync::Arc<gpui::RenderImage>,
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
        let prefs = Prefs::load(&root);
        i18n::set(prefs.english);
        win.set_window_title(tr("PTCG-headless"));
        let nickname =
            cx.new(|cx| InputState::new(win, cx).placeholder(tr("输入昵称，最多 16 字")));
        set_text(&nickname, prefs.nickname.clone(), win, cx);
        let card_query =
            cx.new(|cx| InputState::new(win, cx).placeholder(tr("搜索卡名、编号、招式或效果")));
        cx.subscribe(&card_query, |app, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                app.managers.cards_page = 0;
                cx.notify();
            }
        })
        .detach();
        let pair_code = cx.new(|cx| InputState::new(win, cx).placeholder(tr("输入 6 位 PIN")));
        let pair_link = cx.new(|cx| {
            InputState::new(win, cx).placeholder(tr("粘贴或输入 ptcg://join?... 直达链接"))
        });
        cx.subscribe_in(&pair_link, win, |app, _, e: &InputEvent, win, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) && app.modal.is_none() {
                app.dispatch(Cmd::Pair(pair::Command::JoinLink), win, cx);
            }
        })
        .detach();
        cx.subscribe_in(&pair_code, win, |app, _, e: &InputEvent, win, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) && app.modal.is_none() {
                app.dispatch(Cmd::Pair(pair::Command::Join), win, cx);
            }
        })
        .detach();
        let query =
            cx.new(|cx| InputState::new(win, cx).placeholder(tr("搜索卡名、编号、招式或效果")));
        let filter = cx.new(|cx| InputState::new(win, cx).placeholder(tr("搜索卡组或分组")));
        let picker_filter = cx.new(|cx| InputState::new(win, cx).placeholder(tr("搜索卡组或分组")));
        let custom_group =
            cx.new(|cx| InputState::new(win, cx).placeholder(tr("输入自定义分组，如 比赛 / 测试")));
        let new_group =
            cx.new(|cx| InputState::new(win, cx).placeholder(tr("新分组名称")));
        let import_text = cx.new(|cx| {
            TextareaState::new(win, cx).placeholder(tr("粘贴 PTCGL / Limitless 卡表文本…"))
        });
        let console = console::Console::new(win, cx);
        let splash = splash::Splash::new(prefs.motion && !cx.reduce_motion());
        let name = cx.new(|cx| InputState::new(win, cx).placeholder(tr("给卡组命名")));
        let seed = cx.new(|cx| InputState::new(win, cx).placeholder(tr("随机")));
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
        let mut art = ArtMods::open(&root, &lib);
        art.texture = prefs.texture;
        art.apply_skin();
        Self {
            art,
            back_side: 0,
            root,
            format_key: lib_format_key(&lib),
            lib,
            page: Page::Setup,
            modal: None,
            mode: Mode::Human,
            pair_code,
            pair_link,
            pair_address: cx.new(|cx| InputState::new(win, cx).placeholder(tr("房主 IP:端口"))),
            lan: Default::default(),
            blind: [false; 2],
            meter: Default::default(),
            nickname,
            card_query,
            original_lib: None,
            frame_pacer: Default::default(),
            managers: Default::default(),
            section: Section::General,
            connection: None,
            wide_mat: false,
            motion_enabled: prefs.motion && !cx.reduce_motion(),
            audio: Audio::open(&prefs),
            songs: Vec::new(),
            prefs,
            weights: weights::Manager::default(),
            seed,
            query,
            filter,
            picker_filter,
            custom_group,
            new_group,
            import_text,
            import_preview: None,
            console,
            splash,
            deck_group: None,
            picker_group: None,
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
            overlay_dismissed_frame: None,
            drag_toast: None,
            drag_toast_token: 0,
            spreads: Default::default(),
            // Decode this large, bundled backdrop once so even the first frame is
            // complete on software renderers. Deck art remains independently cached.
            arena: cx
                .svg_renderer()
                .render_single_frame(include_bytes!("../assets/arena.svg"), 1.)
                .expect("bundled arena SVG"),
            timer: 0,
        }
    }
    fn player(&self) -> &str {
        if self.prefs.nickname.is_empty() {
            "Player"
        } else {
            &self.prefs.nickname
        }
    }
    fn deck_label(&self, side: usize) -> String {
        if self.blind[side] {
            tr("随机卡组").into()
        } else {
            self.lib.entries[self.lib.selected[side]].name.clone()
        }
    }
    fn deal(&self, side: usize) -> Result<&Deck, String> {
        use rand::seq::IteratorRandom;
        if !self.blind[side] {
            return Ok(&self.lib.lineups[side]);
        }
        self.lib
            .tournament_pool()
            .choose(&mut rand::thread_rng())
            .map(|entry| &entry.deck)
            .ok_or_else(|| tr("没有可用的赛事卡组").into())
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
                self.format_key = lang;
                self.deck_group = None;
                self.picker_group = None;
                self.lan = Default::default();
                self.blind = [false; 2];
                self.managers.set = None;
                self.managers.cards_page = 0;
                set_text(&self.pair_address, "", win, cx);
                set_text(&self.pair_link, "", win, cx);
                set_text(&self.pair_code, "", win, cx);
                self.reload_art(win, cx);
                self.spreads = Default::default();
                self.group = None;
                self.subtype = None;
                self.element = None;
                self.page_no = 0;
                set_text(&self.query, "", win, cx);
                set_text(&self.filter, "", win, cx);
                set_text(&self.custom_group, "", win, cx);
                set_text(&self.new_group, "", win, cx);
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
                    ui_format!("{} 副本", "{} copy", d.name)
                },
            )
        });
        if let Switch::Lineup(side) = what {
            self.draft = self.lib.lineups[side].clone();
        }
        set_text(&self.name, self.draft_title.clone(), win, cx);
        let group_text = source
            .and_then(|i| self.lib.entries.get(i))
            .filter(|e| e.custom && e.group != "未分组")
            .map(|e| e.group.clone())
            .unwrap_or_default();
        set_text(&self.custom_group, group_text, win, cx);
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
            .position(|d| d.custom && decks::name_matches(&d.name, &name));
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
        self.notice = Some((true, ui_format!("已保存「{name}」", "Saved “{name}”")));
        Ok(())
    }
    fn reload_art(&mut self, win: &mut Window, cx: &mut Cx) {
        self.art.sweep(true, win, cx);
        self.art = ArtMods::open(&self.root, &self.lib);
        self.art.texture = self.prefs.texture;
        self.art.apply_skin();
    }
    fn dispatch(&mut self, cmd: Cmd, win: &mut Window, cx: &mut Cx) {
        let (page, had_modal) = (self.page, self.modal.is_some());
        self.notice = None;
        match cmd {
            Cmd::Jump(_)
            | Cmd::Previous
            | Cmd::Live
            | Cmd::Ask(_)
            | Cmd::Preferences
            | Cmd::ArtMods(_) => self.audio.stop(),
            Cmd::Act(..)
            | Cmd::DropAction(..)
            | Cmd::Advance
            | Cmd::Set(Setting::Test | Setting::Mute | Setting::Level(..))
            | Cmd::Toss(_) => {}
            _ => self.audio.play(Sound::Tap),
        }
        if let Err(e) = self.execute(cmd, win, cx) {
            self.log_console(console::LogKind::Err, e.clone());
            self.notice = Some((false, e))
        } else if let Some((ok, msg)) = &self.notice {
            self.log_console(
                if *ok {
                    console::LogKind::Ok
                } else {
                    console::LogKind::Err
                },
                msg.clone(),
            );
        }
        self.persist_match();
        if self.modal.is_some()
            && let Some(s) = self.session.as_mut()
        {
            s.stop_motion();
        }
        // Occlusion blocks pointer events, but a text field retains keyboard focus.
        if self.page != page || self.modal.is_some() != had_modal {
            win.blur(cx);
        }
        cx.notify()
    }
    fn execute(&mut self, cmd: Cmd, win: &mut Window, cx: &mut Cx) -> Result<(), String> {
        match cmd {
            Cmd::Preferences => {
                self.go_settings(Section::General, win, cx)?;
            }
            Cmd::Manage(command) => self.manage(command, win, cx)?,
            Cmd::Set(setting) => self.change_setting(setting, win, cx)?,
            Cmd::Toss(heads) if self.mode == Mode::Pair => {
                self.modal = None;
                self.pair_command(pair::Command::Host(heads), win, cx)?;
            }
            Cmd::Rematch => {
                set_text(&self.seed, "", win, cx);
                return self.execute(Cmd::Start, win, cx);
            }
            Cmd::Start if self.mode.human() => {
                self.modal = Some(Modal::Opening);
                self.stop_timer()
            }
            Cmd::ShowResult => {
                if self.session.as_ref().is_some_and(Session::showing_outcome) {
                    self.modal = Some(Modal::Result(std::time::Instant::now()));
                }
            }
            Cmd::ArtMods(tab) => {
                self.go_settings(Section::Mods(tab), win, cx)?;
            }
            Cmd::RefreshArt => self.reload_art(win, cx),
            Cmd::OpenArtDir(tab) => ArtMods::open_folder(&self.root, tab, cx)?,
            Cmd::Style(tab, choice) => self.art.select_style(&self.root, tab, choice)?,
            Cmd::BackSide(seat) => self.back_side = seat,
            Cmd::ChooseBack(seat, choice) => self.art.choose_back(&self.root, seat, choice)?,
            Cmd::ChooseArt(choice) => {
                self.art.choose(&self.root, choice)?;
                self.art.sweep(true, win, cx);
            }
            Cmd::ToggleCardText => {
                if let Some(Modal::Detail(_, _, text)) = &mut self.modal {
                    *text = !*text;
                }
            }
            Cmd::ToggleMotion => {
                self.motion_enabled = !self.motion_enabled;
                self.prefs.motion = self.motion_enabled;
                self.prefs.save(&self.root)?;
                if let Some(s) = self.session.as_mut() {
                    s.stop_motion();
                }
            }
            Cmd::ToggleSidebar => self.wide_mat = !self.wide_mat,
            Cmd::Page(page) => self.page = page,
            Cmd::Switch(s) => {
                if matches!(s, Switch::Region(r) if r == self.format_key) {
                    return Ok(());
                }
                if self.dirty(cx) {
                    self.modal = Some(Modal::Confirm(Confirmation::Discard(s)))
                } else {
                    self.switch(s, win, cx)?
                }
            }
            Cmd::Mode(mode) => self.mode = mode,
            Cmd::Pair(command) => self.pair_command(command, win, cx)?,
            Cmd::Pick(side) => {
                set_text(&self.picker_filter, "", win, cx);
                self.picker_group = None;
                self.modal = Some(Modal::Pick(side))
            }
            Cmd::Blind(side) => {
                self.blind[side] = true;
                self.modal = None
            }
            Cmd::Choose(side, id) => {
                self.blind[side] = false;
                self.lib.choose(side, id)?;
                self.modal = None
            }
            Cmd::Preview(side) => self.modal = Some(Modal::Preview(side)),
            Cmd::Settings(side) => self.modal = Some(Modal::Settings(side)),
            Cmd::Weights(action) => self.manage_weights(action, win, cx)?,
            Cmd::Seed => set_text(&self.seed, rand::random::<u32>().to_string(), win, cx),
            Cmd::Grid(on) => self.grid = on,
            Cmd::Arrange(order) => self.arrangement = order,
            Cmd::Group(g) => {
                self.group = g;
                self.element = None;
                self.subtype = None;
                self.page_no = 0
            }
            Cmd::DeckGroup(g) => self.deck_group = g,
            Cmd::PickerGroup(g) => self.picker_group = g,
            Cmd::CreateGroup => {
                let raw = self.new_group.read(cx).value().to_string();
                let saved = self.lib.create_group(&self.root, &raw)?;
                set_text(&self.new_group, "", win, cx);
                self.notice = Some((
                    true,
                    ui_format!("已新建分组「{saved}」", "Created group “{saved}”"),
                ));
            }
            Cmd::DeleteGroup(idx) => {
                let Some(group_name) = self.lib.custom_groups.get(idx).cloned() else {
                    return Err("分组不存在".into());
                };
                let moved = self.lib.delete_group(&self.root, &group_name)?;
                self.notice = Some((
                    true,
                    ui_format!(
                        "已删除分组「{group_name}」（{moved} 套卡组移回未分组）",
                        "Deleted group “{group_name}” ({moved} moved to ungrouped)"
                    ),
                ));
            }
            Cmd::SetDeckGroup => {
                let Some(index) = self.draft_base else {
                    return Err("请先选择或保存自定义卡组".into());
                };
                let name = self.lib.entries[index].name.clone();
                let group = self.custom_group.read(cx).value().to_string();
                let saved = self.lib.set_deck_group(&self.root, &name, &group)?;
                set_text(
                    &self.custom_group,
                    if saved == "未分组" {
                        String::new()
                    } else {
                        saved.clone()
                    },
                    win,
                    cx,
                );
                self.notice = Some((
                    true,
                    ui_format!("已将「{name}」设为分组「{saved}」", "Moved “{name}” to group “{saved}”"),
                ));
            }
            Cmd::SetDeckGroupTo(target) => {
                let Some(index) = self.draft_base else {
                    return Err("请先选择或保存自定义卡组".into());
                };
                let name = self.lib.entries[index].name.clone();
                let group = match target {
                    None => String::new(),
                    Some(i) => self
                        .lib
                        .custom_groups
                        .get(i)
                        .cloned()
                        .ok_or("分组不存在")?,
                };
                let saved = self.lib.set_deck_group(&self.root, &name, &group)?;
                set_text(
                    &self.custom_group,
                    if saved == "未分组" {
                        String::new()
                    } else {
                        saved.clone()
                    },
                    win,
                    cx,
                );
                self.notice = Some((
                    true,
                    ui_format!("已将「{name}」设为分组「{saved}」", "Moved “{name}” to group “{saved}”"),
                ));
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
                self.blind[side] = false;
                self.page = Page::Setup;
            }
            Cmd::Prints(side, i) => self.modal = Some(Modal::Prints(side, i)),
            Cmd::ReplacePrint(side, from, to, n) => {
                let deck = match side {
                    Some(seat) => &mut self.lib.lineups[seat],
                    None => &mut self.draft,
                };
                decks::replace_print(self.lib.c, deck, from, to, n)?;
                self.modal = side.map(Modal::Preview);
            }
            Cmd::Detail(i) => {
                let parent = self.modal.take().map(Box::new);
                self.modal = Some(Modal::Detail(i, parent, false));
                self.stop_timer()
            }
            Cmd::Close => {
                self.modal = match self.modal.take() {
                    Some(Modal::Pairing) => {
                        self.connection = None;
                        None
                    }
                    Some(Modal::Gallery(_)) => Some(Modal::Preferences),
                    Some(Modal::Detail(_, Some(parent), _)) => Some(*parent),
                    Some(Modal::Prints(Some(side), _)) => Some(Modal::Preview(side)),
                    _ => None,
                };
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
                        if let Some(lib) = self.original_lib.take() {
                            self.format_key = lib_format_key(&lib);
                            self.lib = lib;
                            self.reload_art(win, cx);
                        }
                        self.connection = None;
                        self.session = None;
                        self.overlay_dismissed_frame = None;
                        self.drag_toast = None;
                        self.page = Page::Setup;
                        self.stop_timer();
                        self.return_from_replay(win, cx);
                    }
                    Confirmation::Concede => self.forfeit()?,
                }
            }
            Cmd::DismissOverlay => {
                if let Some(s) = &self.session {
                    self.overlay_dismissed_frame = Some(s.cursor());
                }
                self.schedule(cx);
            }
            Cmd::ShowOverlay => {
                self.overlay_dismissed_frame = None;
                if self.choice_overlay_blocks_playback() {
                    self.stop_timer();
                }
            }
            Cmd::ConsoleToggle => {
                self.console.toggle();
                if self.console.open {
                    self.splash.skip();
                }
            }
            Cmd::ConsoleRun => self.run_console_input(win, cx),
            Cmd::ConsoleClear => self.console.clear(),
            Cmd::OpenImport => {
                self.import_preview = None;
                self.modal = Some(Modal::ImportDeck);
                self.stop_timer();
            }
            Cmd::ImportPaste => {
                let text = cx
                    .read_from_clipboard()
                    .and_then(|i| i.text())
                    .ok_or("剪贴板中没有文本")?;
                self.import_text
                    .update(cx, |s, cx| s.set_value(text.clone(), win, cx));
                let parsed = decks::parse_deck_text(self.lib.c, &self.lib.index, &text);
                self.import_preview = Some(parsed);
            }
            Cmd::ImportApply => {
                let raw = self.import_text.read(cx).value().to_string();
                let parsed = decks::parse_deck_text(self.lib.c, &self.lib.index, &raw);
                if parsed.total == 0 {
                    self.import_preview = Some(parsed);
                    return Err("未能从文本中识别出当前卡池中的任何卡牌".into());
                }
                self.page = Page::Editor;
                self.draft_base = None;
                self.draft = parsed.deck.clone();
                if self.draft_title.is_empty() {
                    self.draft_title = tr("导入卡组").into();
                    set_text(&self.name, self.draft_title.clone(), win, cx);
                }
                let ok_msg = ui_format!(
                    "已导入 {} / 60 张（未匹配 {} 行）",
                    "Imported {} / 60 cards ({} unmatched)",
                    parsed.total,
                    parsed.missing.len()
                );
                let has_issues = !parsed.missing.is_empty() || !parsed.warnings.is_empty();
                self.import_preview = Some(parsed);
                if !has_issues {
                    self.modal = None;
                }
                self.notice = Some((!has_issues, ok_msg));
            }
            Cmd::ToggleCheats => {
                if self.is_multiplayer_locked() {
                    return Err("多人联机或回放模式下已强制禁用作弊功能".into());
                }
                self.prefs.cheats = !self.prefs.cheats;
                self.prefs.save(&self.root)?;
            }
            Cmd::CheatUndo
            | Cmd::CheatPeekHand
            | Cmd::CheatPeekPrizes
            | Cmd::CheatPeekTop
            | Cmd::CheatDraw
            | Cmd::CheatHeal
            | Cmd::CheatWin => self.cheat_action(cmd, cx)?,
            _ => self.match_command(cmd, cx)?,
        }
        Ok(())
    }
    fn render_console(&self, cx: &mut Cx) -> Option<gpui::Div> {
        self.console_overlay(cx)
    }
    fn render_splash(&self, cx: &mut Cx) -> Option<gpui::Stateful<gpui::Div>> {
        self.splash_overlay(cx)
    }
}

impl Render for Desktop {
    fn render(&mut self, win: &mut Window, cx: &mut Cx) -> impl IntoElement {
        self.tick_splash(win, cx);
        self.audio.release_failed_device();
        if self.prefs.stats {
            self.meter.sample();
            self.frame_pacer.request(self.prefs.fps, win, cx);
        }
        if let Some(session) = &mut self.session {
            if session.tick() {
                self.frame_pacer.request(self.prefs.fps, win, cx);
            }
            session.play_sounds(&self.audio, self.lib.c, table::toss::uses_die(&session.frame().view));
            if self.modal.is_none() && !cx.has_active_drag() && session.take_result() {
                let winner = session.frame().view["outcome"]["winner"].as_u64();
                self.audio.play(
                    if winner == Some(0) || (self.mode == Mode::Watch && winner.is_some()) {
                        Sound::Victory
                    } else {
                        Sound::Defeat
                    },
                );
                self.modal = Some(Modal::Result(std::time::Instant::now()));
                win.blur(cx);
            }
        }
        self.art.sweep(false, win, cx);
        let width = f32::from(win.viewport_size().width);
        let page = match self.page {
            Page::Setup => self.setup(win, cx).into_any_element(),
            Page::Editor => self.editor(width, cx).into_any_element(),
            Page::Match => self.board(win, cx).into_any_element(),
        };
        col()
            .size_full()
            .relative()
            .bg(rgb(skin().bg))
            .font_family(Theme::global(cx).font_family.clone())
            .text_color(rgb(skin().ink))
            .text_size(px(14.))
            .line_height(px(21.))
            .child(self.nav(cx))
            .when_some(
                self.notice
                    .as_ref()
                    .filter(|_| !matches!(self.modal, Some(Modal::Preferences))),
                |d, (ok, s)| {
                    d.child(
                        row()
                            .flex_shrink_0()
                            .px(px(28.))
                            .py(px(5.))
                            .bg(rgb(if *ok { skin().mint } else { skin().lilac }))
                            .child(label(
                                i18n::event(s),
                                13.,
                                if *ok { skin().teal } else { skin().danger },
                            ))
                            .child(spacer())
                            .child(button(cx, "关闭", Cmd::Close, Tone::Plain)),
                    )
                },
            )
            .child(page)
            .when_some(self.choice_overlay(win, cx), |d, overlay| d.child(overlay))
            .when_some(self.modal.as_ref(), |d, m| {
                d.child(self.overlay(m, win, cx))
            })
            .when_some(self.render_console(cx), |d, c| d.child(c))
            .when_some(self.render_splash(cx), |d, s| d.child(s))
    }
}

fn startup_error(message: &str) -> ! {
    eprintln!("{message}");
    #[cfg(windows)]
    windows::error_dialog(message);
    std::process::exit(1)
}

fn main() {
    // The Windows backend can panic during DirectWrite setup, even before
    // open_window has a chance to return a renderer error.
    #[cfg(windows)]
    if let Err(err) = std::panic::catch_unwind(run) {
        let detail = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        startup_error(&format!(
            "Windows 图形界面运行失败。请检查显卡驱动、Direct3D 11 支持与系统字体。\n{detail}"
        ));
    }
    #[cfg(not(windows))]
    run();
}

fn run() {
    let root = cardlab::library::project_root();
    let lib = open_library(&root, "zh-CN-20.0").unwrap_or_else(|e| {
        startup_error(&format!(
            "加载卡库失败。请检查项目目录 {} 中的 data 与 decks。\n{e}",
            root.display()
        ))
    });
    let pending_urls = std::sync::Arc::new(std::sync::Mutex::new(
        std::env::args()
            .skip(1)
            .filter(|a| a.starts_with("ptcg://") || a.starts_with("PTCG://"))
            .collect::<Vec<_>>(),
    ));
    let app = gpui_platform::application();
    {
        let pending = pending_urls.clone();
        app.on_open_urls(move |urls| {
            if let Ok(mut q) = pending.lock() {
                q.extend(urls);
            }
        });
    }
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        Theme::global_mut(cx).font_family = ui_font(cx).into();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let pref = Prefs::load(&root);
        let target = preferences::window_size(
            pref.resolution,
            cx.primary_display().map(|d| d.visible_bounds().size),
        );
        let bounds = Bounds::centered(None, target, cx);
        let minimum = size(px(1080.), px(680.));
        let placement = (WindowBounds::Windowed(bounds), minimum);
        #[cfg(windows)]
        let placement = cx.primary_display().map_or(placement, |display| {
            windows::fit_window(bounds, minimum, display.visible_bounds().size)
        });
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(placement.0),
                window_min_size: Some(placement.1),
                titlebar: Some(TitlebarOptions {
                    title: Some("PTCG-headless".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |win, cx| {
                let view = cx.new(|cx| Desktop::new(root, lib, win, cx));
                let desktop = view.downgrade();
                let queued: Vec<String> = pending_urls
                    .lock()
                    .map(|mut q| q.drain(..).collect())
                    .unwrap_or_default();
                if let Some(first) = queued.into_iter().next() {
                    view.update(cx, |app, cx| {
                        if let Err(e) = app.open_invite_link(&first, win, cx) {
                            app.notice = Some((false, e));
                        }
                    });
                }
                let poll_urls = pending_urls.clone();
                let weak_for_urls = desktop.clone();
                win.spawn(cx, async move |cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(250))
                            .await;
                        let urls: Vec<String> = poll_urls
                            .lock()
                            .map(|mut q| q.drain(..).collect())
                            .unwrap_or_default();
                        if urls.is_empty() {
                            continue;
                        }
                        if let Some(view) = weak_for_urls.upgrade() {
                            let _ = cx.update(|win, cx| {
                                view.update(cx, |app, cx| {
                                    for url in urls {
                                        if let Err(e) = app.open_invite_link(&url, win, cx) {
                                            app.notice = Some((false, e));
                                        }
                                    }
                                    cx.notify();
                                });
                            });
                        } else {
                            break;
                        }
                    }
                })
                .detach();
                cx.intercept_keystrokes(move |event, win, cx| {
                    let key = event.keystroke.key.as_str();
                    if let Some(view) = desktop.upgrade() {
                        if view.read(cx).splash.active() {
                            view.update(cx, |app, cx| {
                                app.splash.skip();
                                cx.notify();
                            });
                            cx.stop_propagation();
                            return;
                        }
                        if key == "`" || key == "f12" {
                            view.update(cx, |app, cx| app.dispatch(Cmd::ConsoleToggle, win, cx));
                            cx.stop_propagation();
                            return;
                        }
                        if view.read(cx).console.open {
                            if key == "up" {
                                view.update(cx, |app, cx| app.history_step(true, win, cx));
                                cx.stop_propagation();
                                return;
                            }
                            if key == "down" {
                                view.update(cx, |app, cx| app.history_step(false, win, cx));
                                cx.stop_propagation();
                                return;
                            }
                            if key == "escape" {
                                view.update(cx, |app, cx| app.dispatch(Cmd::ConsoleToggle, win, cx));
                                cx.stop_propagation();
                                return;
                            }
                        }
                    }
                    if key != "escape" {
                        return;
                    }
                    // A cancelled drag must not also dismiss its underlying dialog.
                    if cx.stop_active_drag(win) {
                        cx.stop_propagation();
                    } else if let Some(view) = desktop.upgrade()
                        && view.read(cx).modal.is_some()
                    {
                        view.update(cx, |app, cx| app.dispatch(Cmd::Close, win, cx));
                        cx.stop_propagation();
                    }
                })
                .detach();
                cx.new(|cx| Root::new(view, win, cx))
            },
        );
        cx.spawn(async move |_| {
            if let Err(e) = opening.await {
                startup_error(&format!("无法打开对战窗口。\n{e:#}"));
            }
        })
        .detach();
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
