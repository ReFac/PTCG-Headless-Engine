use super::*;
use rand::{rngs::OsRng, RngCore};
use serde_json::{json, Value};
use std::{fs, net::TcpListener, path::PathBuf, time::Duration};

const LOCAL: SocketAddr = SocketAddr::V4(std::net::SocketAddrV4::new(
    std::net::Ipv4Addr::LOCALHOST,
    0,
));
struct Temp(PathBuf);
impl Temp {
    fn create() -> Self {
        let path = std::env::temp_dir().join(format!("pair-test-{:016x}", OsRng.next_u64()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn deck(i: usize) -> Deck {
    let path = cardlab::library::project_root().join(format!("decks/fuzhou/{i:02}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn invite_is_seat_specific_and_supports_both_ip_families() {
    for addr in ["127.0.0.1:3141", "[::1]:9876"] {
        let ticket = Ticket::issue(addr.parse().unwrap(), 1);
        let parsed = Ticket::parse(&format!(" {}\n", ticket.encode())).unwrap();
        assert_eq!(parsed.addr, ticket.addr);
        assert_eq!(parsed.seat, 1);
        assert!(parsed.key == ticket.key);
    }
    assert!(Ticket::parse("P1-bad").is_err());
    assert!(Ticket::parse(&Ticket::issue(LOCAL, 1).encode()).is_err());
    let room = Room::bind("en", LOCAL, None, Path::new(".")).unwrap();
    let [a, b] = room.codes();
    assert_ne!(a, b);
}

#[test]
fn transport_fragments_large_frames_and_caps_incoming_bytes() {
    let socket = TcpListener::bind(LOCAL).unwrap();
    let tickets = std::array::from_fn(|i| Ticket::issue(socket.local_addr().unwrap(), i));
    let client = Ticket::parse(&tickets[1].encode()).unwrap();
    let writer = thread::spawn(move || {
        let mut link = Link::connect(&client).unwrap();
        link.send(&"x".repeat(180_000)).unwrap();
        link.send(&"bad length").unwrap();
    });
    let (seat, mut link) = Link::accept(socket.accept().unwrap().0, &tickets).unwrap();
    assert_eq!(seat, 1);
    let text: String = link.read(wire::FRAME_LIMIT).unwrap();
    assert_eq!(text, "x".repeat(180_000));
    assert!(link.read::<String>(3).is_err());
    writer.join().unwrap();
}

#[test]
fn rejected_joins_do_not_occupy_a_seat_and_disconnect_is_not_a_training_win() {
    let temp = Temp::create();
    let room = Room::bind("zh-CN", LOCAL, None, &temp.0).unwrap();
    let tickets = room.codes().map(|s| Ticket::parse(&s).unwrap());
    let table = Table::load("zh-CN").unwrap();
    let mut join = Join {
        nickname: String::new(),
        region: "zh-CN".to_owned(),
        cards: table.cards.clone(),
        deck: deck(1),
    };
    let server = thread::spawn(move || room.serve(&table, &AtomicBool::new(false)));
    let connect = |i: usize, msg: &Join| {
        let mut link = Link::connect(&tickets[i]).unwrap();
        link.send(msg).unwrap();
        let reply = link.read::<Output>(4096).unwrap();
        (link, reply)
    };
    let mut wrong = Ticket::parse(&tickets[0].encode()).unwrap();
    wrong.key[0] ^= 1;
    assert!(Link::connect(&wrong).is_err());
    join.region = "en".into();
    assert!(matches!(connect(0, &join).1, Output::Error(_)));
    join.region = "zh-CN".into();
    let real = std::mem::take(&mut join.cards);
    assert!(matches!(connect(0, &join).1, Output::Error(_)));
    join.cards = real;
    join.deck.insert("invalid".into(), usize::MAX);
    assert!(matches!(connect(0, &join).1, Output::Error(_)));
    join.deck = deck(1);
    let (mut a, reply) = connect(0, &join);
    assert!(matches!(reply, Output::Waiting));
    assert!(matches!(connect(0, &join).1, Output::Error(_)));
    let (mut b, reply) = connect(1, &join);
    assert!(matches!(reply, Output::Waiting));
    for peer in [&mut a, &mut b] {
        let Output::Frame(mut view) = peer.read(wire::FRAME_LIMIT).unwrap() else {
            panic!()
        };
        assert_eq!(view.revision, 0);
        view.frame.view["hand"] = json!([usize::MAX]);
        assert!(check::frame(&view, 0, 6000).is_err());
    }
    drop(b);
    assert!(server.join().unwrap().is_err());
    let path = fs::read_dir(&temp.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.lines().last().unwrap().contains("\"abort\""));
    assert!(records::export(&path, &temp.0.join("rejected")).is_err());
}

fn wait(peer: &Peer) -> Update {
    match peer.updates.recv_timeout(Duration::from_secs(20)).unwrap() {
        Update::Error(e) => panic!("{e}"),
        update => update,
    }
}

#[test]
fn opening_call_is_mirrored_and_reveals_no_seed() {
    let temp = Temp::create();
    let mut room = Room::bind("zh-CN", LOCAL, None, &temp.0).unwrap();
    room.host_heads = Some(false);
    let host = Peer::start(
        room.local_ticket().unwrap(),
        "zh-CN",
        &deck(1),
        Some(room),
        "Ray 01",
        None,
    )
    .unwrap();
    let Update::Pair(code) = wait(&host) else {
        panic!()
    };
    let guest = Peer::join_named(&code, "zh-CN", &deck(2), " 星辰\n ").unwrap();
    assert!(matches!(wait(&guest), Update::Waiting));
    let views = [&host, &guest].map(|p| {
        let Update::Frame(frame) = wait(p) else {
            panic!()
        };
        frame.frame.view
    });
    assert_eq!(views[0]["called_heads"], false);
    assert_eq!(views[0]["players"], serde_json::json!(["Ray 01", "星辰"]));
    assert_eq!(views[1]["players"], serde_json::json!(["星辰", "Ray 01"]));
    assert_eq!(views[1]["called_heads"], true);
    assert_eq!(views[0]["roll_style"], views[1]["roll_style"]);
    assert!(views[0]["roll_style"].is_number());
    assert_ne!(views[0]["actor"], views[1]["actor"]);
    assert!(views.iter().all(|v| v.get("seed").is_none()));
}

#[test]
fn two_clients_play_and_export_only_the_accepted_decision() {
    let temp = Temp::create();
    let a = Peer::host_at("zh-CN", &deck(1), &temp.0, LOCAL, None).unwrap();
    let Update::Pair(code) = wait(&a) else {
        panic!()
    };
    let b = Peer::join(&code, "zh-CN", &deck(2)).unwrap();
    assert!(matches!(wait(&b), Update::Waiting));
    let clients = [a, b];
    let receive = |rev| {
        clients.each_ref().map(|p| {
            let Update::Frame(frame) = wait(p) else {
                panic!()
            };
            assert_eq!(frame.revision, rev);
            assert_eq!(frame.frame.view["viewer"], 0);
            frame
        })
    };
    let initial = receive(0);
    let actor = initial[0].frame.view["actor"].as_u64().unwrap() as usize;
    let other = 1 - actor;
    assert!(initial[other].frame.labels.is_empty());
    assert!(clients[other].submit(0, Some(0)).is_err());
    assert!(clients[actor].submit(0, Some(usize::MAX)).is_err());
    clients[actor].submit(0, Some(0)).unwrap();
    assert!(clients[actor].submit(0, Some(0)).is_err());
    let dealt = receive(1);
    assert_eq!(dealt[actor].selected, Some(0));
    assert_eq!(dealt[other].selected, None);
    for p in &dealt {
        let v = &p.frame.view;
        assert_eq!(v["hand"].as_array().unwrap().len(), 7);
        assert!(v["boards"][1].get("hand").is_none());
        assert!(v.get("seed").is_none());
    }
    assert!(clients[other].submit(0, None).is_err());
    clients[other].submit(1, None).unwrap();
    let result = receive(2);
    assert_eq!(result[actor].frame.view["outcome"]["winner"], 0);
    assert_eq!(result[other].frame.view["outcome"]["winner"], 1);
    let path = fs::read_dir(&temp.0)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let log = fs::read_to_string(&path).unwrap();
    assert_eq!(log.lines().count(), 4);
    assert!(!log.contains(&code));
    let out = temp.0.join("policy.jsonl");
    assert_eq!(records::export(&path, &out).unwrap(), 1);
    let row: Value = serde_json::from_slice(&fs::read(out).unwrap()).unwrap();
    assert_eq!(row["reward"], 1);
    assert_eq!(row["seat"], actor);
    assert_eq!(row["action_index"], 0);
    assert_eq!(row["action"], row["observation"]["actions"][0]);
    assert!(row.get("seed").is_none() && row.get("decks").is_none());
}

#[test]
fn lan_discovery_pin_rtt_and_expiry() {
    let temp = Temp::create();
    let host = Peer::host_lan("zh-CN", &deck(1), &temp.0, true, "LAN Test", 2).unwrap();
    let Update::Pair(pin) = wait(&host) else {
        panic!()
    };
    assert!(pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit()));
    let rooms = discover("zh-CN").unwrap();
    let r = rooms
        .iter()
        .find(|r| r.addr.port() == host.address.port() && r.name == "LAN Test")
        .unwrap();
    assert_eq!(r.seconds, 2);
    assert!(Peer::join_pin(r.addr, "12345", "zh-CN", &deck(2), "").is_err());
    assert!(Link::connect_pin(r.addr, if pin == "000000" { "000001" } else { "000000" }).is_err());
    let guest = Peer::join_pin(r.addr, &pin, "zh-CN", &deck(2), "Guest").unwrap();
    assert!(matches!(wait(&guest), Update::Waiting));
    for p in [&host, &guest] {
        let Update::Frame(frame) = wait(p) else {
            panic!()
        };
        assert_eq!(frame.frame.view["seconds"], 2);
    }
    for p in [&host, &guest] {
        let Update::Frame(frame) = wait(p) else {
            panic!()
        };
        assert_eq!(frame.frame.view["timed_out"], true);
        assert!(!frame.frame.view["outcome"].is_null());
        assert!(p.latency_ms().is_some());
    }
}

#[test]
fn invite_links_support_ipv4_ipv6_and_tickets() {
    let v4: SocketAddr = "192.168.1.42:48762".parse().unwrap();
    let v6: SocketAddr = "[2001:db8::42]:48762".parse().unwrap();
    for (addr, region) in [(v4, "zh-CN"), (v6, "en")] {
        let url = format_invite(addr, "042199", region);
        assert_eq!(
            parse_invite(&url).unwrap(),
            Invite::Pin {
                addr,
                pin: "042199".into(),
                region: Some(region),
            }
        );
    }
    let encoded_v6 = "ptcg://join?addr=%5B%3A%3A1%5D%3A48762&pin=123456&region=zh-CN";
    assert_eq!(
        parse_invite(encoded_v6).unwrap(),
        Invite::Pin {
            addr: "[::1]:48762".parse().unwrap(),
            pin: "123456".into(),
            region: Some("zh-CN"),
        }
    );
    let ticket = Ticket::issue(v6, 1).encode();
    let t_url = format_ticket_invite(&ticket, "en");
    assert_eq!(
        parse_invite(&t_url).unwrap(),
        Invite::Ticket {
            code: ticket.clone(),
            region: Some("en"),
        }
    );
    assert_eq!(
        parse_invite(&ticket).unwrap(),
        Invite::Ticket {
            code: ticket,
            region: None,
        }
    );
    for bad in [
        "http://example.com",
        "ptcg://join?addr=[::1]:48762&pin=12",
        "ptcg://join?addr=0.0.0.0:1234&pin=123456",
        "ptcg://join?addr=bad&pin=123456",
    ] {
        assert!(parse_invite(bad).is_err(), "expected err for {bad}");
    }
}

#[test]
fn ipv6_loopback_pin_connection_works_when_available() {
    let temp = Temp::create();
    let room = Room::bind(
        "zh-CN",
        SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)),
        None,
        &temp.0,
    )
    .unwrap();
    let port = room.address().port();
    drop(room);
    let _ = port;
    let host = Peer::host_lan("zh-CN", &deck(1), &temp.0, true, "IPv6 Host", 5).unwrap();
    let Update::Pair(pin) = wait(&host) else {
        panic!()
    };
    let v6_addr = SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, host.address.port()));
    let guest_addr = if std::net::TcpStream::connect_timeout(&v6_addr, Duration::from_millis(200)).is_ok() {
        v6_addr
    } else {
        SocketAddr::from(([127, 0, 0, 1], host.address.port()))
    };
    let guest = Peer::join_pin(guest_addr, &pin, "zh-CN", &deck(2), "IPv6 Guest").unwrap();
    assert!(matches!(wait(&guest), Update::Waiting));
    assert!(matches!(wait(&host), Update::Frame(_)));
    assert!(matches!(wait(&guest), Update::Frame(_)));
}
