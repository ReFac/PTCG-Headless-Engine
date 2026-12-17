//! Short-lived room discovery. Only an address, a sanitized display name and
//! public rules are advertised. The six digits are exchanged out of band.
use super::*;
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    net::{Ipv4Addr, UdpSocket},
    time::{Duration, Instant},
};

const GROUP: Ipv4Addr = Ipv4Addr::new(239, 192, 71, 83);
const PORT: u16 = 48761;
const QUERY: &[u8] = b"PTCG-headless/discover/1";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Advert {
    port: u16,
    name: String,
    region: String,
    seconds: u32,
}
#[derive(Clone, Debug)]
pub struct FoundRoom {
    pub addr: SocketAddr,
    pub name: String,
    pub seconds: u32,
}

pub(crate) struct Beacon(UdpSocket, Vec<u8>);
impl Beacon {
    pub fn bind(addr: SocketAddr, region: &str, name: &str, seconds: u32) -> std::io::Result<Self> {
        let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        sock.set_reuse_address(true)?;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        sock.set_reuse_port(true)?;
        sock.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)).into())?;
        let sock: UdpSocket = sock.into();
        sock.set_nonblocking(true)?;
        let _ = sock.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED);
        let reply = serde_json::to_vec(&Advert {
            port: addr.port(),
            name: nickname(name),
            region: region.into(),
            seconds,
        })?;
        Ok(Self(sock, reply))
    }
    pub fn answer(&self) {
        let mut buf = [0; 64];
        for _ in 0..12 {
            let Ok((n, to)) = self.0.recv_from(&mut buf) else {
                break;
            };
            if &buf[..n] == QUERY {
                let _ = self.0.send_to(&self.1, to);
            }
        }
    }
}

pub fn discover(region: &str) -> Result<Vec<FoundRoom>, String> {
    let region = region_name(region)?;
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
    let _ = sock.set_broadcast(true);
    sock.set_read_timeout(Some(Duration::from_millis(75)))
        .map_err(|e| e.to_string())?;
    let mut rooms = Vec::<FoundRoom>::new();
    for _ in 0..2 {
        for ip in [GROUP, Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
            let _ = sock.send_to(QUERY, (ip, PORT));
        }
        let started = Instant::now();
        let mut buf = [0; 512];
        while started.elapsed() < Duration::from_millis(460) && rooms.len() < 32 {
            let Ok((n, from)) = sock.recv_from(&mut buf) else {
                continue;
            };
            let Ok(ad) = serde_json::from_slice::<Advert>(&buf[..n]) else {
                continue;
            };
            if ad.port == 0 || ad.region != region || ad.seconds > 600 {
                continue;
            }
            let addr = SocketAddr::new(from.ip(), ad.port);
            let name = nickname(&ad.name);
            if rooms.iter().any(|r| {
                r.addr == addr
                    || (r.addr.port() == ad.port
                        && r.name == name
                        && (addr.ip().is_loopback() || r.addr.ip().is_loopback()))
            }) {
                continue;
            }
            rooms.push(FoundRoom {
                addr,
                name,
                seconds: ad.seconds,
            });
        }
    }
    rooms.sort_by_key(|r| r.addr);
    Ok(rooms)
}
