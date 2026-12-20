//! In-app developer & quick-action console with single-player-only cheat controls.
//! Toggle with `` ` ``, `F12`, or Settings. All cheats are strictly blocked in multiplayer.
use super::*;
use gpui::{ClipboardItem, Div, div, rgba};
use std::collections::VecDeque;

const MAX_LINES: usize = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LogKind {
    Info,
    Ok,
    Warn,
    Err,
    Cmd,
}

#[derive(Clone, Debug)]
struct Entry {
    kind: LogKind,
    text: String,
}

pub(super) struct Console {
    pub(super) open: bool,
    lines: VecDeque<Entry>,
    pub(super) input: Entity<InputState>,
    history: Vec<String>,
    cursor: Option<usize>,
}

impl Console {
    pub(super) fn new(win: &mut Window, cx: &mut Cx) -> Self {
        let input = cx.new(|cx| {
            InputState::new(win, cx)
                .placeholder(tr("输入控制台命令，如 help / status / cheat on / undo / opp"))
        });
        cx.subscribe_in(&input, win, |app, _, e: &InputEvent, win, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) && app.console.open {
                app.run_console_input(win, cx);
            }
        })
        .detach();
        let mut lines = VecDeque::new();
        lines.push_back(Entry {
            kind: LogKind::Info,
            text: format!(
                "PTCG-headless v{} 控制台就绪。输入 help 查看全部命令，按 ` 或 F12 开关。",
                env!("CARGO_PKG_VERSION")
            ),
        });
        Self {
            open: false,
            lines,
            input,
            history: Vec::new(),
            cursor: None,
        }
    }

    pub(super) fn log(&mut self, kind: LogKind, text: impl Into<String>) {
        if self.lines.len() >= MAX_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(Entry {
            kind,
            text: text.into(),
        });
    }

    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub(super) fn clear(&mut self) {
        self.lines.clear();
    }
}

impl Desktop {
    pub(super) fn is_multiplayer_locked(&self) -> bool {
        self.mode == Mode::Pair
            || self.connection.is_some()
            || self.session.as_ref().is_some_and(Session::is_paired)
    }

    pub(super) fn require_cheat_ready(&self) -> Result<(), String> {
        if self.is_multiplayer_locked() {
            return Err("多人联机或回放模式下已强制禁用作弊功能".into());
        }
        if !self.prefs.cheats {
            return Err("请先开启「单机作弊与调试」（输入 cheat on 或前往 设置 → 通用）".into());
        }
        Ok(())
    }

    pub(super) fn log_console(&mut self, kind: LogKind, text: impl Into<String>) {
        self.console.log(kind, text);
    }

    pub(super) fn run_console_input(&mut self, win: &mut Window, cx: &mut Cx) {
        let raw = self.console.input.read(cx).value().trim().to_owned();
        set_text(&self.console.input, "", win, cx);
        if raw.is_empty() {
            return;
        }
        self.console.history.push(raw.clone());
        self.console.cursor = None;
        self.console.log(LogKind::Cmd, format!("> {raw}"));
        if let Err(e) = self.exec_console(&raw, win, cx) {
            self.console.log(LogKind::Err, format!("错误：{e}"));
        }
        cx.notify();
    }

    pub(super) fn history_step(&mut self, older: bool, win: &mut Window, cx: &mut Cx) {
        if self.console.history.is_empty() {
            return;
        }
        let len = self.console.history.len();
        let next = match (self.console.cursor, older) {
            (None, true) => Some(len - 1),
            (Some(0), true) => Some(0),
            (Some(i), true) => Some(i - 1),
            (Some(i), false) if i + 1 < len => Some(i + 1),
            (Some(_), false) | (None, false) => None,
        };
        self.console.cursor = next;
        let text = next
            .map(|i| self.console.history[i].clone())
            .unwrap_or_default();
        set_text(&self.console.input, text, win, cx);
    }

    pub(super) fn cheat_show_cards(&mut self, title: String, ids: Vec<usize>) {
        let names: Vec<String> = ids
            .iter()
            .filter_map(|&id| self.lib.c.cards.get(id).map(|c| c.name.clone()))
            .collect();
        self.console.log(
            LogKind::Ok,
            format!(
                "{title} ({} 张)：{}",
                names.len(),
                if names.is_empty() {
                    "无".into()
                } else {
                    names.join("、")
                }
            ),
        );
        self.modal = Some(Modal::Cards(title, vec![(String::new(), ids)]));
        self.stop_timer();
    }

