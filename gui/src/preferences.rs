//! Per-user presentation settings. Nothing here changes deck legality or policy inputs.
use super::*;
use gpui::{Div, div};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Prefs {
    pub english: bool,
    pub dice: bool,
    pub mute: bool,
    pub volume: [u8; 4],
    pub motion: bool,
    pub perspective: Option<usize>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            english: false,
            dice: false,
            mute: false,
            volume: [60, 85, 80, 55],
            motion: true,
            perspective: None,
        }
    }
}
impl Prefs {
    fn path(root: &Path) -> PathBuf {
        cardlab::library::user_root(root).join("mods/desktop.json")
    }
    pub fn load(root: &Path) -> Self {
        let mut p: Self = fs::read(Self::path(root))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        p.perspective = p.perspective.filter(|&n| n < 2);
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
    English(bool),
    Dice(bool),
    Mute,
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
            Setting::English(en) => {
                p.english = en;
                i18n::set(en);
                win.set_window_title(tr("PTCG  ·  对战室"));
                for (field, text) in [
                    (&self.pair_code, "粘贴好友的配对码"),
                    (&self.query, "搜索卡名、编号、招式或效果"),
                    (&self.filter, "搜索卡组名称"),
                    (&self.picker_filter, "搜索卡组名称"),
                    (&self.name, "给卡组命名"),
                    (&self.seed, "随机"),
                ] {
                    field.update(cx, |v, cx| v.set_placeholder(tr(text), win, cx));
                }
            }
            Setting::Dice(die) => p.dice = die,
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
    pub fn roll_choice(&self, cx: &mut Cx) -> Div {
        row()
            .gap_2()
            .child(bold("判定方式", 14., skin().ink))
            .child(spacer())
            .child(option(
                cx,
                "硬币",
                Cmd::Set(Setting::Dice(false)),
                !self.prefs.dice,
            ))
            .child(option(
                cx,
                "骰子",
                Cmd::Set(Setting::Dice(true)),
                self.prefs.dice,
            ))
    }
    pub fn preferences(&self, cx: &mut Cx) -> Div {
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
                        "简体中文",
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
            .child(self.roll_choice(cx))
            .child(
                row()
                    .child(bold("对战动效", 14., skin().ink))
                    .child(spacer())
                    .child(
                        button(
                            cx,
                            if self.motion_enabled {
                                "动效开"
                            } else {
                                "动效关"
                            },
                            Cmd::ToggleMotion,
                            Tone::Selected,
                        )
                        .h(px(30.)),
                    ),
            )
            .child(div().w_full().h(px(1.)).bg(rgb(skin().edge)))
            .child(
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
}
