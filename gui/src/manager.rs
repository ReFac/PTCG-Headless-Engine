//! Settings tools. A replay borrows the table UI but owns a read-only history
//! and a separate card library. It cannot replace an active game or draft.
use super::*;
use gpui::{Div, div};
use std::fs;

#[derive(Default)]
pub struct Managers {
    records: Vec<archive::Item>,
    records_page: usize,
    journals: bool,
    pub cards_page: usize,
    pub removing: Option<usize>,
    previous: Option<(Page, Mode)>,
}

#[derive(Debug, Clone, Copy)]
pub enum Command {
    OpenRecords,
    Journals(bool),
    Refresh,
    RecordPage(usize),
    Show(usize),
    Play(usize),
    Remove(Option<usize>),
    Confirm(usize),
    CardPage(usize),
    Locate(usize),
}
const ROWS: usize = 6;

impl Desktop {
    pub fn start_archive(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        let names = match self.mode {
            Mode::Pair => std::array::from_fn(|seat| {
                let name = ptcg_pair::nickname(read(&session.frame().view["players"][seat]));
                if name.is_empty() {
                    if seat == 0 {
                        "我方".into()
                    } else {
                        "好友".into()
                    }
                } else {
                    name
                }
            }),
            Mode::Human => ["玩家".into(), "Computer".into()],
            Mode::Watch => ["Computer I".into(), "Computer II".into()],
        };
        session.names = names.clone();
        session.decks = self.lib.selected.map(|i| self.lib.entries[i].name.clone());
        if (self.mode == Mode::Human && !self.prefs.record[0])
            || (self.mode == Mode::Watch && !self.prefs.record[1])
        {
            return;
        }
        match archive::Header::new(&self.lib, self.mode, names)
            .and_then(|h| archive::Writer::create(&archive::folder(&self.root), &h))
        {
            Ok(w) => session.writer = Some(w),
            Err(e) => self.notice = Some((false, e)),
        }
    }
    pub fn persist_match(&mut self) {
        if let Some(s) = &mut self.session
            && let Err(e) = s.save_frames()
        {
            self.notice = Some((false, e));
        }
    }
    pub(super) fn refresh_records(&mut self) -> Result<(), String> {
        let dir = archive::folder(&self.root);
        self.managers.records = archive::list_records(&dir, self.managers.journals)?;
        self.managers.records_page = 0;
        self.managers.removing = None;
        Ok(())
    }
    fn card_file(&self, id: usize) -> Option<PathBuf> {
        if let Some(path) = self.art.file(id).filter(|f| f.is_file()) {
            return Some(path);
        }
        let print = self.lib.c.printing(id)?;
        let path = self
            .root
            .join("data/art")
            .join(self.lib.region)
            .join(&print.set_code)
            .join(format!("{}.svg", print.official_id));
        path.is_file().then_some(path)
    }
    pub fn manage(&mut self, cmd: Command, win: &mut Window, cx: &mut Cx) -> Result<(), String> {
        use Command::*;
        let item = |i: usize| self.managers.records.get(i).ok_or("记录已更改，请刷新");
        match cmd {
            Locate(i) => {
                let file = self.card_file(i).ok_or("没有可用的卡图文件")?;
                cx.reveal_path(&file.canonicalize().map_err(|e| e.to_string())?);
            }
            CardPage(n) => self.managers.cards_page = n,
            RecordPage(n) => {
                self.managers.records_page = n;
                self.managers.removing = None;
            }
            Refresh => self.refresh_records()?,
            Journals(on) => {
                self.managers.journals = on;
                self.refresh_records()?;
            }
            OpenRecords => {
                let folder = archive::folder(&self.root);
                fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                cx.open_with_system(&folder);
            }
            Show(i) => {
                let item = item(i)?;
                item.check()?;
                cx.reveal_path(&item.path.canonicalize().map_err(|e| e.to_string())?);
            }
            Remove(i) => self.managers.removing = i,
            Confirm(i) if self.managers.removing == Some(i) => {
                let record = item(i)?;
                record.check()?;
                if (record.journal && self.session.is_some())
                    || self
                        .session
                        .as_ref()
                        .and_then(|s| s.writer.as_ref())
                        .is_some_and(|w| w.path == record.path)
                {
                    return Err("对战仍在进行".into());
                }
                fs::remove_file(&record.path).map_err(|e| e.to_string())?;
                self.refresh_records()?;
            }
            Confirm(_) => {}
            Play(i) => {
                if self.session.is_some() {
                    return Err("请先离开当前对局".into());
                }
                let replay = item(i)?.play()?;
                let lib = open_library(&self.root, replay.header.pool()?)?;
                self.managers.previous = Some((self.page, self.mode));
                self.original_lib = Some(std::mem::replace(&mut self.lib, lib));
                self.reload_art(win, cx);
                self.mode = replay.header.mode;
                let mut s = Session::from_recording(replay);
                if self.mode == Mode::Watch {
                    s.set_viewer(self.prefs.perspective);
                }
                self.session = Some(s);
                self.page = Page::Match;
                self.modal = None;
                self.stop_timer();
            }
        }
        Ok(())
    }
    pub fn return_from_replay(&mut self, win: &mut Window, cx: &mut Cx) {
        if let Some((page, mode)) = self.managers.previous.take() {
            self.mode = mode;
            self.page = page;
            if let Err(e) = self.go_settings(Section::Records, win, cx) {
                self.notice = Some((false, e));
            }
        }
    }
    fn pager(&self, page: usize, n: usize, change: fn(usize) -> Command, cx: &mut Cx) -> Div {
        let pages = n.div_ceil(ROWS).max(1);
        row()
            .flex_shrink_0()
            .gap_3()
            .justify_end()
            .child(label(
                ui_format!("共 {n} 项", "{n} entries"),
                13.,
                skin().muted,
            ))
            .child(spacer())
            .when(page > 0, |r| {
                r.child(button(
                    cx,
                    "上一页",
                    Cmd::Manage(change(page - 1)),
                    Tone::Dark,
                ))
            })
            .child(bold(format!("{} / {}", page + 1, pages), 13., skin().slate))
            .when(page + 1 < pages, |r| {
                r.child(button(
                    cx,
                    "下一页",
                    Cmd::Manage(change(page + 1)),
                    Tone::Dark,
                ))
            })
    }
    pub fn records_panel(&self, cx: &mut Cx) -> Div {
        use Command::*;
        let records = &self.managers.records;
        let page = self.managers.records_page;
        let mut list = scroll("recordings").min_h_0();
        if records.is_empty() {
            list = list.child(
                col()
                    .pt_5()
                    .gap_3()
                    .child(label("暂无对战记录", 14., skin().muted))
                    .when(!self.managers.journals, |d| d.child(self.save_options(cx))),
            );
        }
        for (i, item) in records.iter().enumerate().skip(page * ROWS).take(ROWS) {
            let mut line = row()
                .gap_2()
                .h(px(60.))
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(skin().edge));
            let active = (item.journal && self.session.is_some())
                || self
                    .session
                    .as_ref()
                    .and_then(|s| s.writer.as_ref())
                    .is_some_and(|w| w.path == item.path);
            let (title, info) = if let Some(h) = &item.header {
                (
                    format!("{}  ·  {}", h.date, h.mode.label()),
                    format!(
                        "{}  ·  {}  /  {}  ·  {} KB",
                        h.region,
                        tr(&h.names[0]),
                        tr(&h.names[1]),
                        item.size.div_ceil(1024)
                    ),
                )
            } else {
                (
                    tr(if item.journal {
                        "房主日志"
                    } else {
                        "无法读取记录"
                    })
                    .into(),
                    item.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                )
            };
            line = line.child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(bold(title, 14., skin().ink).truncate())
                    .child(label(info, 12., skin().muted).truncate()),
            );
            if self.managers.removing == Some(i) {
                line = line
                    .child(bold("删除这条记录？", 13., skin().danger))
                    .child(button(cx, "取消", Cmd::Manage(Remove(None)), Tone::Dark))
                    .child(button(cx, "确认删除", Cmd::Manage(Confirm(i)), Tone::Red));
            } else {
                line = line
                    .when(
                        self.session.is_none() && (item.header.is_some() || item.journal),
                        |r| r.child(button(cx, "回放", Cmd::Manage(Play(i)), Tone::Selected)),
                    )
                    .child(button(cx, "定位文件", Cmd::Manage(Show(i)), Tone::Dark))
                    .when(!active, |r| {
                        r.child(button(
                            cx,
                            "删除",
                            Cmd::Manage(Remove(Some(i))),
                            Tone::Plain,
                        ))
                    });
            }
            list = list.child(line);
        }
        col()
            .px_5()
            .pb_4()
            .gap_2()
            .flex_1()
            .min_h_0()
            .child(
                row()
                    .gap_2()
                    .child(option(
                        cx,
                        "回放",
                        Cmd::Manage(Journals(false)),
                        !self.managers.journals,
                    ))
                    .child(option(
                        cx,
                        "房主日志",
                        Cmd::Manage(Journals(true)),
                        self.managers.journals,
                    ))
                    .child(spacer())
                    .child(button(
                        cx,
                        "自动保存",
                        Cmd::Set(Setting::Tab(Section::General)),
                        Tone::Plain,
                    ))
                    .child(button(cx, "刷新", Cmd::Manage(Refresh), Tone::Dark))
                    .child(button(
                        cx,
                        "打开目录",
                        Cmd::Manage(OpenRecords),
                        Tone::Selected,
                    )),
            )
            .when(self.session.is_some(), |d| {
                d.child(label("离开当前对局后可播放记录。", 12., skin().muted))
            })
            .child(list)
            .child(self.pager(page, records.len(), RecordPage, cx))
    }
    pub fn cards_panel(&self, cx: &mut Cx) -> Div {
        let ids = self
            .lib
            .index
            .search(&self.card_query.read(cx).value(), None, None);
        let page = self
            .managers
            .cards_page
            .min(ids.len().saturating_sub(1) / ROWS);
        let mut list = scroll("card-files").min_h_0();
        if ids.is_empty() {
            list = list.child(label("未找到匹配的卡牌", 14., skin().muted));
        }
        for &i in ids.iter().skip(page * ROWS).take(ROWS) {
            let card = &self.lib.c.cards[i];
            let print = self.lib.c.printing(i);
            let set = print.map(|p| p.set_code.as_str()).unwrap_or("");
            let kind = if self.art.file(i).is_some() {
                "Mod"
            } else {
                "原版卡面"
            };
            list = list.child(
                row()
                    .gap_2()
                    .h(px(61.))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(skin().edge))
                    .child(
                        hit(cx, Cmd::Detail(i))
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_3()
                            .card_tip(i, cx)
                            .child(self.face(i).thumbnail())
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(bold(&card.name, 14., skin().ink).truncate())
                                    .child(
                                        label(
                                            format!("{}  ·  {}", set, self.lib.index.printing(i)),
                                            12.,
                                            skin().muted,
                                        )
                                        .truncate(),
                                    ),
                            ),
                    )
                    .child(tag(kind, skin().teal, skin().mint))
                    .child(button(cx, "查看", Cmd::Detail(i), Tone::Plain).id(("read-card", i)))
                    .child(button(
                        cx,
                        "定位文件",
                        Cmd::Manage(Command::Locate(i)),
                        Tone::Dark,
                    )),
            );
        }
        col()
            .flex_1()
            .min_h_0()
            .px_5()
            .pb_4()
            .gap_2()
            .child(
                row()
                    .gap_2()
                    .child(tag(
                        if self.lib.region == "en" {
                            "英文标准"
                        } else {
                            "简中标准"
                        },
                        skin().teal,
                        skin().mint,
                    ))
                    .child(div().flex_1().min_w_0().child(input(&self.card_query)))
                    .child(button(
                        cx,
                        "打开目录",
                        Cmd::OpenArtDir(ArtTab::Faces),
                        Tone::Dark,
                    )),
            )
            .child(list)
            .child(self.pager(page, ids.len(), Command::CardPage, cx))
    }
}
