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
}

pub(super) struct Connection {
    pub(super) peer: Peer,
    // Dropping a waiting room also cancels its UI task. A stale timer cannot
    // deliver frames to the next connection.
    _poll: Task<()>,
    code: Option<String>,
    copied: bool,
    waiting: bool,
    pub(super) host: bool,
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
        let deck = &self.lib.lineups[0];
        let peer = match command {
            Command::Host(heads) => Peer::host_named(
                self.lib.region,
                deck,
                &cardlab::library::user_root(&self.root).join("recordings"),
                heads,
                &self.prefs.nickname,
            )?,
            Command::Join => {
                let code = self.pair_code.read(cx).value();
                if code.trim().is_empty() {
                    return Err("请先粘贴好友发来的配对码".into());
                }
                let peer =
                    Peer::join_named(code.trim(), self.lib.region, deck, &self.prefs.nickname)?;
                set_text(&self.pair_code, "", win, cx);
                peer
            }
            Command::Paste => {
                let text = cx
                    .read_from_clipboard()
                    .and_then(|i| i.text())
                    .ok_or("剪贴板中没有配对码")?;
                let code = text.trim();
                if code.is_empty() || code.len() > 256 {
                    return Err("剪贴板中的内容不像配对码，请重新复制".into());
                }
                set_text(&self.pair_code, code.to_owned(), win, cx);
                return Ok(());
            }
            Command::Copy => unreachable!(),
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
            "简中标准"
        };
        let command = Cmd::Pair;
        row().flex_1().justify_center().child(
            panel()
                .w_full()
                .max_w(px(445.))
                .p(px(if compact { 15. } else { 24. }))
                .gap(px(if compact { 8. } else { 14. }))
                .shadow_lg()
                .child(
                    row()
                        .gap_2()
                        .child(bold("邀请好友", 21., WHITE))
                        .child(spacer())
                        .child(tag(region, skin().teal, skin().mint)),
                )
                .child(
                    label(
                        "选好左侧卡组，创建对局并把配对码发给好友。",
                        14.,
                        skin().slate,
                    )
                    .whitespace_normal(),
                )
                .child(
                    row()
                        .gap_3()
                        .child(bold("联机昵称", 14., skin().slate))
                        .child(
                            div()
                                .flex_1()
                                .child(input(&self.nickname).disabled(self.modal.is_some())),
                        ),
                )
                .child(button(cx, "创建对局", Cmd::Start, Tone::Primary).h(px(44.)))
                .child(
                    row()
                        .gap(px(12.))
                        .child(spacer().h(px(1.)).bg(rgb(skin().edge)))
                        .child(label("或用配对码加入", 13., skin().muted))
                        .child(spacer().h(px(1.)).bg(rgb(skin().edge))),
                )
                .child(
                    row()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(input(&self.pair_code).disabled(self.modal.is_some())),
                        )
                        .child(button(cx, "粘贴", command(Command::Paste), Tone::Dark)),
                )
                .child(button(cx, "加入对局", command(Command::Join), Tone::Selected).h(px(42.)))
                .child(
                    label(
                        "双方需选择相同的标准环境，并能通过网络直连。",
                        13.,
                        skin().muted,
                    )
                    .whitespace_normal(),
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
            .child(
                label(
                    &self.lib.entries[self.lib.selected[0]].name,
                    14.,
                    skin().slate,
                )
                .truncate(),
            );
        if let Some(code) = &conn.code {
            let mut display = col().w_full().rounded(px(9.)).p_3().bg(rgb(skin().nav));
            // Wrap by code point, leaving separators and letter case intact.
            let chars: Vec<char> = code.chars().collect();
            for line in chars.chunks(36) {
                display = display.child(bold(line.iter().collect::<String>(), 15., skin().teal));
            }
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
