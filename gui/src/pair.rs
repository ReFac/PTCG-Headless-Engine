//! The connection worker owns all network I/O. A separate GPUI task drains
//! observations even while the player is inspecting cards or reviewing history.
use super::*;
use gpui::{ClipboardItem, Div, Task, div, rgba};
use ptcg_pair::{Peer, Update};
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub(super) enum Command {
    Host(bool),
    Join,
    Paste,
    Copy,
    Search,
    Next,
    Limit,
}

#[derive(Default)]
pub(super) struct Lobby {
    rooms: Vec<ptcg_pair::FoundRoom>,
    selected: usize,
    searching: bool,
    limit: u32,
}
pub(super) struct Connection {
    received: std::time::Instant,
    pub(super) seconds: u32,
    tick: std::time::Instant,
    pub(super) peer: Peer,
    // Dropping a waiting room also cancels its UI task. A stale timer cannot
    // deliver frames to the next connection.
    _poll: Task<()>,
    code: Option<String>,
    copied: bool,
    waiting: bool,
    pub(super) host: bool,
}

impl Connection {
    pub(super) fn remaining(&self) -> u32 {
        self.seconds
            .saturating_sub(self.received.elapsed().as_secs() as u32)
    }
}
impl Desktop {
    pub(super) fn pair_command(
        &mut self,
        command: Command,
        win: &mut Window,
        cx: &mut Cx,
    ) -> Result<(), String> {
        if self.page != Page::Setup || self.mode != Mode::Pair {
            return Ok(());
        }
        if let Command::Copy = command {
            if let Some(conn) = &mut self.connection
                && let Some(code) = &conn.code
            {
                cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                conn.copied = true;
            }
            return Ok(());
        }
        if self.connection.is_some() || self.modal.is_some() {
            return Ok(());
        }
        if matches!(command, Command::Host(_) | Command::Join) {
            self.change_setting(Setting::SaveName, win, cx)?;
            self.notice = None;
        }
        match command {
            Command::Limit => {
                self.lan.limit = match self.lan.limit {
                    0 => 30,
                    30 => 60,
                    60 => 120,
                    120 => 300,
                    _ => 0,
                };
                return Ok(());
            }
            Command::Search => {
                if self.lan.searching {
                    return Ok(());
                }
                let region = self.lib.region;
                self.lan.searching = true;
                self.lan.rooms.clear();
                self.lan.selected = 0;
                cx.spawn_in(win, async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { ptcg_pair::discover(region) })
                        .await;
                    let _ = this.update_in(cx, |app, win, cx| {
                        if app.lib.region != region || !app.lan.searching {
                            return;
                        }
                        app.lan.searching = false;
                        if app.connection.is_some() || app.mode != Mode::Pair {
                            return;
                        }
                        match result {
                            Ok(rooms) if !rooms.is_empty() => {
                                set_text(&app.pair_address, rooms[0].addr.to_string(), win, cx);
                                app.lan.rooms = rooms;
                            }
                            Ok(_) => {
                                app.notice =
                                    Some((false, tr("未找到同环境房间，可手动输入房主地址").into()))
                            }
                            Err(e) => app.notice = Some((false, e)),
                        }
                        cx.notify()
                    });
                })
                .detach();
                return Ok(());
            }
            Command::Next => {
                if !self.lan.rooms.is_empty() {
                    self.lan.selected = (self.lan.selected + 1) % self.lan.rooms.len();
                    set_text(
                        &self.pair_address,
                        self.lan.rooms[self.lan.selected].addr.to_string(),
                        win,
                        cx,
                    );
                }
                return Ok(());
            }
            _ => {}
        }
        let deck = self.deal(0)?;
        let peer = match command {
            Command::Host(heads) => Peer::host_lan(
                self.lib.region,
                deck,
                &cardlab::library::user_root(&self.root).join("recordings"),
                heads,
                self.player(),
                self.lan.limit,
            )?,
            Command::Join => {
                let code = self.pair_code.read(cx).value();
                let addr = self
                    .pair_address
                    .read(cx)
                    .value()
                    .trim()
                    .parse()
                    .map_err(|_| tr("请搜索房间或输入房主地址"))?;
                let peer = Peer::join_pin(addr, code.trim(), self.lib.region, deck, self.player())?;
                set_text(&self.pair_code, "", win, cx);
                peer
            }
            Command::Paste => {
                let text = cx
                    .read_from_clipboard()
                    .and_then(|i| i.text())
                    .ok_or("剪贴板中没有配对码")?;
                let code = text.trim();
                if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("剪贴板中的内容不像配对码，请重新复制".into());
                }
                set_text(&self.pair_code, code.to_owned(), win, cx);
                return Ok(());
            }
            _ => unreachable!(),
        };
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if !this
                    .update(cx, |app, cx| app.poll_pair(cx))
                    .unwrap_or(false)
                {
                    break;
                }
            }
        });
        self.connection = Some(Connection {
            peer,
            _poll: poll,
            received: std::time::Instant::now(),
            seconds: 0,
            tick: std::time::Instant::now(),
            code: None,
            copied: false,
            waiting: false,
            host: matches!(command, Command::Host(_)),
        });
        self.modal = Some(Modal::Pairing);
        Ok(())
    }

    fn poll_pair(&mut self, cx: &mut Cx) -> bool {
        let Some(conn) = &mut self.connection else {
            return false;
        };
        let Some(update) = conn.peer.poll() else {
            if conn.seconds > 0 && conn.tick.elapsed() >= Duration::from_millis(250) {
                conn.tick = std::time::Instant::now();
                cx.notify();
            }
            return true;
        };
        cx.notify();
        let result = match update {
            Update::Pair(code) => {
                conn.code = Some(code);
                return true;
            }
            Update::Waiting => {
                conn.waiting = true;
                return true;
            }
            Update::Error(error) => Err(error),
            Update::Frame(frame) => {
                conn.code = None;
                conn.received = std::time::Instant::now();
                conn.seconds = num(&frame.frame.view["seconds"]) as u32;
                if let Some(session) = self.session.as_mut() {
                    session.receive(*frame, self.motion_enabled && self.modal.is_none())
                } else {
                    Session::paired(*frame).map(|session| {
                        self.modal = None;
                        self.page = Page::Match;
                        self.session = Some(session);
                        self.start_archive();
                        let called = self.session.as_ref().unwrap().frame().view["called_heads"]
                            .as_bool()
                            .unwrap_or_else(|| self.connection.as_ref().is_some_and(|c| c.host));
                        self.show_toss(called, cx);
                    })
                }
            }
        };
        if let Err(error) = result {
            self.connection = None;
            self.modal = None;
            self.notice = Some((false, error));
            if let Some(session) = &mut self.session {
                session.disconnect();
            }
            return false;
        }
        self.persist_match();
        if self.session.as_ref().is_some_and(Session::ended) {
            if matches!(
                self.modal,
                Some(Modal::Drop { .. } | Modal::Confirm(Confirmation::Concede))
            ) {
                self.modal = None;
            }
            return false;
        }
        true
    }

    pub(super) fn pair_lobby(&self, compact: bool, cx: &mut Cx) -> Div {
        let region = if self.lib.region == "en" {
            "英文标准"
        } else {
            "CN 标准"
        };
        let lan = &self.lan;
        let timer = if lan.limit == 0 {
            tr("每步不限时").to_string()
        } else {
            ui_format!("每步 {} 秒", "{} s / action", lan.limit)
        };
        let found = lan.rooms.get(lan.selected).map(|r| {
            format!(
                "{} / {}   ·   {}   {}   ›",
                lan.selected + 1,
                lan.rooms.len(),
                r.name,
                if r.seconds == 0 {
                    "∞".into()
                } else {
                    format!("{}s", r.seconds)
                }
            )
        });
        let field = |value: &Entity<InputState>, cx: &Cx| {
            // The profile editor uses this same entity. GPUI accepts only one
            // focused accessibility node per frame, even under an overlay.
            if self.modal.is_some() {
                return div()
                    .flex_1()
                    .min_w_0()
                    .h(px(32.))
                    .rounded(px(6.))
                    .px_2()
                    .bg(rgb(skin().nav))
                    .child(label(value.read(cx).value(), 13., skin().slate).truncate());
            }
            div().flex_1().min_w_0().child(input(value))
        };
        row().flex_1().justify_center().child(
            panel()
                .w_full()
                .max_w(px(462.))
                .p(px(if compact { 13. } else { 21. }))
                .gap(px(if compact { 7. } else { 11. }))
                .shadow_lg()
                .child(
                    row()
                        .gap_2()
                        .child(bold("邀请好友", 20., WHITE))
                        .child(spacer())
                        .child(tag(region, skin().teal, skin().mint)),
                )
                .child(
                    row()
                        .gap_2()
                        .child(bold("档案昵称", 13., skin().slate))
                        .child(field(&self.nickname, cx)),
                )
                .child(
                    row()
                        .gap_2()
                        .child(button(cx, timer, Cmd::Pair(Command::Limit), Tone::Dark).flex_1())
                        .child(button(cx, "创建对局", Cmd::Start, Tone::Primary).flex_1()),
                )
                .child(label("计时开启后，每步超时判负。", 12., skin().muted))
                .child(div().h(px(1.)).bg(rgb(skin().edge)))
                .child(
                    row()
                        .gap_2()
                        .child(button(
                            cx,
                            if lan.searching {
                                "搜索中…"
                            } else {
                                "搜索局域网"
                            },
                            Cmd::Pair(Command::Search),
                            Tone::Selected,
                        ))
                        .when_some(found, |d, text| {
                            d.child(
                                hit(cx, Cmd::Pair(Command::Next))
                                    .flex_1()
                                    .min_w_0()
                                    .child(bold(text, 13., skin().teal).truncate()),
                            )
                        })
                        .when(lan.rooms.is_empty(), |d| {
                            d.child(label("或输入房主地址", 13., skin().muted))
                        }),
                )
                .child(row().child(field(&self.pair_address, cx)))
                .child(
                    row()
                        .gap_2()
                        .child(field(&self.pair_code, cx))
                        .child(button(cx, "粘贴", Cmd::Pair(Command::Paste), Tone::Dark))
                        .child(button(
                            cx,
                            "加入对局",
                            Cmd::Pair(Command::Join),
                            Tone::Primary,
                        )),
                ),
        )
    }

    pub(super) fn pair_notice(&self, compact: bool) -> Div {
        row()
            .w_full()
            .justify_center()
            .flex_shrink_0()
            .h(px(if compact { 66. } else { 84. }))
            .border_t_1()
            .border_color(rgb(skin().edge))
            .bg(rgba((skin().nav << 8) | 0xd8))
            .child(bold("双方会自动保存对战记录。", 15., skin().slate))
    }

    pub(super) fn pair_status(&self, cx: &mut Cx) -> Div {
        let mut body = col().px_6().pb_6().gap_3();
        let Some(conn) = &self.connection else {
            return body;
        };
        let status = if conn.code.is_some() || conn.waiting {
            "等待好友加入"
        } else if conn.host {
            "正在创建对局…"
        } else {
            "正在连接房主…"
        };
        body = body
            .child(
                row()
                    .gap_2()
                    .child(div().size(px(8.)).rounded_full().bg(rgb(skin().teal)))
                    .child(bold(status, 16., skin().ink)),
            )
            .child(label(self.deck_label(0), 14., skin().slate).truncate());
        if let Some(code) = &conn.code {
            let display = col()
                .w_full()
                .rounded(px(9.))
                .p_3()
                .gap_1()
                .items_center()
                .bg(rgb(skin().nav))
                .child(bold(format!("PIN    {code}"), 30., skin().teal))
                .child(label(conn.peer.address.to_string(), 15., skin().ink));
            body = body
                .child(display)
                .child(
                    button(
                        cx,
                        if conn.copied {
                            "已复制配对码"
                        } else {
                            "复制配对码"
                        },
                        Cmd::Pair(Command::Copy),
                        Tone::Primary,
                    )
                    .h(px(42.)),
                )
                .child(label(
                    "配对码在 10 分钟内有效。好友加入后将自动开始对局。",
                    13.,
                    skin().slate,
                ));
        } else {
            body = body.child(label("连接成功后会自动进入牌桌。", 13., skin().muted));
        }
        body
    }
}
