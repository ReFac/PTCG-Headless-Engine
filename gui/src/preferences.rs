//! Per-user presentation, recording preferences and local computer selections.
use super::*;
use gpui::{Div, div};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Prefs {
    pub nickname: String,
    pub record: [bool; 2],
    // Per format: solo opponent, spectator I, spectator II. Store names, never paths.
    pub strategies: [[String; 3]; 2],
    pub fps: u16,
    // Store the interval, so adding a rate cannot shift an existing choice.
    pub playback_ms: u64,
    pub stats: bool,
    pub texture: u32,
    pub resolution: usize,
    pub english: bool,
    pub coin_skin: u8,
    pub die_skin: u8,
    pub mute: bool,
    pub music: String,
    pub music_level: u8,
    pub volume: [u8; 4],
    pub motion: bool,
    pub cheats: bool,
    pub perspective: Option<usize>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            nickname: String::new(),
            record: [false, false],
            strategies: [
                ["v27", "v27", "v27"].map(String::from),
                ["greedy"; 3].map(String::from),
            ],
            fps: 60,
            playback_ms: 900,
            stats: false,
            resolution: 1,
            texture: 0,
            english: false,
            coin_skin: 0,
            die_skin: 0,
            mute: false,
            music: "Glass Harbor.ogg".into(),
            music_level: 30,
            volume: [60, 85, 80, 55],
            motion: true,
            cheats: false,
            perspective: None,
        }
    }
}
impl Prefs {
    pub fn autosave(&self, mode: Mode) -> bool {
        match mode {
            Mode::Human => self.record[0],
            Mode::Watch => self.record[1],
            Mode::Pair => true,
        }
    }
    fn path(root: &Path) -> PathBuf {
        cardlab::library::user_root(root).join("mods/desktop.json")
    }
    pub fn load(root: &Path) -> Self {
        let mut p: Self = fs::read(Self::path(root))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        p.perspective = p.perspective.filter(|&n| n < 2);
        if ![0, 30, 60, 90, 120].contains(&p.fps) {
            p.fps = 60;
        }
        if p.resolution >= SIZES.len() {
            p.resolution = 1;
        }
        if ![0, 256, 512].contains(&p.texture) {
            p.texture = 0;
        }
        let defaults = Self::default();
        for (format, slots) in p.strategies.iter_mut().enumerate() {
            for (seat, key) in slots.iter_mut().enumerate() {
                if !key.starts_with("file:")
                    && key != "greedy"
                    && !(format == 0 && key.as_str() == "v27")
                {
                    *key = defaults.strategies[format][seat].clone();
                }
            }
        }
        p.coin_skin = p.coin_skin.min(table::toss::COIN_SKINS.len() as u8 - 1);
        p.die_skin = p.die_skin.min(table::toss::DIE_SKINS.len() as u8 - 1);
        p.music_level = p.music_level.min(100);
        p.nickname = ptcg_pair::nickname(&p.nickname);
        p.volume = p.volume.map(|v| v.min(100));
        p
    }
    pub fn save(&self, root: &Path) -> Result<(), String> {
        let path = Self::path(root);
        fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| fs::write(path, serde_json::to_vec_pretty(self)?))
            .map_err(|e| format!("{} · {e}", tr("无法保存设置")))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Setting {
    Tab(Section),
    SaveName,
    Record(usize),
    Resolution(usize),
    Texture(u32),
    Fps(u16),
    Stats,
    Fullscreen,
    English(bool),
    CoinSkin(u8),
    DieSkin(u8),
    Mute,
    Song(Option<usize>),
    MusicLevel(u8),
    MusicDir,
    Level(usize, u8),
    Test,
    Perspective(Option<usize>),
}
impl Desktop {
    pub fn change_setting(
        &mut self,
        setting: Setting,
        win: &mut Window,
        cx: &mut Cx,
    ) -> Result<(), String> {
        let p = &mut self.prefs;
        match setting {
            Setting::Tab(tab) => return self.go_settings(tab, win, cx),
            Setting::SaveName => {
                let raw = self.nickname.read(cx).value();
                let name = ptcg_pair::nickname(&raw);
                if !raw.trim().is_empty() && name.is_empty() {
                    return Err(tr("当前仅支持字母、数字、汉字、空格和常见分隔符。").into());
                }
                p.nickname = name.clone();
                set_text(&self.nickname, name, win, cx);
                self.notice = Some((true, tr("昵称已保存").into()));
            }
            Setting::Record(i) => p.record[i] = !p.record[i],
            Setting::Stats => p.stats = !p.stats,
            Setting::Fps(n) => p.fps = n,
            Setting::Fullscreen => {
                win.toggle_fullscreen();
                return Ok(());
            }
            Setting::Resolution(i) => {
                if win.is_fullscreen() {
                    return Err(tr("退出全屏后可以调整窗口大小。").into());
                }
                p.resolution = i;
                win.resize(window_size(
                    i,
                    win.display(cx).map(|d| d.visible_bounds().size),
                ));
            }
            Setting::Texture(n) => {
                self.art.texture = n;
                p.texture = n;
                self.art.sweep(true, win, cx);
            }
            Setting::English(en) => {
                p.english = en;
                i18n::set(en);
                win.set_window_title(tr("PTCG-headless"));
                for (field, text) in [
                    (&self.nickname, "输入昵称，最多 16 字"),
                    (&self.card_query, "搜索卡名、编号、招式或效果"),
                    (&self.pair_code, "输入 6 位 PIN"),
                    (&self.pair_address, "房主 IP:端口"),
                    (&self.pair_link, "粘贴或输入 ptcg://join?... 直达链接"),
                    (&self.query, "搜索卡名、编号、招式或效果"),
                    (&self.filter, "搜索卡组名称"),
                    (&self.picker_filter, "搜索卡组名称"),
                    (&self.name, "给卡组命名"),
                    (&self.seed, "随机"),
                ] {
                    field.update(cx, |v, cx| v.set_placeholder(tr(text), win, cx));
                }
            }
            Setting::CoinSkin(i) => p.coin_skin = i.min(table::toss::COIN_SKINS.len() as u8 - 1),
            Setting::DieSkin(i) => p.die_skin = i.min(table::toss::DIE_SKINS.len() as u8 - 1),
            Setting::MusicDir => {
                let dir = music::directory(&self.root);
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                cx.open_with_system(&dir);
                return Ok(());
            }
            Setting::Song(idx) => {
                p.music = idx
                    .and_then(|i| self.songs.get(i))
                    .cloned()
                    .unwrap_or_default();
                self.audio.select_music(p);
            }
            Setting::MusicLevel(n) => {
                p.music_level = n.min(100);
                self.audio.levels(p);
            }
            Setting::Mute => {
                p.mute = !p.mute;
                self.audio = Audio::open(p);
                self.audio.play(Sound::Tap);
            }
            Setting::Level(i, value) => {
                p.volume[i] = value.min(100);
                self.audio.levels(p);
                self.audio
                    .play([Sound::Energy, Sound::Draw, Sound::Hit, Sound::Tap][i]);
            }
            Setting::Test => {
                if !self.audio.available() {
                    self.audio = Audio::open(p);
                }
                self.audio.stop();
                self.audio.play(Sound::Draw);
                self.audio.after(Sound::Energy, 205);
                self.audio.after(Sound::Strike, 625);
                self.audio.after(Sound::Hit, 805);
                self.audio.after(Sound::Prize, 1140);
                return Ok(());
            }
            Setting::Perspective(seat) => {
                if self.mode != Mode::Watch || seat.is_some_and(|n| n > 1) {
                    return Ok(());
                }
                p.perspective = seat;
                if let Some(s) = self.session.as_mut() {
                    s.set_viewer(seat);
                }
            }
        }
        p.save(&self.root)
    }
    pub fn skin_pickers(&self, cx: &mut Cx) -> Div {
        let mut coins = row().gap_2().flex_wrap();
        for (idx, (name, ..)) in table::toss::COIN_SKINS.iter().enumerate() {
            let on = usize::from(self.prefs.coin_skin) == idx;
            coins = coins.child(
                hit(cx, Cmd::Set(Setting::CoinSkin(idx as u8)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .p_2()
                    .w(px(92.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if on { skin().teal } else { skin().edge }))
                    .bg(rgb(if on { skin().mint } else { skin().raised }))
                    .hover(|d| d.opacity(0.86))
                    .child(table::toss::piece_styled(
                        true,
                        false,
                        0,
                        0,
                        1.,
                        46.,
                        idx as u8,
                    ))
                    .child(label(
                        *name,
                        11.,
                        if on { skin().teal } else { skin().slate },
                    )),
            );
        }
        let mut dice = row().gap_2().flex_wrap();
        for (idx, (name, ..)) in table::toss::DIE_SKINS.iter().enumerate() {
            let on = usize::from(self.prefs.die_skin) == idx;
            dice = dice.child(
                hit(cx, Cmd::Set(Setting::DieSkin(idx as u8)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .p_2()
                    .w(px(92.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if on { skin().teal } else { skin().edge }))
                    .bg(rgb(if on { skin().mint } else { skin().raised }))
                    .hover(|d| d.opacity(0.86))
                    .child(table::toss::piece_styled(
                        true,
                        true,
                        0,
                        0,
                        1.,
                        46.,
                        idx as u8,
                    ))
                    .child(label(
                        *name,
                        11.,
                        if on { skin().teal } else { skin().slate },
                    )),
            );
        }
        col()
            .gap_2()
            .child(bold("硬币皮肤", 14., skin().ink))
            .child(coins)
            .child(bold("骰子皮肤", 14., skin().ink))
            .child(dice)
    }
    fn general(&self, cx: &mut Cx) -> Div {
        let p = &self.prefs;
        let mut list = col().px_5().pb_5().gap_3();
        list = list
            .child(
                row()
                    .gap_2()
                    .child(bold("界面语言", 14., skin().ink))
                    .child(spacer())
                    .child(option(
                        cx,
                        "CN",
                        Cmd::Set(Setting::English(false)),
                        !p.english,
                    ))
                    .child(option(
                        cx,
                        "English",
                        Cmd::Set(Setting::English(true)),
                        p.english,
                    )),
            )
            .child(label(
                "界面语言与卡牌环境独立，可随时切换。",
                12.,
                skin().muted,
            ))
            .child(self.skin_pickers(cx))
            .child(
                row()
                    .child(bold("对战动效", 14., skin().ink))
                    .child(spacer())
                    .child(
                        option(
                            cx,
                            if self.motion_enabled { "已开启" } else { "已关闭" },
                            Cmd::ToggleMotion,
                            self.motion_enabled,
                        )
                        .h(px(30.)),
                    ),
            )
            .child(label(
                "关闭后跳过开启动画与对战飞行特效。",
                12.,
                skin().muted,
            ))
            .child(
                row()
                    .child(bold("开发者控制台", 14., skin().ink))
                    .child(spacer())
                    .child(
                        button(cx, "打开控制台", Cmd::ConsoleToggle, Tone::Dark)
                            .h(px(30.)),
                    ),
            )
            .child(label(
                "也可随时按键盘 ` 或 F12 开关控制台。",
                12.,
                skin().muted,
            ))
            .child(
                row()
                    .child(bold("单机作弊与调试", 14., skin().ink))
                    .child(spacer())
                    .child(
                        option(
                            cx,
                            if self.prefs.cheats { "已开启" } else { "已关闭" },
                            Cmd::ToggleCheats,
                            self.prefs.cheats,
                        )
                        .h(px(30.)),
                    ),
            )
            .child(label(
                "允许在单机模式下使用反悔、透视对手卡牌、摸牌、满血等；多人联机下强制禁用。",
                12.,
                skin().muted,
            ))
            .child(div().w_full().h(px(1.)).bg(rgb(skin().edge)))
            .child(bold("档案昵称", 14., skin().ink))
            .child(
                row()
                    .gap_2()
                    .child(div().flex_1().child(input(&self.nickname)))
                    .child(button(
                        cx,
                        "保存昵称",
                        Cmd::Set(Setting::SaveName),
                        Tone::Selected,
                    )),
            )
            .child(label(
                "最多 16 字，创建或加入对局时自动保存。",
                12.,
                skin().muted,
            ))
            .child(div().w_full().h(px(1.)).bg(rgb(skin().edge)));
        list.child(self.save_options(cx))
    }

    pub(super) fn save_options(&self, cx: &mut Cx) -> Div {
        let mut list = col().gap_2().child(
            row()
                .gap_2()
                .child(bold("自动保存对战记录", 14., skin().ink))
                .when(self.session.is_some(), |r| {
                    r.child(label("更改从下一局生效。", 12., skin().muted))
                }),
        );
        for (i, mode) in [Mode::Human, Mode::Watch, Mode::Pair]
            .into_iter()
            .enumerate()
        {
            let on = self.prefs.record.get(i).copied().unwrap_or(true);
            list = list.child(
                row()
                    .gap_2()
                    .child(label(mode.label(), 14., skin().slate))
                    .child(spacer())
                    .when(i == 2, |r| {
                        r.child(tag("始终开启", skin().teal, skin().mint))
                    })
                    .when(i != 2, |r| {
                        r.child(
                            option(
                                cx,
                                if on { "已开启" } else { "已关闭" },
                                Cmd::Set(Setting::Record(i)),
                                on,
                            )
                            .h(px(30.)),
                        )
                    }),
            );
        }
        list
    }

    fn sound_settings(&self, cx: &mut Cx) -> Div {
        let p = &self.prefs;
        let mut list = col().px_5().pb_5().gap_4().child(
            row()
                .gap_2()
                .child(bold("音效", 16., skin().ink))
                .child(spacer())
                .child(button(
                    cx,
                    if p.mute { "取消静音" } else { "静音" },
                    Cmd::Set(Setting::Mute),
                    if p.mute { Tone::Red } else { Tone::Plain },
                ))
                .when(!p.mute, |d| {
                    d.child(button(cx, "试听", Cmd::Set(Setting::Test), Tone::Selected))
                }),
        );
        for (i, title) in ["总音量", "卡牌", "战斗与效果", "界面与判定"]
            .into_iter()
            .enumerate()
        {
            let value = p.volume[i];
            let mut rail = row().flex_1().h(px(30.));
            for j in 0..=20 {
                let col = if j == 0 {
                    skin().muted
                } else if j * 5 > value || p.mute {
                    skin().edge
                } else {
                    skin().teal
                };
                rail = rail.child(
                    hit(cx, Cmd::Set(Setting::Level(i, j * 5)))
                        .flex()
                        .items_center()
                        .h_full()
                        .flex_1()
                        .px(px(1.))
                        .group("level")
                        .child(
                            div()
                                .w_full()
                                .rounded(px(2.))
                                .h(px(if j * 5 == value { 20. } else { 11. }))
                                .bg(rgb(col))
                                .group_hover("level", |d| d.bg(rgb(skin().gold)).h(px(20.))),
                        ),
                );
            }
            list = list.child(
                row()
                    .gap_2()
                    .child(label(title, 13., skin().slate).w(px(118.)))
                    .child(rail)
                    .child(
                        bold(format!("{value}%"), 13., skin().ink)
                            .w(px(46.))
                            .text_right(),
                    ),
            );
        }
        list.when(!p.mute && !self.audio.available(), |d| {
            d.child(label(
                "未连接音频输出，连接后点试听重试。",
                12.,
                skin().gold,
            ))
        })
    }

    fn disclaimer_panel(&self) -> Div {
        let items = [
            (
                "非官方同人项目",
                "PTCG-headless 仅供个人学习、规则研究、离线对战与 AI 测试使用，与 Nintendo、Creatures、GAME FREAK、The Pokémon Company 及其关联公司无任何隶属、授权或赞助关系。",
            ),
            (
                "知识产权声明",
                "Pokémon / 宝可梦相关名称、标志、规则文本及卡图版权归原权利人所有。请支持官方正版实体卡牌与官方数字客户端。",
            ),
            (
                "本地资源与预览环境",
                "「CN 20.0」为非官方预览快照；简中尚未正式发售的 312 张 BS20 预览卡暂借用官方英文高清卡图，并附程序生成的简中 SVG 备用卡面。用户自行导入的卡图、音乐、主题、卡背与模型权重均由用户自行负责。",
            ),
            (
                "无担保与网络提示",
                "本软件按“现状”提供，不作任何明示或默示担保。双人联机（含 IPv4 / IPv6 与 ptcg:// 直达链接）仅用于受信任网络中的好友直连，请勿向陌生人泄露配对码或链接。",
            ),
        ];
        let mut body = col().flex_1().px_5().pb_5().gap_3();
        body = body.child(bold("免责声明", 18., skin().ink));
        let mut list = scroll("disclaimer-list").flex_1().gap_3();
        for (heading, text) in items {
            list = list.child(
                col()
                    .flex_shrink_0()
                    .p_3()
                    .gap_1()
                    .rounded(px(8.))
                    .bg(rgb(skin().raised))
                    .child(bold(heading, 14., skin().teal))
                    .child(label(text, 13., skin().slate).whitespace_normal()),
            );
        }
        body.child(list)
    }
}

// GPUI is demand-driven. Pace only our own animation requests. Dialog input,
// network delivery and policy timers must not be throttled with the scene.
#[derive(Default)]
pub struct Meter {
    pub fps: u32,
    n: u32,
    start: Option<std::time::Instant>,
}
impl Meter {
    pub fn sample(&mut self) {
        let start = self.start.get_or_insert_with(std::time::Instant::now);
        self.n += 1;
        let t = start.elapsed().as_secs_f32();
        if t >= 0.75 {
            self.fps = (self.n as f32 / t).round() as u32;
            self.start = Some(std::time::Instant::now());
            self.n = 0;
        }
    }
}
#[derive(Default)]
pub struct FramePacer {
    pending: std::cell::Cell<bool>,
}
impl FramePacer {
    pub fn request(&self, fps: u16, win: &Window, cx: &mut Cx) {
        if fps == 0 {
            win.request_animation_frame();
            return;
        }
        if self.pending.replace(true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_micros(1_000_000 / fps as u64))
                .await;
            let _ = this.update(cx, |app, cx| {
                app.frame_pacer.pending.set(false);
                cx.notify();
            });
        })
        .detach();
    }
}

const SIZES: [(u16, u16); 5] = [
    (1080, 680),
    (1280, 820),
    (1440, 900),
    (1600, 900),
    (1920, 1080),
];
pub fn window_size(
    index: usize,
    screen: Option<gpui::Size<gpui::Pixels>>,
) -> gpui::Size<gpui::Pixels> {
    let (w, h) = SIZES.get(index).copied().unwrap_or(SIZES[1]);
    let wanted = size(px(w as f32), px(h as f32));
    screen.map_or(wanted, |area| {
        size(
            wanted.width.min(area.width),
            wanted.height.min((area.height - px(40.)).max(px(680.))),
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    General,
    Video,
    Audio,
    Music,
    Weights,
    Mods(ArtTab),
    Records,
    Cards,
    Disclaimer,
}

impl Desktop {
    pub(super) fn go_settings(
        &mut self,
        tab: Section,
        win: &mut Window,
        cx: &mut Cx,
    ) -> Result<(), String> {
        self.stop_timer();
        win.blur(cx);
        self.managers.removing = None;
        self.section = tab;
        self.modal = Some(Modal::Preferences);
        if tab == Section::Weights {
            self.weights.refresh(&self.root)?;
        }
        if tab == Section::Cards {
            self.load_releases();
        }
        if tab == Section::Music {
            self.songs = music::tracks(&self.root).into_keys().collect();
        }
        if tab == Section::Records {
            self.refresh_records()?;
        }
        Ok(())
    }
    fn graphics(&self, win: &Window, cx: &mut Cx) -> Div {
        let p = &self.prefs;
        let mut rates = row().gap_2();
        for hz in [30, 60, 90, 120, 0] {
            let name = if hz == 0 {
                tr("跟随屏幕").to_string()
            } else {
                format!("{hz} FPS")
            };
            rates = rates.child(option(cx, name, Cmd::Set(Setting::Fps(hz)), p.fps == hz));
        }
        let mut sizes = col().gap_2();
        for (block, chunk) in SIZES.chunks(3).enumerate() {
            let mut line = row().gap_2();
            for (i, (w, h)) in chunk.iter().enumerate() {
                let idx = block * 3 + i;
                line = line.child(
                    option(
                        cx,
                        format!("{w} × {h}"),
                        Cmd::Set(Setting::Resolution(idx)),
                        p.resolution == idx,
                    )
                    .w(px(146.)),
                );
            }
            sizes = sizes.child(line);
        }
        let mut textures = row().gap_2();
        for (n, label) in [
            (256, "节省 · 256 px"),
            (512, "标准 · 512 px"),
            (0, "高清 · 原图"),
        ] {
            textures = textures.child(option(
                cx,
                label,
                Cmd::Set(Setting::Texture(n)),
                p.texture == n,
            ));
        }
        let area = win.viewport_size();
        col()
            .px_5()
            .gap_3()
            .child(
                row()
                    .gap_3()
                    .child(bold("窗口分辨率", 15., skin().ink))
                    .child(tag(
                        format!(
                            "{} × {}",
                            f32::from(area.width).round(),
                            f32::from(area.height).round()
                        ),
                        skin().teal,
                        skin().mint,
                    ))
                    .child(spacer())
                    .child(button(
                        cx,
                        if win.is_fullscreen() {
                            "退出全屏"
                        } else {
                            "全屏"
                        },
                        Cmd::Set(Setting::Fullscreen),
                        Tone::Dark,
                    )),
            )
            .child(sizes)
            .child(label(
                "按系统逻辑像素调整，窗口大小受屏幕可用空间限制。",
                12.,
                skin().muted,
            ))
            .child(div().h(px(1.)).bg(rgb(skin().edge)))
            .child(
                row()
                    .child(bold("动画帧率上限", 15., skin().ink))
                    .child(spacer())
                    .child(option(
                        cx,
                        if p.stats {
                            "实时帧率和延迟 · 开"
                        } else {
                            "实时帧率和延迟 · 关"
                        },
                        Cmd::Set(Setting::Stats),
                        p.stats,
                    )),
            )
            .child(rates)
            .child(label(
                "只影响对战动画，不改变出牌速度或对局结果。",
                12.,
                skin().muted,
            ))
            .child(div().h(px(1.)).bg(rgb(skin().edge)))
            .child(bold("卡面材质质量", 15., skin().ink))
            .child(textures)
            .child(label(
                "调整实卡贴图的显示精度，保留本地原图。",
                12.,
                skin().muted,
            ))
    }

    pub fn preferences(&self, win: &Window, cx: &mut Cx) -> Div {
        let mut menu = col()
            .w(px(172.))
            .flex_shrink_0()
            .h_full()
            .px_3()
            .gap_2()
            .border_r_1()
            .border_color(rgb(skin().edge));
        for (to, title) in [
            (Section::General, "通用"),
            (Section::Video, "画面"),
            (Section::Audio, "音效"),
            (Section::Music, "BGM"),
            (Section::Weights, "权重管理"),
            (Section::Mods(ArtTab::Faces), "Mod 管理器"),
            (Section::Records, "对战记录"),
            (Section::Cards, "卡牌管理器"),
            (Section::Disclaimer, "免责声明"),
        ] {
            let on = to == self.section
                || matches!((self.section, to), (Section::Mods(_), Section::Mods(_)));
            menu = menu.child(
                hit(cx, Cmd::Set(Setting::Tab(to)))
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded(px(8.))
                    .h(px(38.))
                    .px_3()
                    .when(on, |d| d.bg(rgb(skin().mint)))
                    .hover(|d| d.bg(rgb(skin().raised)))
                    .child(div().h(px(16.)).w(px(3.)).rounded_full().bg(rgb(if on {
                        skin().teal
                    } else {
                        skin().edge
                    })))
                    .child(bold(
                        title,
                        14.,
                        if on { skin().teal } else { skin().slate },
                    )),
            );
        }
        menu = menu.child(spacer()).child(
            label(format!("v{}", env!("CARGO_PKG_VERSION")), 12., skin().muted)
                .px_3()
                .pb_4(),
        );
        let body = match self.section {
            Section::General => self.general(cx),
            Section::Video => self.graphics(win, cx),
            Section::Audio => self.sound_settings(cx),
            Section::Music => self.music_panel(cx),
            Section::Weights => self.weights_panel(cx),
            Section::Mods(tab) => self.art_picker(tab, cx),
            Section::Records => self.records_panel(cx),
            Section::Cards => self.cards_panel(cx),
            Section::Disclaimer => self.disclaimer_panel(),
        };
        row().flex_1().min_h_0().items_start().child(menu).child(
            col()
                .h_full()
                .flex_1()
                .min_w_0()
                .when_some(self.notice.as_ref(), |d, (ok, msg)| {
                    d.child(
                        label(
                            i18n::event(msg),
                            12.,
                            if *ok { skin().teal } else { skin().danger },
                        )
                        .truncate()
                        .px_5()
                        .pb_1(),
                    )
                })
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn earlier_preferences_keep_defaults_and_bound_resources() {
        let root = std::env::temp_dir().join(format!("ptcg-pref-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::write(
            Prefs::path(&root),
            br#"{"english":true,"fps":1,"texture":313,"resolution":999,"volume":[60,85,80,55]}"#,
        )
        .unwrap();
        let mut prefs = Prefs::load(&root);
        assert_eq!(
            prefs,
            Prefs {
                english: true,
                ..Default::default()
            }
        );
        assert!(!prefs.autosave(Mode::Human) && !prefs.autosave(Mode::Watch));
        assert!(prefs.autosave(Mode::Pair));
        prefs.record = [true, false];
        assert!(prefs.autosave(Mode::Human) && !prefs.autosave(Mode::Watch));
        prefs.fps = 120;
        prefs.playback_ms = 90;
        prefs.texture = 256;
        prefs.nickname = "星星".into();
        prefs.save(&root).unwrap();
        assert_eq!(prefs, Prefs::load(&root));
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(
            window_size(4, Some(size(px(1440.), px(900.)))),
            size(px(1440.), px(860.))
        );
    }
}