    pub(super) fn cheat_action(&mut self, cmd: Cmd, cx: &mut Cx) -> Result<(), String> {
        let _ = cx;
        self.require_cheat_ready()?;
        match cmd {
            Cmd::CheatUndo => {
                let s = self.session.as_mut().ok_or("当前不在对局中")?;
                let undone = s.cheat_undo(None)?;
                self.overlay_dismissed_frame = None;
                self.notice = Some((
                    true,
                    ui_format!("已反悔 {undone} 步", "Rewound {undone} step(s)"),
                ));
            }
            Cmd::CheatPeekHand => {
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_hand(1)?;
                self.cheat_show_cards("透视 · 对手手牌".into(), ids);
            }
            Cmd::CheatPeekPrizes => {
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_prizes(1)?;
                self.cheat_show_cards("透视 · 对手奖赏卡".into(), ids);
            }
            Cmd::CheatPeekTop => {
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_top(1, 5)?;
                self.cheat_show_cards("透视 · 对手牌库顶 5 张".into(), ids);
            }
            Cmd::CheatDraw => {
                let n = self
                    .session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_draw(0, 1)?;
                self.notice = Some((
                    true,
                    ui_format!("调试：已摸 {n} 张牌", "Debug: drew {n} card(s)"),
                ));
            }
            Cmd::CheatHeal => {
                let n = self
                    .session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_heal(0)?;
                self.notice = Some((
                    true,
                    ui_format!(
                        "调试：已治疗我方 {n} 只宝可梦",
                        "Debug: healed {n} Pokémon"
                    ),
                ));
            }
            Cmd::CheatWin => {
                self.session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_force_win(0)?;
                self.notice = Some((true, "调试：已判定我方获胜".into()));
            }
            _ => {}
        }
        Ok(())
    }

    fn export_deck_text(&self, deck: &Deck) -> String {
        let mut lines = Vec::new();
        for g in self.lib.index.groups(deck, Arrangement::Category) {
            let total: usize = g.cards.iter().map(|(_, n)| *n).sum();
            let head = match g.name {
                "宝可梦" => "Pokémon",
                "训练家" => "Trainer",
                "能量" => "Energy",
                other => other,
            };
            lines.push(format!("{head}: {total}"));
            for (i, n) in g.cards {
                let name = &self.lib.c.cards[i].name;
                let code = self.lib.index.printing(i).replace('-', " ");
                lines.push(format!("{n} {name} {code}"));
            }
        }
        lines.join("\n")
    }

