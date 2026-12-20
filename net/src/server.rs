use super::*;
use cardlab::client::Duel;
use rand::{rngs::OsRng, RngCore};
use std::{
    io,
    net::{IpAddr, TcpListener},
    path::PathBuf,
    time::{Duration, Instant},
};

const PAIR_LIFETIME: Duration = Duration::from_secs(600);
const PING: Duration = Duration::from_secs(10);

/// One room, two independent capabilities. The listener closes when both
/// seats are filled. Optional LAN discovery stops as soon as both seats are filled.
pub struct Room {
    region: &'static str,
    listener: TcpListener,
    tickets: Arc<[Ticket; 2]>,
    created: Instant,
    directory: PathBuf,
    pub(super) pin: Option<String>,
    pub(super) seconds: u32,
    pub(super) name: String,
    pub(super) host_heads: Option<bool>,
}

fn bind_listener(listen: SocketAddr) -> Result<TcpListener, String> {
    use socket2::{Domain, Protocol, Socket, Type};
    if listen.is_ipv6() && listen.ip().is_unspecified() {
        // Dual-stack IPv6 accepts both IPv4-mapped and native IPv6 clients.
        if let Ok(sock) = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP)) {
            let _ = sock.set_only_v6(false);
            let _ = sock.set_reuse_address(true);
            if sock.bind(&listen.into()).is_ok() && sock.listen(16).is_ok() {
                return Ok(sock.into());
            }
        }
        // Fallback to IPv4-only on kernels with IPv6 disabled.
        let v4 = SocketAddr::from(([0, 0, 0, 0], listen.port()));
        return TcpListener::bind(v4).map_err(|e| format!("无法开启联机端口：{e}"));
    }
    TcpListener::bind(listen).map_err(|e| format!("无法开启联机端口：{e}"))
}

impl Room {
    pub fn bind(
        region: &str,
        listen: SocketAddr,
        advertise: Option<SocketAddr>,
        dir: &Path,
    ) -> Result<Self, String> {
        let region = region_name(region)?;
        let listener = bind_listener(listen)?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let bound = listener.local_addr().map_err(|e| e.to_string())?;
        let addr = advertise.unwrap_or_else(|| ticket::advertised(bound));
        if addr.port() == 0 || addr.ip().is_unspecified() || addr.ip().is_multicast() {
            return Err("请提供可访问的地址和端口".into());
        }
        let tickets = Arc::new(std::array::from_fn(|i| Ticket::issue(addr, i)));
        Ok(Self {
            listener,
            region,
            tickets,
            directory: dir.into(),
            pin: None,
            seconds: 0,
            name: String::new(),
            host_heads: None,
            created: Instant::now(),
        })
    }

    pub(super) fn address(&self) -> SocketAddr {
        self.tickets[1].addr
    }

    pub fn codes(&self) -> [String; 2] {
        self.tickets.each_ref().map(Ticket::encode)
    }

    pub(crate) fn local_ticket(&self) -> Result<Ticket, String> {
        let mut ticket = Ticket::parse(&self.codes()[0])?;
        let mut local = self.listener.local_addr().map_err(|e| e.to_string())?;
        if local.ip().is_unspecified() {
            local.set_ip(if local.is_ipv4() {
                IpAddr::from([127, 0, 0, 1])
            } else {
                IpAddr::from(std::net::Ipv6Addr::LOCALHOST)
            });
        }
        ticket.addr = local;
        Ok(ticket)
    }

    pub fn run(self) -> Result<PathBuf, String> {
        let table = Table::load(self.region)?;
        self.serve(&table, &AtomicBool::new(false))
    }

