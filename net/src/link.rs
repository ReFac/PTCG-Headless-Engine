//! Shareable deep links (`ptcg://join?...`) supporting IPv4, IPv6 (`[::1]:port`),
//! PIN rooms, and capability tickets.
use crate::{region_name, ticket::Ticket};
use std::net::SocketAddr;

const SCHEME: &str = "ptcg://join?";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invite {
    Pin {
        addr: SocketAddr,
        pin: String,
        region: Option<&'static str>,
    },
    Ticket {
        code: String,
        region: Option<&'static str>,
    },
}

pub fn format_invite(addr: SocketAddr, pin: &str, region: &str) -> String {
    format!("{SCHEME}addr={addr}&pin={pin}&region={region}")
}

pub fn format_ticket_invite(code: &str, region: &str) -> String {
    format!("{SCHEME}ticket={code}&region={region}")
}

fn decode_percent(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Accept a `ptcg://join?...` link or a bare `P1-...` ticket string.
pub fn parse_invite(raw: &str) -> Result<Invite, String> {
    let s = raw.trim();
    if s.starts_with("P1-") {
        Ticket::parse(s)?;
        return Ok(Invite::Ticket {
            code: s.to_owned(),
            region: None,
        });
    }
    let query = s
        .strip_prefix("ptcg://join?")
        .or_else(|| s.strip_prefix("ptcg://join/?"))
        .or_else(|| s.strip_prefix("PTCG://join?"))
        .ok_or("无效的联机链接，应以 ptcg://join? 开头")?;
    let mut addr: Option<SocketAddr> = None;
    let mut pin: Option<String> = None;
    let mut ticket: Option<String> = None;
    let mut region: Option<&'static str> = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let Some((k, v)) = pair.split_once('=') else {
            return Err("联机链接参数格式无效".into());
        };
        let value = decode_percent(v.trim());
        match k.trim() {
            "addr" => {
                let parsed: SocketAddr = value
                    .parse()
                    .map_err(|_| "联机链接中的地址无效（IPv6 请使用 [地址]:端口）")?;
                if parsed.port() == 0 || parsed.ip().is_unspecified() || parsed.ip().is_multicast()
                {
                    return Err("联机链接中的地址不可用".into());
                }
                addr = Some(parsed);
            }
            "pin" => {
                if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("联机链接中的 PIN 必须是 6 位数字".into());
                }
                pin = Some(value);
            }
            "ticket" | "code" => {
                Ticket::parse(&value)?;
                ticket = Some(value);
            }
            "region" => {
                region = Some(region_name(&value)?);
            }
            _ => {}
        }
    }
    if let Some(code) = ticket {
        return Ok(Invite::Ticket { code, region });
    }
    match (addr, pin) {
        (Some(addr), Some(pin)) => Ok(Invite::Pin { addr, pin, region }),
        _ => Err("联机链接缺少地址或 PIN".into()),
    }
}
