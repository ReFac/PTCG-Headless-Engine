//! A connection is authenticated before either peer sends a deck. Each
//! encrypted fragment carries its own authenticated end-of-message marker.
use crate::ticket::Ticket;
use serde::{de::DeserializeOwned, Serialize};
use snow::{Builder, TransportState};
use std::{
    io::{self, Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(16);
const TRANSFER: Duration = Duration::from_secs(6);
const PART: usize = 60_000;
pub const FRAME_LIMIT: usize = 2 * 1024 * 1024;
pub const JOIN_LIMIT: usize = 16 * 1024;
const BAD: &str = "配对验证失败，或对方发送了无效消息";
const LOST: &str = "连接已中断";
pub(crate) struct Link {
    socket: TcpStream,
    cipher: TransportState,
    last_seen: Instant,
}

fn receive(s: &mut TcpStream, mut buf: &mut [u8], deadline: Instant) -> Result<(), String> {
    while !buf.is_empty() {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or(LOST)?;
        s.set_read_timeout(Some(timeout)).map_err(|_| LOST)?;
        let n = s.read(buf).map_err(|_| LOST)?;
        if n == 0 {
            return Err(LOST.into());
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

impl Link {
    pub fn connect(ticket: &Ticket) -> Result<Self, String> {
        let mut s = TcpStream::connect_timeout(&ticket.addr, TRANSFER)
            .map_err(|_| "无法直连房主，请检查配对码、网络和监听端口")?;
        s.write_all(&[ticket.seat as u8]).map_err(|_| LOST)?;
        Self::handshake(s, ticket, true)
    }

    fn pin_handshake(mut s: TcpStream, pin: &str, guest: bool) -> Result<Self, String> {
        use spake2::{Ed25519Group, Identity, Password, Spake2};
        s.set_nodelay(true).map_err(|_| LOST)?;
        s.set_write_timeout(Some(TRANSFER)).map_err(|_| LOST)?;
        let pw = Password::new(pin.as_bytes());
        let a = Identity::new(b"PTCG-headless/guest/1");
        let b = Identity::new(b"PTCG-headless/host/1");
        let (state, msg) = if guest {
            Spake2::<Ed25519Group>::start_a(&pw, &a, &b)
        } else {
            Spake2::<Ed25519Group>::start_b(&pw, &a, &b)
        };
        s.write_all(&msg).map_err(|_| LOST)?;
        let mut other = vec![0; msg.len()];
        receive(&mut s, &mut other, Instant::now() + TRANSFER)?;
        let key = state
            .finish(&other)
            .map_err(|_| BAD)?
            .try_into()
            .map_err(|_| BAD)?;
        let ticket = Ticket {
            seat: 1,
            key,
            addr: s.peer_addr().map_err(|_| LOST)?,
        };
        Self::handshake(s, &ticket, guest)
    }
    pub fn connect_pin(addr: std::net::SocketAddr, pin: &str) -> Result<Self, String> {
        let mut s = TcpStream::connect_timeout(&addr, TRANSFER)
            .map_err(|_| "无法直连房主，请检查配对码、网络和监听端口")?;
        s.write_all(&[2]).map_err(|_| LOST)?;
        Self::pin_handshake(s, pin, true)
    }
    #[cfg(test)]
    pub fn accept(s: TcpStream, tickets: &[Ticket; 2]) -> Result<(usize, Self), String> {
        Self::accept_room(s, tickets, None)
    }
    pub fn accept_room(
        mut s: TcpStream,
        tickets: &[Ticket; 2],
        pin: Option<(&str, &std::sync::atomic::AtomicUsize)>,
    ) -> Result<(usize, Self), String> {
        // Accepted sockets may inherit O_NONBLOCK on BSD-derived systems.
        s.set_nonblocking(false).map_err(|_| LOST)?;
        let mut seat = [0];
        receive(&mut s, &mut seat, Instant::now() + TRANSFER)?;
        let i = usize::from(seat[0]);
        if let Some((digits, tries)) = pin {
            if i == 2 && tries.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 8 {
                return Ok((1, Self::pin_handshake(s, digits, false)?));
            }
            if i != 0 {
                return Err(BAD.into());
            }
        }
        let ticket = tickets.get(i).ok_or(BAD)?;
        Ok((i, Self::handshake(s, ticket, false)?))
    }

    fn handshake(mut s: TcpStream, ticket: &Ticket, initiator: bool) -> Result<Self, String> {
        s.set_nodelay(true).map_err(|_| LOST)?;
        s.set_write_timeout(Some(TRANSFER)).map_err(|_| LOST)?;
        let protocol = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s"
            .parse()
            .map_err(|_| BAD)?;
        let prologue = format!("PTCG-headless/pair/v1/{}", ticket.seat);
        let builder = Builder::new(protocol)
            .prologue(prologue.as_bytes())
            .map_err(|_| BAD)?
            .psk(0, &ticket.key)
            .map_err(|_| BAD)?;
        let mut state = if initiator {
            builder.build_initiator()
        } else {
            builder.build_responder()
        }
        .map_err(|_| BAD)?;
        // NNpsk0 with empty payloads: 32-byte ephemeral + 16-byte tag.
        let mut packet = [0u8; 48];
        for send in [initiator, !initiator] {
            if send {
                let n = state.write_message(&[], &mut packet).map_err(|_| BAD)?;
                s.write_all(&packet[..n]).map_err(|_| LOST)?;
            } else {
                receive(&mut s, &mut packet, Instant::now() + TRANSFER).map_err(|_| BAD)?;
                state.read_message(&packet, &mut [0; 48]).map_err(|_| BAD)?;
            }
        }
        Ok(Self {
            socket: s,
            cipher: state.into_transport_mode().map_err(|_| BAD)?,
            last_seen: Instant::now(),
        })
    }

    pub fn send(&mut self, msg: &impl Serialize) -> Result<(), String> {
        let raw = serde_json::to_vec(msg).map_err(|_| BAD)?;
        if raw.len() > FRAME_LIMIT {
            return Err("消息过大".into());
        }
        let mut buf = vec![0; raw.len().min(PART) + 19];
        let mut part = Vec::with_capacity(raw.len().min(PART) + 1);
        let mut chunks = raw.chunks(PART).peekable();
        while let Some(chunk) = chunks.next() {
            part.clear();
            part.push(u8::from(chunks.peek().is_none()));
            part.extend_from_slice(chunk);
            let n = self
                .cipher
                .write_message(&part, &mut buf[2..])
                .map_err(|_| BAD)?;
            buf[..2].copy_from_slice(&(n as u16).to_be_bytes());
            self.socket.write_all(&buf[..n + 2]).map_err(|_| LOST)?;
        }
        Ok(())
    }

    pub fn poll<T: DeserializeOwned>(&mut self, limit: usize) -> Result<Option<T>, String> {
        self.socket.set_read_timeout(Some(POLL)).map_err(|_| LOST)?;
        match self.socket.peek(&mut [0]) {
            Ok(0) => return Err(LOST.into()),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) =>
            {
                if self.last_seen.elapsed() > Duration::from_secs(45) {
                    return Err("连接超时".into());
                }
                return Ok(None);
            }
            Err(_) => return Err(LOST.into()),
            Ok(_) => {}
        }
        self.read(limit).map(Some)
    }

    pub fn read<T: DeserializeOwned>(&mut self, limit: usize) -> Result<T, String> {
        let deadline = Instant::now() + TRANSFER;
        let mut raw = Vec::new();
        loop {
            let mut header = [0; 2];
            receive(&mut self.socket, &mut header, deadline)?;
            let n = u16::from_be_bytes(header) as usize;
            if !(18..=PART + 17).contains(&n) || raw.len() + n - 17 > limit {
                return Err(BAD.into());
            }
            let mut buf = vec![0; n];
            receive(&mut self.socket, &mut buf, deadline)?;
            let mut part = vec![0; n];
            let len = self.cipher.read_message(&buf, &mut part).map_err(|_| BAD)?;
            raw.extend_from_slice(&part[1..len]);
            match part[0] {
                1 => break,
                0 if len == PART + 1 => (),
                _ => return Err(BAD.into()),
            }
        }
        self.last_seen = Instant::now();
        serde_json::from_slice(&raw).map_err(|_| BAD.into())
    }
}
