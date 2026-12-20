//! Short-lived room discovery. Only an address, a sanitized display name and
//! public rules are advertised. The six digits are exchanged out of band.
use super::*;
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    net::{Ipv4Addr, Ipv6Addr, UdpSocket},
    time::{Duration, Instant},
};

const GROUP: Ipv4Addr = Ipv4Addr::new(239, 192, 71, 83);
const GROUP_V6: Ipv6Addr = Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 1);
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

pub(crate) struct Beacon(Vec<UdpSocket>, Vec<u8>);
impl Beacon {
    pub fn bind(addr: SocketAddr, region: &str, name: &str, seconds: u32) -> std::io::Result<Self> {
        let mut sockets = Vec::new();
        if let Ok(sock) = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) {
            let _ = sock.set_reuse_address(true);
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            let _ = sock.set_reuse_port(true);
            if sock
                .bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)).into())
                .is_ok()
            {
                let sock: UdpSocket = sock.into();
                let _ = sock.set_nonblocking(true);
                let _ = sock.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED);
                sockets.push(sock);
            }
        }
        if let Ok(sock) = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP)) {
            let _ = sock.set_only_v6(true);
            let _ = sock.set_reuse_address(true);
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            let _ = sock.set_reuse_port(true);
            if sock
                .bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, PORT)).into())
                .is_ok()
            {
                let sock: UdpSocket = sock.into();
                let _ = sock.set_nonblocking(true);
                let _ = sock.join_multicast_v6(&GROUP_V6, 0);
                sockets.push(sock);
            }
        }
        if sockets.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrNotAvailable,
                "no discovery socket available",
            ));
        }
        let reply = serde_json::to_vec(&Advert {
            port: addr.port(),
            name: nickname(name),
            region: region.into(),
            seconds,
        })?;
        Ok(Self(sockets, reply))
    }
    pub fn answer(&self) {
        let mut buf = [0; 64];
        for sock in &self.0 {
            for _ in 0..12 {
                let Ok((n, to)) = sock.recv_from(&mut buf) else {
                    break;
                };
                if &buf[..n] == QUERY {
                    let _ = sock.send_to(&self.1, to);
                }
            }
        }
    }
}

pub fn discover(region: &str) -> Result<Vec<FoundRoom>, String> {
    let region = region_name(region)?;
    let v4 = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok();
    if let Some(s) = &v4 {
        let _ = s.set_broadcast(true);
        let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
    }
    let v6 = UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).ok();
    if let Some(s) = &v6 {
        let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
    }
    if v4.is_none() && v6.is_none() {
        return Err("无法创建局域网搜索套接字".into());
    }
    let mut rooms = Vec::<FoundRoom>::new();
    for _ in 0..2 {
        if let Some(s) = &v4 {
            for ip in [GROUP, Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
                let _ = s.send_to(QUERY, (ip, PORT));
            }
        }
        if let Some(s) = &v6 {
            for ip in [GROUP_V6, Ipv6Addr::LOCALHOST] {
                let _ = s.send_to(QUERY, (ip, PORT));
            }
        }
        let started = Instant::now();
        let mut buf = [0; 512];
        while started.elapsed() < Duration::from_millis(420) && rooms.len() < 32 {
            for sock in [v4.as_ref(), v6.as_ref()].into_iter().flatten() {
                let Ok((n, from)) = sock.recv_from(&mut buf) else {
                    continue;
                };
                let Ok(ad) = serde_json::from_slice::<Advert>(&buf[..n]) else {
                    continue;
                };
                if ad.port == 0 || ad.region != region || ad.seconds > 600 {
                    continue;
                }
                let mut ip = from.ip();
                if let std::net::IpAddr::V6(addr6) = ip {
                    if let Some(mapped) = addr6.to_ipv4_mapped() {
                        ip = std::net::IpAddr::V4(mapped);
                    }
                }
                let addr = SocketAddr::new(ip, ad.port);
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
    }
    rooms.sort_by_key(|r| r.addr);
    Ok(rooms)
}
