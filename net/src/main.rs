//! One match per process. Stdout is JSONL, including the two private
//! invitations in serve mode. Do not pipe them to a shared service log.
use ptcg_pair::{records, Peer, Room, Update};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::mpsc,
    thread,
    time::Duration,
};

const USAGE: &str =
    "ptcg-server serve <zh-CN|en> [--listen IP:PORT] [--advertise IP:PORT] [--records DIR]
ptcg-server host <zh-CN|en> <deck.json> [--listen IP:PORT] [--advertise IP:PORT] [--records DIR]
ptcg-server join <zh-CN|en> <deck.json>   (paste the invite on the first line of stdin)
ptcg-server export <private-match.jsonl> <training.jsonl>
ptcg-server annotate <private-match.jsonl> <private-master.json>
Clients accept JSON lines e.g. {\"revision\":0,\"action\":0} or {\"revision\":1,\"concede\":true}.
Both decks, decisions and shuffle seed are saved by the host. Only play with a trusted host.";

fn print_line(v: Value) -> Result<(), String> {
    let mut out = io::stdout().lock();
    writeln!(out, "{v}")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    revision: usize,
    action: Option<usize>,
    concede: Option<bool>,
}

fn submit(peer: &Peer, line: &str) -> Result<(), String> {
    let cmd: Command =
        serde_json::from_str(line).map_err(|_| "expected revision and action or concede")?;
    match (cmd.action, cmd.concede) {
        (Some(i), None) => peer.submit(cmd.revision, Some(i)),
        (None, Some(true)) => peer.submit(cmd.revision, None),
        _ => Err("select exactly one action or concede".into()),
    }
}

fn run_peer(peer: Peer) -> Result<(), String> {
    let (tx, rx) = mpsc::sync_channel(2);
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        while let Some(update) = peer.poll() {
            match update {
                Update::Pair(code) => {
                    print_line(json!({"type":"pair","code":code,"expires_in":600}))?
                }
                Update::Waiting => print_line(json!({"type":"waiting"}))?,
                Update::Error(e) => return Err(e),
                Update::Frame(packet) => {
                    let done = !packet.frame.view["outcome"].is_null();
                    print_line(json!({"type":"frame","state":packet}))?;
                    if done {
                        return Ok(());
                    }
                }
            }
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(line) => {
                if let Err(reason) = submit(&peer, &line) {
                    print_line(json!({"type":"rejected","reason":reason}))?;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => (),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("stdin closed".into()),
        }
    }
}

fn deck(path: &str) -> Result<cardlab::Deck, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    if let [op, src, dst] = &args[..] {
        match op.as_str() {
            "export" | "annotate" => {
                let convert = if op == "export" {
                    records::export
                } else {
                    records::annotate
                };
                let count = convert(Path::new(src), Path::new(dst))?;
                return print_line(
                    json!({"type":op,"decisions":count,"file":dst,"private_replay":op=="annotate"}),
                );
            }
            "join" => {
                let mut code = String::new();
                eprintln!("本局将由房主记录双方套牌和操作。请仅与可信房主联机，输入配对码。");
                io::stdin()
                    .read_line(&mut code)
                    .map_err(|e| e.to_string())?;
                return run_peer(Peer::join(&code, src, &deck(dst)?)?);
            }
            _ => {}
        }
    }
    let (region, local, options) = match &args[..] {
        [op, region, more @ ..] if op == "serve" => (region, None, more),
        [op, region, path, more @ ..] if op == "host" => (region, Some(deck(path)?), more),
        _ => return Err(USAGE.into()),
    };
    let mut listen = SocketAddr::from(([0, 0, 0, 0], 0));
    let mut advertise = None;
    let root = cardlab::library::project_root();
    let mut dir = cardlab::library::user_root(&root).join("recordings");
    for arg in options.chunks(2) {
        match arg {
            [k, v] if k == "--listen" => listen = v.parse().map_err(|_| "bad listen address")?,
            [k, v] if k == "--advertise" => {
                advertise = Some(v.parse().map_err(|_| "bad advertised address")?)
            }
            [k, v] if k == "--records" => dir = PathBuf::from(v),
            _ => return Err(USAGE.into()),
        }
    }
    eprintln!("配对码只交给对应玩家。私密对局记录将写入 {}", dir.display());
    if let Some(deck) = local {
        return run_peer(Peer::host_at(region, &deck, &dir, listen, advertise)?);
    }
    let room = Room::bind(region, listen, advertise, &dir)?;
    print_line(json!({"type":"pair","region":region,"codes":room.codes(),"expires_in":600}))?;
    let path = room.run()?;
    print_line(json!({"type":"complete","file":path}))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
