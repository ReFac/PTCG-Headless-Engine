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
    pub set: Option<String>,
    files: bool,
    releases: Vec<Release>,
    extra: Vec<PreviewOnly>,
    pub removing: Option<usize>,
    previous: Option<(Page, Mode)>,
}

struct PreviewOnly {
    name: String,
    code: String,
    key: String,
    file: PathBuf,
}
struct Release {
    code: String,
    title: String,
    date: String,
    count: usize,
}
#[derive(Debug, Clone, Copy)]
pub enum Command {
    SaveMatch,
    OpenRecords,
    Journals(bool),
    Refresh,
    RecordPage(usize),
    Show(usize),
    Play(usize),
    Remove(Option<usize>),
    Confirm(usize),
    CardPage(usize),
    Release(Option<usize>),
    Gallery(usize),
    Files(bool),
    Locate(usize),
}
const ROWS: usize = 6;

impl Desktop {
    pub fn start_archive(&mut self) {
        let player = self.player().to_owned();
        let decks = std::array::from_fn(|i| {
            if i == 1 && self.mode == Mode::Pair {
                String::new()
            } else {
                self.deck_label(i)
            }
        });
        let Some(session) = &mut self.session else {
            return;
        };
        let names = match self.mode {
            Mode::Pair => std::array::from_fn(|seat| {
                let name = ptcg_pair::nickname(read(&session.frame().view["players"][seat]));
                if name.is_empty() {
                    if seat == 0 {
                        player.clone()
                    } else {
                        "好友".into()
                    }
                } else {
                    name
                }
            }),
            Mode::Human => [player, "Computer".into()],
            Mode::Watch => ["Computer I".into(), "Computer II".into()],
        };
        session.names = names.clone();
        session.decks = decks;
        if self.prefs.autosave(self.mode)
            && let Err(e) = self.save_match()
        {
            self.notice = Some((false, e));
        }
    }
    fn save_match(&mut self) -> Result<(), String> {
        let Some(session) = self.session.as_mut() else {
            return Ok(());
        };
        if session.is_replay() || session.recorded || session.writer.is_some() {
            return Ok(());
        }
        let mut header = archive::Header::new(&self.lib, self.mode, session.names.clone())?;
        header.decks = session.decks.clone();
        session.writer = Some(archive::Writer::create(
            &archive::folder(&self.root),
            &header,
        )?);
        // Save from the first frame, even while reviewing an earlier turn.
        session.save_frames()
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
    fn extra(&self, id: usize) -> Option<&PreviewOnly> {
        self.managers
            .extra
            .get(id.checked_sub(self.lib.c.cards.len())?)
    }
    pub(super) fn gallery_detail(
        &self,
        id: usize,
        win: &Window,
        cx: &mut Cx,
    ) -> (String, gpui::AnyElement, bool) {
        let item = self.extra(id).expect("known gallery entry");
        let height = (f32::from(win.viewport_size().height) - 90.).min(640.) - 164.;
        let title = format!("{}   ·   {}", item.name, item.key);
        let body = col()
            .px_4()
            .pb_4()
            .gap_2()
            .flex_1()
            .items_center()
            .child(tag("仅供预览", skin().gold, skin().raised))
            .child(
                div()
                    .w(px(height * card_face::CARD_RATIO))
                    .h(px(height))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .child(self.art.gallery(item.file.clone()).or(
                        div(),
                        gpui::ObjectFit::Contain,
                        6.,
                    )),
            )
            .child(button(
                cx,
                "定位文件",
                Cmd::Manage(Command::Locate(id)),
                Tone::Dark,
            ));
        (title, body.into_any_element(), true)
    }
    fn card_file(&self, id: usize) -> Option<PathBuf> {
        if let Some(x) = self.extra(id) {
            return Some(x.file.clone());
        }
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
            Gallery(i) => self.modal = Some(Modal::Gallery(i)),
            Release(idx) => {
                self.managers.set = idx
                    .and_then(|n| self.managers.releases.get(n))
                    .map(|r| r.code.clone());
                self.managers.cards_page = 0;
                set_text(&self.card_query, "", win, cx);
            }
            Files(on) => {
                self.managers.files = on;
                self.managers.cards_page = 0;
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
            SaveMatch => {
                self.save_match()?;
                self.managers.journals = false;
                self.refresh_records()?;
                self.notice = Some((true, tr("对战记录已保存。").to_owned()));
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
                self.format_key = replay.header.pool()?;
                self.reload_art(win, cx);
                self.mode = replay.header.mode;
                let mut s = Session::from_recording(replay).with_playback_speed(&self.prefs);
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
    fn pager(
        &self,
        page: usize,
        n: usize,
        per_page: usize,
        change: fn(usize) -> Command,
        cx: &mut Cx,
    ) -> Div {
        let pages = n.div_ceil(per_page).max(1);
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
        let mut options = row()
            .gap_2()
            .flex_shrink_0()
            .child(bold("自动保存", 14., skin().ink));
        for (i, mode) in [Mode::Human, Mode::Watch].into_iter().enumerate() {
            let on = self.prefs.autosave(mode);
            options = options.child(
                option(
                    cx,
                    format!(
                        "{}   {}",
                        mode.label(),
                        if on { tr("已开启") } else { tr("已关闭") }
                    ),
                    Cmd::Set(Setting::Record(i)),
                    on,
                )
                .px(px(9.))
                .h(px(31.)),
            );
        }
        let records = &self.managers.records;
        let page = self.managers.records_page;
        let mut list = scroll("recordings").min_h_0();
        if records.is_empty() {
            list = list.child(
                col()
                    .pt_5()
                    .gap_3()
                    .child(label("暂无对战记录", 14., skin().muted)),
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
                    .when_some(self.session.as_ref().filter(|s| !s.is_replay()), |d, s| {
                        if s.recorded || s.writer.is_some() {
                            d.child(tag("本局已保存", skin().teal, skin().mint))
                        } else {
                            d.child(button(
                                cx,
                                "保存本局",
                                Cmd::Manage(SaveMatch),
                                Tone::Primary,
                            ))
                        }
                    })
                    .child(button(cx, "刷新", Cmd::Manage(Refresh), Tone::Dark))
                    .child(button(
                        cx,
                        "打开目录",
                        Cmd::Manage(OpenRecords),
                        Tone::Selected,
                    )),
            )
            .child(options)
            .child(
                row()
                    .gap_3()
                    .child(label(
                        format!("Player VS Player  ·  {}", tr("始终开启")),
                        12.,
                        skin().teal,
                    ))
                    .when(self.session.is_some(), |d| {
                        d.child(label("更改从下一局生效。", 12., skin().muted))
                    }),
            )
            .child(list)
            .child(self.pager(page, records.len(), ROWS, RecordPage, cx))
    }
    pub(super) fn load_releases(&mut self) {
        let data = fs::read(
            self.root
                .join(format!("data/releases/{}.json", self.lib.region)),
        )
        .ok()
        .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
        .unwrap_or_default();
        let mut sets = std::collections::BTreeMap::new();
        for i in 0..self.lib.c.cards.len() {
            let Some(p) = self.lib.c.printing(i) else {
                continue;
            };
            let release = sets.entry(&p.set_code).or_insert_with(|| {
                let key = if self.lib.region == "en" {
                    p.source_id.split('-').next().unwrap_or(&p.set_code)
                } else {
                    &p.set_code
                };
                let info = &data["sets"][key];
                Release {
                    code: p.set_code.clone(),
                    title: read(&info["name"]).to_owned(),
                    date: p
                        .release_date
                        .clone()
                        .unwrap_or_else(|| read(&info["release_date"]).to_owned()),
                    count: 0,
                }
            });
            release.count += 1;
        }
        // Some promotional prints have artwork, but are outside the current
        // standard pool. Keep them entirely outside the engine's card indices.
        self.managers.extra.clear();
        let region = self.lib.region;
        let known: std::collections::HashSet<_> = (0..self.lib.c.cards.len())
            .filter_map(|i| self.lib.c.printing(i).map(|p| p.official_id.as_str()))
            .collect();
        #[derive(serde::Deserialize)]
        struct Entry {
            set_code: String,
            official_id: String,
        }
        let art = self.root.join("data/art").join(region);
        let hd = self.root.join("mods/card-art/20.0官方卡图").join(region);
        let mut list: Vec<_> = sets.into_values().collect();
        if let Ok(index) = fs::read_to_string(art.join("index.jsonl")) {
            for Entry {
                set_code: code,
                official_id: key,
            } in index
                .lines()
                .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
            {
                if known.contains(key.as_str())
                    || ![&code, &key].into_iter().all(|v| {
                        v.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
                            && !v.starts_with('.')
                    })
                {
                    continue;
                }
                let svg = art.join(&code).join(format!("{key}.svg"));
                let file = ["png", "webp"]
                    .into_iter()
                    .map(|ext| hd.join(&code).join(format!("{key}.{ext}")))
                    .find(|p| p.is_file())
                    .unwrap_or_else(|| svg.clone());
                let name = fs::read_to_string(svg)
                    .ok()
                    .and_then(|s| Some(s.split_once("<title>")?.1.split_once(" · ")?.0.to_owned()))
                    .unwrap_or_else(|| key.clone());
                if let Some(r) = list.iter_mut().find(|r| r.code == code) {
                    r.count += 1
                } else {
                    list.push(Release {
                        code: code.clone(),
                        title: String::new(),
                        date: String::new(),
                        count: 1,
                    })
                }
                self.managers.extra.push(PreviewOnly {
                    name,
                    code,
                    key,
                    file,
                });
            }
        }
        list.sort_by(|a, b| b.date.cmp(&a.date).then(a.code.cmp(&b.code)));
        if !list
            .iter()
            .any(|r| Some(&r.code) == self.managers.set.as_ref())
        {
            self.managers.set = None
        }
        self.managers.releases = list;
    }
    pub fn cards_panel(&self, cx: &mut Cx) -> Div {
        let selected = self.managers.set.as_deref();
        let mut ids = self
            .lib
            .index
            .search(&self.card_query.read(cx).value(), None, None);
        if let Some(code) = selected {
            ids.retain(|&i| self.lib.c.printing(i).is_some_and(|p| p.set_code == code));
            ids.sort_by(|&a, &b| {
                self.lib
                    .c
                    .printing(a)
                    .unwrap()
                    .compare(self.lib.c.printing(b).unwrap())
            });
        }
        let query = self.card_query.read(cx).value().trim().to_lowercase();
        ids.extend(
            self.managers
                .extra
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    selected.is_none_or(|code| p.code == code)
                        && (query.is_empty()
                            || p.key.to_lowercase().contains(&query)
                            || p.name.to_lowercase().contains(&query))
                })
                .map(|(i, _)| i + self.lib.c.cards.len()),
        );
        let mut sets = scroll(format!("releases-{}", self.lib.region))
            .gap_1()
            .child(option(
                cx,
                "全部发行弹",
                Cmd::Manage(Command::Release(None)),
                selected.is_none(),
            ));
        for (i, r) in self.managers.releases.iter().enumerate() {
            let active = selected == Some(&r.code);
            sets = sets.child(
                hit(cx, Cmd::Manage(Command::Release(Some(i))))
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .py_1()
                    .px_2()
                    .bg(rgb(if active { skin().mint } else { skin().panel }))
                    .hover(|d| d.bg(rgb(skin().raised)))
                    .child(
                        row()
                            .child(bold(&r.code, 13., skin().teal).truncate())
                            .child(spacer())
                            .child(label(r.count.to_string(), 12., skin().slate)),
                    )
                    .when(!r.title.is_empty(), |d| {
                        d.child(label(&r.title, 12., skin().ink).truncate())
                    })
                    .child(label(&r.date, 11., skin().muted)),
            );
        }
        let files = self.managers.files;
        let per_page = if files { ROWS } else { 10 };
        let page = self
            .managers
            .cards_page
            .min(ids.len().saturating_sub(1) / per_page);
        let mut list = scroll(format!("print-gallery-{selected:?}-{files}-{page}"))
            .min_h_0()
            .gap_2();
        if ids.is_empty() {
            list = list.child(label("未找到匹配的卡牌", 14., skin().muted));
        }
        let page_ids = &ids[(page * per_page)..ids.len().min((page + 1) * per_page)];
        if !files {
            for group in page_ids.chunks(5) {
                let mut line = row().gap(px(7.)).flex_shrink_0();
                for &id in group {
                    if let Some(item) = self.extra(id) {
                        line = line.child(
                            hit(cx, Cmd::Manage(Command::Gallery(id)))
                                .flex()
                                .flex_col()
                                .gap_1()
                                .w(px(84.))
                                .child(div().w(px(84.)).h(px(117.)).child(
                                    self.art.gallery(item.file.clone()).or(
                                        div(),
                                        gpui::ObjectFit::Contain,
                                        5.,
                                    ),
                                ))
                                .child(label(&item.key, 11., skin().gold).truncate()),
                        );
                        continue;
                    }
                    line = line.child(
                        hit(cx, Cmd::Detail(id))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .items_center()
                            .w(px(84.))
                            .card_tip(id, cx)
                            .hover(|d| d.opacity(0.8))
                            .child(self.face(id).held(84.).shadow_md())
                            .child(
                                label(self.lib.index.printing(id), 11., skin().slate)
                                    .max_w(px(84.))
                                    .truncate(),
                            ),
                    );
                }
                list = list.child(line);
            }
        }
        for &i in page_ids.iter().filter(|_| files) {
            if let Some(item) = self.extra(i) {
                list = list.child(
                    row()
                        .gap_2()
                        .h(px(61.))
                        .flex_shrink_0()
                        .child(
                            bold(format!("{} · {}", item.key, item.name), 13., skin().ink)
                                .truncate()
                                .flex_1(),
                        )
                        .child(button(
                            cx,
                            "仅供预览",
                            Cmd::Manage(Command::Gallery(i)),
                            Tone::Selected,
                        ))
                        .child(button(
                            cx,
                            "定位文件",
                            Cmd::Manage(Command::Locate(i)),
                            Tone::Dark,
                        )),
                );
                continue;
            }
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
                    .child(option(
                        cx,
                        "卡牌预览",
                        Cmd::Manage(Command::Files(false)),
                        !files,
                    ))
                    .child(option(
                        cx,
                        "文件列表",
                        Cmd::Manage(Command::Files(true)),
                        files,
                    ))
                    .child(div().flex_1().min_w_0().child(input(&self.card_query)))
                    .child(button(
                        cx,
                        "打开目录",
                        Cmd::OpenArtDir(ArtTab::Faces),
                        Tone::Dark,
                    )),
            )
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(col().w(px(163.)).h_full().flex_shrink_0().child(sets))
                    .child(
                        col()
                            .h_full()
                            .min_h_0()
                            .flex_1()
                            .gap_2()
                            .when_some(
                                self.managers
                                    .releases
                                    .iter()
                                    .find(|r| Some(r.code.as_str()) == selected),
                                |d, r| {
                                    d.child(
                                        bold(
                                            format!("{}  ·  {}", r.code, r.title),
                                            14.,
                                            skin().ink,
                                        )
                                        .truncate(),
                                    )
                                },
                            )
                            .child(list)
                            .child(self.pager(page, ids.len(), per_page, Command::CardPage, cx)),
                    ),
            )
    }
}