    fn exec_console(&mut self, raw: &str, win: &mut Window, cx: &mut Cx) -> Result<(), String> {
        let mut parts = raw.split_whitespace();
        let Some(cmd) = parts.next() else {
            return Ok(());
        };
        let rest = raw[cmd.len()..].trim();
        match cmd.to_ascii_lowercase().as_str() {
            "help" | "?" => {
                for line in [
                    "== 通用 / 界面 ==",
                    "status | version | clear | close",
                    "format <20|19|cn|en>         切换卡池环境",
                    "page <setup|editor|match>    切换界面",
                    "fps <on|off> | motion <on|off> | mute <on|off> | vol <0..100>",
                    "speed <1..10>                调整回放/对战倍速",
                    "art [name|off] | bgm [name|off] | theme [name|off] | playmat [name|off]",
                    "== 套牌 / 联机 ==",
                    "deck [count|export|search <关键词>]",
                    "seed [数字]                  查看或设定下一局随机种子",
                    "join <ptcg://链接 | IP:端口 PIN>   直达联机",
                    "== 单机作弊与调试（多人联机强制禁用） ==",
                    "cheat <on|off>               开关单机作弊模式",
                    "undo [步数]                  反悔到上一步己方回合（或指定步数）",
                    "opp / peek                   透视对手手牌（弹出卡面）",
                    "prizes [me|opp]              透视奖赏卡",
                    "top [me|opp] [n]             透视牌库顶 N 张（默认 5）",
                    "draw [n]                     我方摸 N 张牌",
                    "heal [me|opp]                治疗全场宝可梦并清除异常",
                    "win [me|opp]                 直接判定胜负",
                    "log [n]                      打印最近 N 条对局日志",
                ] {
                    self.console.log(LogKind::Info, line);
                }
            }
            "clear" | "cls" => self.console.clear(),
            "close" | "exit" => self.console.open = false,
            "version" => {
                self.console
                    .log(LogKind::Ok, format!("PTCG-headless v{}", env!("CARGO_PKG_VERSION")));
            }
            "status" => {
                let locked = if self.is_multiplayer_locked() {
                    "已锁定(联机)"
                } else if self.prefs.cheats {
                    "已开启"
                } else {
                    "未开启"
                };
                self.console.log(
                    LogKind::Info,
                    format!(
                        "环境={} | 卡池={} 张 | 套牌={} 套 | 自定义分组={} 个 | 页面={:?} | 动效={} | 作弊={} | FPS={}",
                        self.format_key,
                        self.lib.c.cards.len(),
                        self.lib.entries.len(),
                        self.lib.custom_groups.len(),
                        self.page,
                        self.motion_enabled,
                        locked,
                        self.meter.fps
                    ),
                );
                self.console.log(
                    LogKind::Info,
                    format!(
                        "左侧={} | 右侧={} | 策略=({}, {}) | 随机池={} 套",
                        self.deck_label(0),
                        self.deck_label(1),
                        self.current_strategy(0),
                        self.current_strategy(1),
                        self.lib.tournament_pool().count()
                    ),
                );
            }
            "format" | "pool" => {
                let target = match rest.to_ascii_lowercase().as_str() {
                    "20" | "20.0" | "zh-cn-20.0" | "subway" => "zh-CN-20.0",
                    "19" | "19.0" | "cn" | "zh" | "zh-cn" => "zh-CN",
                    "en" => "en",
                    _ => return Err("用法：format <20|19|cn|en>".into()),
                };
                self.execute(Cmd::Switch(Switch::Region(target)), win, cx)?;
                self.console.log(LogKind::Ok, format!("已切换环境为 {target}"));
            }
            "page" => {
                let page = match rest.to_ascii_lowercase().as_str() {
                    "setup" | "lobby" => Page::Setup,
                    "editor" | "decks" => Page::Editor,
                    "match" | "game" if self.session.is_some() => Page::Match,
                    _ => return Err("用法：page <setup|editor|match>".into()),
                };
                self.page = page;
                self.console.log(LogKind::Ok, format!("已切换页面为 {page:?}"));
            }
            "fps" => {
                let on = match rest.to_ascii_lowercase().as_str() {
                    "on" | "1" | "true" => true,
                    "off" | "0" | "false" => false,
                    _ => !self.prefs.stats,
                };
                if self.prefs.stats != on {
                    self.change_setting(Setting::Stats, win, cx)?;
                }
                self.console.log(LogKind::Ok, format!("实时帧率显示：{on}"));
            }
            "motion" => {
                let on = match rest.to_ascii_lowercase().as_str() {
                    "on" | "1" | "true" => true,
                    "off" | "0" | "false" => false,
                    _ => !self.motion_enabled,
                };
                if self.motion_enabled != on {
                    self.execute(Cmd::ToggleMotion, win, cx)?;
                }
                self.console.log(LogKind::Ok, format!("动效：{on}"));
            }
            "mute" => {
                let on = match rest.to_ascii_lowercase().as_str() {
                    "on" | "1" | "true" => true,
                    "off" | "0" | "false" => false,
                    _ => !self.prefs.mute,
                };
                if self.prefs.mute != on {
                    self.change_setting(Setting::Mute, win, cx)?;
                }
                self.console.log(LogKind::Ok, format!("静音：{on}"));
            }
            "vol" => {
                let val: u8 = rest.parse().map_err(|_| "用法：vol <0..100>")?;
                self.change_setting(Setting::Level(0, val.min(100)), win, cx)?;
                self.console.log(LogKind::Ok, format!("总音量已设为 {}%", val.min(100)));
            }
            "speed" => {
                let n: usize = rest.parse().map_err(|_| "用法：speed <0..4>")?;
                self.match_command(Cmd::Speed(n), cx)?;
                self.console.log(LogKind::Ok, format!("已调整播放速度档位：{n}"));
            }
            "seed" => {
                if rest.is_empty() {
                    let cur = self
                        .session
                        .as_ref()
                        .and_then(Session::seed)
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| self.seed.read(cx).value().to_string());
                    self.console.log(LogKind::Info, format!("种子：{cur}"));
                } else {
                    let val: u64 = rest.parse().map_err(|_| "种子必须是正整数")?;
                    set_text(&self.seed, val.to_string(), win, cx);
                    self.console.log(LogKind::Ok, format!("下一局种子设为：{val}"));
                }
            }
            "deck" => {
                let sub = parts.next().unwrap_or("count");
                match sub.to_ascii_lowercase().as_str() {
                    "export" => {
                        let deck = if !self.draft.is_empty() {
                            &self.draft
                        } else {
                            &self.lib.lineups[0]
                        };
                        let text = self.export_deck_text(deck);
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        self.console.log(LogKind::Ok, "已将套牌文本复制到剪贴板：");
                        for line in text.lines() {
                            self.console.log(LogKind::Info, line);
                        }
                    }
                    "search" => {
                        let kw = rest["search".len()..].trim().to_lowercase();
                        let hits: Vec<_> = self
                            .lib
                            .entries
                            .iter()
                            .filter(|e| {
                                e.name.to_lowercase().contains(&kw)
                                    || e.group.to_lowercase().contains(&kw)
                            })
                            .take(20)
                            .map(|e| format!("{} [{}]", e.name, e.group))
                            .collect();
                        self.console.log(
                            LogKind::Info,
                            if hits.is_empty() {
                                "未找到匹配套牌".into()
                            } else {
                                hits.join(" | ")
                            },
                        );
                    }
                    _ => {
                        let [p, t, e] = self.lib.index.totals(&self.draft);
                        self.console.log(
                            LogKind::Info,
                            format!(
                                "套牌总数={} | 随机池={} | 自定义分组={} | 草稿={}张 (宝可梦{p} 训练家{t} 能量{e})",
                                self.lib.entries.len(),
                                self.lib.tournament_pool().count(),
                                self.lib.custom_groups.len(),
                                p + t + e
                            ),
                        );
                    }
                }
            }
            "art" => {
                if rest.is_empty() {
                    self.console
                        .log(LogKind::Info, "用法：art <包名|off>");
                } else if rest.eq_ignore_ascii_case("off") || rest.eq_ignore_ascii_case("none") {
                    self.art.choose(&self.root, None)?;
                    self.art.sweep(true, win, cx);
                    self.console.log(LogKind::Ok, "已切换为原版 SVG 卡面");
                } else if let Some(idx) = self.art.find_pack(rest) {
                    self.art.choose(&self.root, Some(idx))?;
                    self.art.sweep(true, win, cx);
                    self.console.log(LogKind::Ok, format!("已启用卡图包：{rest}"));
                } else {
                    return Err("未找到匹配的卡图包；可用 art off 切回原版".into());
                }
            }
            "bgm" => {
                self.songs = music::tracks(&self.root).into_keys().collect();
                if rest.is_empty() {
                    self.console
                        .log(LogKind::Info, format!("可用曲目：{}", self.songs.join(", ")));
                } else if rest.eq_ignore_ascii_case("off") || rest.eq_ignore_ascii_case("none") {
                    self.change_setting(Setting::Song(None), win, cx)?;
                    self.console.log(LogKind::Ok, "已关闭背景音乐");
                } else if let Some(i) = self
                    .songs
                    .iter()
                    .position(|s| s.to_lowercase().contains(&rest.to_lowercase()))
                {
                    let name = self.songs[i].clone();
                    self.change_setting(Setting::Song(Some(i)), win, cx)?;
                    self.console.log(LogKind::Ok, format!("正在播放：{name}"));
                } else {
                    self.console
                        .log(LogKind::Warn, format!("可用曲目：{}", self.songs.join(", ")));
                }
            }
            "theme" => {
                if rest.eq_ignore_ascii_case("off") || rest.eq_ignore_ascii_case("default") {
                    self.art.select_style(&self.root, ArtTab::Interface, None)?;
                    self.console.log(LogKind::Ok, "已恢复默认界面主题");
                } else if let Some(i) = self.art.find_theme(rest) {
                    self.art
                        .select_style(&self.root, ArtTab::Interface, Some(i))?;
                    self.console.log(LogKind::Ok, format!("已应用主题：{rest}"));
                } else {
                    return Err("未找到匹配主题；可用 theme off 恢复默认".into());
                }
            }
            "playmat" | "mat" => {
                if rest.eq_ignore_ascii_case("off") || rest.eq_ignore_ascii_case("default") {
                    self.art.select_style(&self.root, ArtTab::Playmat, None)?;
                    self.console.log(LogKind::Ok, "已恢复默认对战背景");
                } else if let Some(i) = self.art.find_playmat(rest) {
                    self.art
                        .select_style(&self.root, ArtTab::Playmat, Some(i))?;
                    self.console.log(LogKind::Ok, format!("已应用对战背景：{rest}"));
                } else {
                    return Err("未找到匹配对战背景；可用 playmat off 恢复默认".into());
                }
            }
            "join" => {
                if rest.is_empty() {
                    return Err("用法：join <ptcg://join?...> 或 join <IP:端口> <PIN>".into());
                }
                if rest.starts_with("ptcg://")
                    || rest.starts_with("PTCG://")
                    || rest.starts_with("P1-")
                {
                    self.open_invite_link(rest, win, cx)?;
                } else {
                    let mut it = rest.split_whitespace();
                    let addr = it.next().ok_or("缺少地址")?;
                    let pin = it.next().ok_or("缺少 6 位 PIN")?;
                    let url =
                        format!("ptcg://join?addr={addr}&pin={pin}&region={}", self.lib.region);
                    self.open_invite_link(&url, win, cx)?;
                }
            }
            "cheat" => {
                if self.is_multiplayer_locked() {
                    return Err("多人联机或回放模式下已强制禁用作弊功能".into());
                }
                let on = match rest.to_ascii_lowercase().as_str() {
                    "on" | "1" | "true" => true,
                    "off" | "0" | "false" => false,
                    _ => !self.prefs.cheats,
                };
                self.prefs.cheats = on;
                self.prefs.save(&self.root)?;
                self.console.log(
                    LogKind::Ok,
                    format!("单机作弊与调试模式：{}", if on { "已开启" } else { "已关闭" }),
                );
            }
            "undo" => {
                self.require_cheat_ready()?;
                let steps = if rest.is_empty() {
                    None
                } else {
                    Some(rest.parse::<usize>().map_err(|_| "用法：undo [步数]")?)
                };
                let n = self
                    .session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_undo(steps)?;
                self.overlay_dismissed_frame = None;
                self.console.log(LogKind::Ok, format!("已反悔 {n} 步"));
            }
            "opp" | "peek" => {
                self.require_cheat_ready()?;
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_hand(1)?;
                self.cheat_show_cards("透视 · 对手手牌".into(), ids);
            }
            "hand" => {
                self.require_cheat_ready()?;
                let seat = usize::from(!matches!(rest, "me" | "0"));
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_hand(seat)?;
                let title = if seat == 0 {
                    "透视 · 我方手牌"
                } else {
                    "透视 · 对手手牌"
                };
                self.cheat_show_cards(title.into(), ids);
            }
            "prizes" => {
                self.require_cheat_ready()?;
                let seat = usize::from(!matches!(rest, "me" | "0"));
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_prizes(seat)?;
                let title = if seat == 0 {
                    "透视 · 我方奖赏卡"
                } else {
                    "透视 · 对手奖赏卡"
                };
                self.cheat_show_cards(title.into(), ids);
            }
            "top" => {
                self.require_cheat_ready()?;
                let first = parts.next().unwrap_or("opp");
                let second = parts.next();
                let (seat, count) = if let Ok(n) = first.parse::<usize>() {
                    (1, n)
                } else {
                    let s = usize::from(!matches!(first, "me" | "0"));
                    let n = second.and_then(|v| v.parse().ok()).unwrap_or(5);
                    (s, n)
                };
                let count = count.clamp(1, 60);
                let ids = self
                    .session
                    .as_ref()
                    .ok_or("当前不在对局中")?
                    .cheat_peek_top(seat, count)?;
                let title = if seat == 0 {
                    format!("透视 · 我方牌库顶 {count} 张")
                } else {
                    format!("透视 · 对手牌库顶 {count} 张")
                };
                self.cheat_show_cards(title, ids);
            }
            "draw" => {
                self.require_cheat_ready()?;
                let n = if rest.is_empty() {
                    1
                } else {
                    rest.parse::<usize>().map_err(|_| "用法：draw [张数]")?
                };
                let actual = self
                    .session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_draw(0, n.clamp(1, 20))?;
                self.console.log(LogKind::Ok, format!("已为我方摸 {actual} 张牌"));
            }
            "heal" => {
                self.require_cheat_ready()?;
                let seat = usize::from(matches!(rest, "opp" | "1"));
                let n = self
                    .session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_heal(seat)?;
                self.console
                    .log(LogKind::Ok, format!("已治疗 0{} 全场 {n} 只宝可梦", seat + 1));
            }
            "win" => {
                self.require_cheat_ready()?;
                let winner = usize::from(matches!(rest, "opp" | "1"));
                self.session
                    .as_mut()
                    .ok_or("当前不在对局中")?
                    .cheat_force_win(winner)?;
                self.console
                    .log(LogKind::Ok, format!("已判定 0{} 获胜", winner + 1));
            }
            "log" => {
                let n: usize = rest.parse().unwrap_or(10).clamp(1, 50);
                if let Some(s) = &self.session {
                    let entries = s.log();
                    let start = entries.len().saturating_sub(n);
                    if entries.is_empty() {
                        self.console.log(LogKind::Info, "暂无动作记录");
                    } else {
                        for line in &entries[start..] {
                            self.console.log(LogKind::Info, line.clone());
                        }
                    }
                } else {
                    self.console.log(LogKind::Warn, "当前不在对局中");
                }
            }
            _ => return Err(format!("未知命令「{cmd}」，输入 help 查看可用命令")),
        }
        Ok(())
    }

    pub(super) fn console_overlay(&self, cx: &mut Cx) -> Option<Div> {
        if !self.console.open {
            return None;
        }
        let locked = self.is_multiplayer_locked();
        let cheat_on = !locked && self.prefs.cheats;
        let in_match = self.session.is_some();
        let mut quick = row()
            .px_3()
            .py(px(5.))
            .gap(px(6.))
            .flex_wrap()
            .border_b_1()
            .border_color(rgb(skin().edge));
        if locked {
            quick = quick.child(tag("多人联机/回放 · 作弊功能已禁用", skin().danger, skin().lilac));
        } else {
            quick = quick.child(
                option(
                    cx,
                    if self.prefs.cheats {
                        "作弊: 开"
                    } else {
                        "作弊: 关"
                    },
                    Cmd::ToggleCheats,
                    self.prefs.cheats,
                )
                .h(px(24.))
                .px(px(8.)),
            );
            if cheat_on && in_match {
                for (lbl, cmd) in [
                    ("反悔一步", Cmd::CheatUndo),
                    ("看对手手牌", Cmd::CheatPeekHand),
                    ("看对手奖赏", Cmd::CheatPeekPrizes),
                    ("看对手牌库顶", Cmd::CheatPeekTop),
                    ("摸1张", Cmd::CheatDraw),
                    ("全场满血", Cmd::CheatHeal),
                    ("直接胜", Cmd::CheatWin),
                ] {
                    quick = quick.child(button(cx, lbl, cmd, Tone::Dark).h(px(24.)).px(px(7.)));
                }
            }
        }
        let mut log_view = scroll("console-log").flex_1().gap_1().px_3().py_2();
        for entry in &self.console.lines {
            let color = match entry.kind {
                LogKind::Info => skin().slate,
                LogKind::Ok => skin().teal,
                LogKind::Warn => skin().gold,
                LogKind::Err => skin().danger,
                LogKind::Cmd => WHITE,
            };
            log_view = log_view.child(label(entry.text.clone(), 12., color).whitespace_normal());
        }
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(332.))
                .occlude()
                .flex()
                .flex_col()
                .border_t_2()
                .border_color(rgb(skin().teal))
                .bg(rgba((skin().nav << 8) | 0xf2))
                .child(
                    row()
                        .px_4()
                        .py_2()
                        .gap_2()
                        .border_b_1()
                        .border_color(rgb(skin().edge))
                        .child(bold("控制台", 13., skin().teal))
                        .child(label("快捷键 ` / F12", 11., skin().muted))
                        .child(spacer())
                        .child(button(cx, "清空", Cmd::ConsoleClear, Tone::Plain))
                        .child(button(cx, "关闭", Cmd::ConsoleToggle, Tone::Plain)),
                )
                .child(quick)
                .child(log_view)
                .child(
                    row()
                        .px_3()
                        .py_2()
                        .gap_2()
                        .border_t_1()
                        .border_color(rgb(skin().edge))
                        .child(bold(">", 14., skin().teal))
                        .child(div().flex_1().min_w_0().child(input(&self.console.input)))
                        .child(button(cx, "执行", Cmd::ConsoleRun, Tone::Primary)),
                ),
        )
    }
}
