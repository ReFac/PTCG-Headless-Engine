//! Direct, two-human play. The host owns the only authoritative game. Each
//! client consumes its own timeline, never a seed, deck order or remote hand.
mod check;
pub use check::recorded_frame;
mod lan;
mod link;
pub mod records;
mod server;
mod ticket;
mod wire;
pub use lan::{discover, FoundRoom};
pub use link::{format_invite, format_ticket_invite, parse_invite, Invite};
use std::sync::atomic::AtomicU32;

use cardlab::{client::PeerFrame, Catalog, Deck};
use serde::{Deserialize, Serialize};
pub use server::Room;
use std::{
    net::SocketAddr,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread,
};
use ticket::Ticket;
use wire::Link;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Join {
    region: String,
    cards: String,
    deck: Deck,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    nickname: String,
}

#[derive(Serialize, Deserialize)]
enum Input {
    Act { revision: usize, index: usize },
    Concede { revision: usize },
    Pong,
    Probe(u64),
}

#[derive(Serialize, Deserialize)]
enum Output {
    Waiting,
    Frame(Box<PeerFrame>),
    Error(String),
    Ping,
    Echo(u64),
}

pub enum Update {
    /// Single-use invitation. Only the host should share this string.
    Pair(String),
    Waiting,
    Frame(Box<PeerFrame>),
    Error(String),
}

/// Nicknames are display text only. Keep them on one line and bound the
/// space taken by a remote name. Never use them as paths or credentials.
pub fn nickname(value: &str) -> String {
    value
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || " ._-·".contains(*c))
        .take(16)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn region_name(region: &str) -> Result<&'static str, String> {
    match region {
        "zh-CN" => Ok("zh-CN"),
        "en" => Ok("en"),
        _ => Err("未知的标准环境".into()),
    }
}

struct Table {
    catalog: Catalog,
    cards: String,
}

impl Table {
    fn load(region: &str) -> Result<Self, String> {
        let catalog = Catalog::standard(region, Default::default())?.with_printings()?;
        let cards = records::catalog_digest(&catalog)?;
        Ok(Self { catalog, cards })
    }

    fn validate(&self, deck: &Deck) -> Result<(), String> {
        if deck.len() > 60 || deck.values().any(|&n| !(1..=60).contains(&n)) {
            return Err("套牌数量无效".into());
        }
        cardlab::client::decks::validate(&self.catalog, deck)
    }
}