    fn pair(
        &self,
        table: &Table,
        cancel: &AtomicBool,
    ) -> Result<[(Link, Deck, String); 2], String> {
        let beacon = self.pin.as_ref().and_then(|_| {
            lan::Beacon::bind(self.address(), self.region, &self.name, self.seconds).ok()
        });
        let attempts = Arc::new(std::sync::atomic::AtomicUsize::default());
        let mut seats: [Option<(Link, Deck, String)>; 2] = [None, None];
        let (tx, rx) = mpsc::sync_channel(6);
        let mut pending: Vec<thread::JoinHandle<()>> = Vec::new();
        let mut ping = Instant::now();
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("已取消配对".into());
            }
            if self.created.elapsed() > PAIR_LIFETIME {
                return Err("配对码已过期，请重新开房".into());
            }
            if let Some(beacon) = &beacon {
                beacon.answer();
            }
            if attempts.load(Ordering::Relaxed) > 8 {
                return Err("PIN 尝试次数过多，请重新开房".into());
            }
            pending.retain(|t| !t.is_finished());
            if pending.len() < 6 {
                match self.listener.accept() {
                    Ok((s, _)) => {
                        let pin = self.pin.clone();
                        let attempts = attempts.clone();
                        let tickets = self.tickets.clone();
                        let tx = tx.clone();
                        // A slow or unauthenticated connection never reserves a seat.
                        pending.push(thread::spawn(move || {
                            if let Ok((seat, mut link)) = Link::accept_room(
                                s,
                                &tickets,
                                pin.as_deref().map(|p| (p, &*attempts)),
                            ) {
                                if let Ok(join) = link.read::<Join>(wire::JOIN_LIMIT) {
                                    let _ = tx.try_send((seat, link, join));
                                }
                            }
                        }));
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                    Err(e) => return Err(e.to_string()),
                }
            }
            if let Ok((seat, mut link, join)) = rx.recv_timeout(Duration::from_millis(20)) {
                let error = if seats[seat].is_some() {
                    Some("此席位已有人使用")
                } else if join.region != self.region {
                    Some("双方须使用相同语言的标准环境")
                } else if join.cards != table.cards {
                    Some("双方卡库版本不一致")
                } else if table.validate(&join.deck).is_err() {
                    Some("套牌未通过标准环境校验")
                } else {
                    None
                };
                if let Some(e) = error {
                    let _ = link.send(&Output::Error(e.to_string()));
                } else if link.send(&Output::Waiting).is_ok() {
                    seats[seat] = Some((link, join.deck, nickname(&join.nickname)));
                }
            }
            if seats.iter().all(Option::is_some) {
                return Ok(seats.map(Option::unwrap));
            }
            for (link, _, _) in seats.iter_mut().flatten() {
                if let Some(msg) = link.poll::<Input>(512)? {
                    if !matches!(msg, Input::Pong) {
                        return Err("对局尚未开始".into());
                    }
                }
                if ping.elapsed() >= PING {
                    link.send(&Output::Ping)?;
                    ping = Instant::now();
                }
            }
        }
    }

    pub(super) fn serve(self, table: &Table, cancel: &AtomicBool) -> Result<PathBuf, String> {
        let [(a, left, one), (b, right, two)] = self.pair(table, cancel)?;
        drop(self.listener);
        let mut links = [a, b];
        let seed = OsRng.next_u64();
        let decks = [&left, &right];
        let mut game = Duel::new(&table.catalog, decks, seed)?;
        let mut log =
            match records::Recorder::new(&self.directory, self.region, &table.catalog, decks, seed)
            {
                Ok(log) => log,
                Err(e) => {
                    for link in &mut links {
                        let _ = link.send(&Output::Error(
                            "服务器无法创建对局记录，请检查保存目录".to_owned(),
                        ));
                    }
                    return Err(e);
                }
            };
        // Pick a public die face of the correct parity from an independent
        // stream. The random order chooser and recorded shuffle are unchanged.
        let opening = self.host_heads.map(|heads| (heads, OsRng.next_u32()));
        let result = play(
            &mut game,
            &mut links,
            &mut log,
            cancel,
            opening,
            [one, two],
            self.seconds,
        );
        if result.is_err() && !log.is_finished() {
            log.abort(if cancel.load(Ordering::Acquire) {
                "shutdown"
            } else {
                "disconnect"
            })?;
        }
        result?;
        Ok(log.path().to_owned())
    }
}

fn play(
    game: &mut Duel<'_>,
    links: &mut [Link; 2],
    log: &mut records::Recorder,
    cancel: &AtomicBool,
    opening: Option<(bool, u32)>,
    players: [String; 2],
    seconds: u32,
) -> Result<(), String> {
    let mut ping = Instant::now();
    let mut timeout = false;
    loop {
        // Only send each seat its own projection. Try both sends on the last
        // step even if one peer exits while its final frame is in flight.
        let mut sent = Ok(());
        let mut actions = [0; 2];
        for (seat, link) in links.iter_mut().enumerate() {
            let mut frame = game.frame(seat);
            if seconds > 0 {
                frame.frame.view["seconds"] = seconds.into();
                frame.frame.view["timed_out"] = timeout.into();
            }
            if frame.revision == 0 {
                frame.frame.view["players"] = serde_json::json!([players[seat], players[1 - seat]]);
            }
            if let (0, Some((heads, style))) = (frame.revision, opening) {
                frame.frame.view["called_heads"] = (heads == (seat == 0)).into();
                frame.frame.view["roll_style"] = style.into();
            }
            actions[seat] = frame.frame.labels.len();
            sent = sent.and(link.send(&Output::Frame(Box::new(frame))));
        }
        if game.ended() {
            return Ok(());
        }
        sent?;
        let start = Instant::now();
        'next: loop {
            if seconds > 0 && start.elapsed() >= Duration::from_secs(seconds as u64) {
                timeout = true;
                log.apply(game, game.actor(), game.revision(), None)?;
                break 'next;
            }
            if cancel.load(Ordering::Acquire) {
                return Err("房主已离开".into());
            }
            if ping.elapsed() >= PING {
                for link in &mut *links {
                    link.send(&Output::Ping)?;
                }
                ping = Instant::now();
            }
            for (seat, link) in links.iter_mut().enumerate() {
                let (revision, choice) = match link.poll::<Input>(512)? {
                    Some(Input::Probe(n)) => {
                        link.send(&Output::Echo(n))?;
                        continue;
                    }
                    None | Some(Input::Pong) => continue,
                    Some(Input::Act { revision, index }) => (revision, Some(index)),
                    Some(Input::Concede { revision }) => (revision, None),
                };
                if revision != game.revision() || (choice.is_some() && seat != game.actor()) {
                    continue;
                }
                if choice.is_some_and(|i| i >= actions[seat]) {
                    continue;
                }
                log.apply(game, seat, revision, choice)?;
                break 'next;
            }
        }
    }
}
