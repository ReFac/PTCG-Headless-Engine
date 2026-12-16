//! A capability for exactly one seat. Never derive Debug or log the secret.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::{rngs::OsRng, RngCore};
use std::net::{IpAddr, SocketAddr, UdpSocket};

const PREFIX: &str = "P1-";
const INVALID: &str = "无效的配对码，请完整复制房主提供的代码";

pub(crate) struct Ticket {
    pub addr: SocketAddr,
    pub seat: usize,
    pub key: [u8; 32],
}

impl Ticket {
    pub fn issue(addr: SocketAddr, seat: usize) -> Self {
        let mut key = [0; 32];
        OsRng.fill_bytes(&mut key);
        Self { addr, seat, key }
    }

    pub fn encode(&self) -> String {
        let mut bytes = vec![self.seat as u8];
        bytes.extend_from_slice(&self.key);
        bytes.extend_from_slice(&self.addr.port().to_be_bytes());
        match self.addr.ip() {
            IpAddr::V4(ip) => bytes.extend_from_slice(&ip.octets()),
            IpAddr::V6(ip) => bytes.extend_from_slice(&ip.octets()),
        }
        format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let data = s.trim().strip_prefix(PREFIX).ok_or(INVALID)?;
        if !matches!(data.len(), 52 | 68) {
            return Err(INVALID.into());
        }
        let bytes = URL_SAFE_NO_PAD.decode(data).map_err(|_| INVALID)?;
        let ip = match &bytes[35..] {
            v4 if v4.len() == 4 => IpAddr::from(<[u8; 4]>::try_from(v4).unwrap()),
            v6 if v6.len() == 16 => IpAddr::from(<[u8; 16]>::try_from(v6).unwrap()),
            _ => return Err(INVALID.into()),
        };
        let port = u16::from_be_bytes([bytes[33], bytes[34]]);
        let seat = usize::from(bytes[0]);
        if seat > 1 || port == 0 || ip.is_unspecified() || ip.is_multicast() {
            return Err(INVALID.into());
        }
        Ok(Self {
            addr: SocketAddr::new(ip, port),
            key: bytes[1..33].try_into().unwrap(),
            seat,
        })
    }
}

pub(crate) fn advertised(bound: SocketAddr) -> SocketAddr {
    if !bound.ip().is_unspecified() {
        return bound;
    }
    // Ask the routing table which source address it would choose. No packet
    // is sent. Use loopback only on machines without a default route.
    let v4 = bound.is_ipv4();
    let ip = (|| {
        let s = UdpSocket::bind(if v4 { "0.0.0.0:0" } else { "[::]:0" })?;
        s.connect(if v4 { "192.0.2.1:9" } else { "[2001:db8::1]:9" })?;
        s.local_addr().map(|a| a.ip())
    })()
    .unwrap_or_else(|_| {
        if v4 {
            IpAddr::from([127, 0, 0, 1])
        } else {
            IpAddr::from(std::net::Ipv6Addr::LOCALHOST)
        }
    });
    SocketAddr::new(ip, bound.port())
}