type Ready = Arc<Mutex<Option<(usize, usize)>>>;
/// A non-blocking handle. Network I/O and game resolution never run on the
/// GPUI thread. Dropping the handle also stops its local server, if any.
pub struct Peer {
    updates: Receiver<Update>,
    commands: SyncSender<Input>,
    ready: Ready,
    cancel: Arc<AtomicBool>,
    latency: Arc<AtomicU32>,
    pub address: SocketAddr,
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Peer {
    /// Listen on an ephemeral local port and invite the other player.
    pub fn host(region: &str, deck: &Deck, dir: &Path) -> Result<Self, String> {
        Self::host_at(
            region,
            deck,
            dir,
            SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)),
            None,
        )
    }

    /// Commit the host's call before a guest connects or any game seed exists.
    pub fn host_with_call(
        region: &str,
        deck: &Deck,
        dir: &Path,
        heads: bool,
    ) -> Result<Self, String> {
        Self::host_named(region, deck, dir, heads, "")
    }

    pub fn host_named(
        region: &str,
        deck: &Deck,
        dir: &Path,
        heads: bool,
        name: &str,
    ) -> Result<Self, String> {
        let mut room = Room::bind(
            region,
            SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)),
            None,
            dir,
        )?;
        room.host_heads = Some(heads);
        Self::start(
            room.local_ticket()?,
            region_name(region)?,
            deck,
            Some(room),
            name,
            None,
        )
    }

    pub fn host_at(
        region: &str,
        deck: &Deck,
        dir: &Path,
        listen: SocketAddr,
        advertise: Option<SocketAddr>,
    ) -> Result<Self, String> {
        let room = Room::bind(region, listen, advertise, dir)?;
        let ticket = room.local_ticket()?;
        Self::start(ticket, region_name(region)?, deck, Some(room), "", None)
    }

    pub fn join(code: &str, region: &str, deck: &Deck) -> Result<Self, String> {
        Self::join_named(code, region, deck, "")
    }

    pub fn join_named(code: &str, region: &str, deck: &Deck, name: &str) -> Result<Self, String> {
        Self::start(
            Ticket::parse(code)?,
            region_name(region)?,
            deck,
            None,
            name,
            None,
        )
    }

    pub fn host_lan(
        region: &str,
        deck: &Deck,
        dir: &Path,
        heads: bool,
        name: &str,
        seconds: u32,
    ) -> Result<Self, String> {
        use rand::Rng;
        if seconds > 600 {
            return Err("Invalid time limit".into());
        }
        let mut room = Room::bind(
            region,
            SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)),
            None,
            dir,
        )?;
        room.host_heads = Some(heads);
        room.pin = Some(format!(
            "{:06}",
            rand::rngs::OsRng.gen_range(0..1_000_000u32)
        ));
        room.name = nickname(name);
        room.seconds = seconds;
        Self::start(
            room.local_ticket()?,
            region_name(region)?,
            deck,
            Some(room),
            name,
            None,
        )
    }

    pub fn join_pin(
        addr: SocketAddr,
        pin: &str,
        region: &str,
        deck: &Deck,
        name: &str,
    ) -> Result<Self, String> {
        if pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()) {
            return Err("请输入 6 位 PIN".into());
        }
        Self::start(
            Ticket::issue(addr, 1),
            region_name(region)?,
            deck,
            None,
            name,
            Some(pin.into()),
        )
    }
    pub fn advertised_addrs(&self) -> Vec<SocketAddr> {
        let mut out = vec![self.address];
        let port = self.address.port();
        if self.address.is_ipv6() {
            let v4 = ticket::advertised(SocketAddr::from(([0, 0, 0, 0], port)));
            if !out.contains(&v4) {
                out.push(v4);
            }
        } else {
            let v6 = ticket::advertised(SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, port)));
            if !v6.ip().is_loopback() && !out.contains(&v6) {
                out.push(v6);
            }
        }
        out
    }
    pub fn latency_ms(&self) -> Option<u32> {
        self.latency.load(Ordering::Relaxed).checked_sub(1)
    }
    fn start(
        ticket: Ticket,
        region: &'static str,
        deck: &Deck,
        room: Option<Room>,
        name: &str,
        pin: Option<String>,
    ) -> Result<Self, String> {
        let nickname = nickname(name);
        let deck = deck.clone();
        let (tx, updates) = mpsc::sync_channel(12);
        let (commands, rx) = mpsc::sync_channel(1);
        let ready = Ready::default();
        let cancel = Arc::new(AtomicBool::new(false));
        let latency = Arc::new(AtomicU32::new(0));
        let peer = Self {
            latency: latency.clone(),
            address: room.as_ref().map_or(ticket.addr, Room::address),
            updates,
            commands,
            ready: ready.clone(),
            cancel: cancel.clone(),
        };
        thread::Builder::new()
            .name("pair-client".into())
            .spawn(move || {
                let result = (|| {
                    let table = Arc::new(Table::load(region)?);
                    table.validate(&deck)?;
                    if cancel.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let invite = if let Some(room) = room {
                        let invite = room.pin.clone().unwrap_or_else(|| room.codes()[1].clone());
                        let stop = cancel.clone();
                        let db = table.clone();
                        let errors = tx.clone();
                        thread::Builder::new()
                            .name("pair-host".into())
                            .spawn(move || {
                                if let Err(e) = room.serve(&db, &stop) {
                                    let _ = errors.try_send(Update::Error(e));
                                }
                            })
                            .map_err(|e| e.to_string())?;
                        Some(invite)
                    } else {
                        None
                    };
                    let mut conn = if let Some(pin) = pin {
                        Link::connect_pin(ticket.addr, &pin)?
                    } else {
                        Link::connect(&ticket)?
                    };
                    let clock = std::time::Instant::now();
                    let mut last_probe = None;
                    conn.send(&Join {
                        region: region.to_owned(),
                        cards: table.cards.clone(),
                        nickname,
                        deck,
                    })?;
                    let mut expected = 0;
                    let mut waiting = false;
                    while !cancel.load(Ordering::Acquire) {
                        if let Ok(cmd) = rx.try_recv() {
                            conn.send(&cmd)?;
                        }
                        let now = clock.elapsed().as_millis() as u64;
                        if expected > 0 && last_probe.is_none_or(|t| now >= t + 1500) {
                            conn.send(&Input::Probe(now))?;
                            last_probe = Some(now);
                        }
                        let Some(msg) = conn.poll(wire::FRAME_LIMIT)? else {
                            continue;
                        };
                        let mut done = false;
                        let update = match msg {
                            Output::Waiting if !waiting && expected == 0 => {
                                waiting = true;
                                invite.clone().map_or(Update::Waiting, Update::Pair)
                            }
                            Output::Frame(frame) if waiting => {
                                check::frame(&frame, expected, table.catalog.cards.len())?;
                                expected += 1;
                                done = !frame.frame.view["outcome"].is_null();
                                *ready.lock().unwrap() =
                                    (!done).then_some((frame.revision, frame.frame.labels.len()));
                                Update::Frame(frame)
                            }
                            Output::Error(e) => return Err(e.chars().take(200).collect()),
                            Output::Echo(t) if last_probe == Some(t) => {
                                latency.store(
                                    (clock.elapsed().as_millis() as u64 - t) as u32 + 1,
                                    Ordering::Relaxed,
                                );
                                continue;
                            }
                            Output::Echo(_) => continue,
                            Output::Ping => {
                                conn.send(&Input::Pong)?;
                                continue;
                            }
                            _ => return Err("联机协议错误".to_string()),
                        };
                        if tx.send(update).is_err() || done {
                            break;
                        }
                    }
                    Ok(())
                })();
                *ready.lock().unwrap() = None;
                if let Err(e) = result {
                    let _ = tx.send(Update::Error(e));
                    cancel.store(true, Ordering::Release);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(peer)
    }

    pub fn poll(&self) -> Option<Update> {
        self.updates.try_recv().ok()
    }

    /// None is an explicit concession, never an automatic end of turn.
    pub fn submit(&self, revision: usize, choice: Option<usize>) -> Result<(), String> {
        let mut ready = self.ready.lock().unwrap();
        let (shown, n) = ready.ok_or("正在等待服务器确认")?;
        if revision != shown || choice.is_some_and(|i| i >= n) {
            return Err("当前不是你的行动，或局面已更新".into());
        }
        let cmd = match choice {
            Some(index) => Input::Act { revision, index },
            None => Input::Concede { revision },
        };
        self.commands.try_send(cmd).map_err(|_| "未能提交操作")?;
        *ready = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
