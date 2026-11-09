use super::message;
use crate::address::{ipv4, ipv6};
use crate::wire::{number, text};
use crate::{Dissector, Handoff, NetError, PayloadReason, PortNumber, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// SOCKS over TCP: version 4 and 4a (a request's command, port, address,
/// user id and, for 4a, host name; the reply's status), and version 5 (RFC
/// 1928: the client's offered methods, the server's choice, requests and
/// replies with IPv4, IPv6 or domain addresses) with RFC 1929's username
/// and password. Each segment is one message, a request when it goes to
/// the SOCKS port and a reply when it comes from it; with no ports to say,
/// a request when it reads as one and otherwise a reply. Once a connection is
/// open the proxy relays bytes, so a segment that is no SOCKS message is
/// data.
pub struct Socks;

impl Dissector for Socks {
    fn protocol(&self) -> GrammarName {
        "socks".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        // The ports say which way a segment goes; without them a segment is
        // a request if it reads as one, and otherwise a reply if it reads as
        // one.
        let to_server = unit
            .ports()
            .map(|[source, destination]| destination == SOCKS || source != SOCKS);
        let mark = unit.mark();
        let read = match to_server {
            Some(true) => request(unit, len),
            Some(false) => reply(unit, len),
            None => match request(unit, len) {
                Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
                Err(_) => {
                    unit.rollback(mark);
                    reply(unit, len)
                }
                read => read,
            },
        };
        match read {
            Ok((name, children)) => {
                let msg = message(unit, name, "code:socks", 0..len, &children)?;
                unit.message(msg);
                Ok(Handoff::none())
            }
            Err(NetError::Tree(error)) => Err(NetError::Tree(error)),
            Err(_) => {
                unit.rollback(mark);
                Ok(Handoff::opaque(0..len, PayloadReason::Data))
            }
        }
    }
}

const SOCKS: PortNumber = PortNumber(1080);

type Read = Result<(&'static str, Vec<NodeId>), NetError>;

fn malformed<T>(what: &str) -> Result<T, NetError> {
    Err(NetError::Malformed(format!("not a SOCKS {what}")))
}

fn request(unit: &mut UnitWriter<'_>, len: usize) -> Read {
    let version = unit.u8(0)?;
    let mut nodes = vec![number(unit, "version", 0, 1)?.0];
    match version {
        4 => {
            let command = unit.u8(1)?;
            nodes.push(number(unit, "command", 1, 1)?.0);
            nodes.push(number(unit, "destination_port", 2, 2)?.0);
            let address = unit.slice(4..8)?.to_vec();
            nodes.push(unit.make_field("destination_address", 4..8, ipv4(&address).expect("4"))?);
            let (user, at) = nul_terminated(unit, "user_id", 8, len)?;
            nodes.push(user);
            // SOCKS 4a: an address of 0.0.0.x, x nonzero, means a host name follows.
            let mut end = at;
            if address[..3] == [0, 0, 0] && address[3] != 0 {
                let (host, at) = nul_terminated(unit, "host_name", end, len)?;
                nodes.push(host);
                end = at;
            }
            if end != len {
                return malformed("4 request");
            }
            let name = match command {
                1 => "connect",
                2 => "bind",
                _ => return malformed("4 command"),
            };
            Ok((name, nodes))
        }
        5 => {
            let count = usize::from(unit.u8(1)?);
            if len == 2 + count && count > 0 {
                nodes.push(number(unit, "method_count", 1, 1)?.0);
                for at in 2..len {
                    nodes.push(number(unit, "method", at, 1)?.0);
                }
                return Ok(("greeting", nodes));
            }
            let command = unit.u8(1)?;
            nodes.push(number(unit, "command", 1, 1)?.0);
            nodes.extend(destination(unit, 2, len)?);
            let name = match command {
                1 => "connect",
                2 => "bind",
                3 => "udp_associate",
                _ => return malformed("5 command"),
            };
            Ok((name, nodes))
        }
        1 => {
            let (user, at) = counted(unit, "username", 1, len)?;
            nodes.push(user);
            let (password, at) = counted(unit, "password", at, len)?;
            nodes.push(password);
            if at != len {
                return malformed("authentication request");
            }
            Ok(("authentication_request", nodes))
        }
        _ => malformed("request"),
    }
}

fn reply(unit: &mut UnitWriter<'_>, len: usize) -> Read {
    let version = unit.u8(0)?;
    match (version, len) {
        (0, 8) => {
            let status = unit.u8(1)?;
            if !(90..=93).contains(&status) {
                return malformed("4 status");
            }
            let address = ipv4(unit.slice(4..8)?).expect("4 bytes");
            Ok((
                "reply",
                vec![
                    number(unit, "version", 0, 1)?.0,
                    number(unit, "status", 1, 1)?.0,
                    number(unit, "destination_port", 2, 2)?.0,
                    unit.make_field("destination_address", 4..8, address)?,
                ],
            ))
        }
        (5, 2) => Ok((
            "method_selection",
            vec![
                number(unit, "version", 0, 1)?.0,
                number(unit, "method", 1, 1)?.0,
            ],
        )),
        (1, 2) => Ok((
            "authentication_reply",
            vec![
                number(unit, "version", 0, 1)?.0,
                number(unit, "status", 1, 1)?.0,
            ],
        )),
        (5, _) => {
            let mut nodes = vec![
                number(unit, "version", 0, 1)?.0,
                number(unit, "reply", 1, 1)?.0,
            ];
            nodes.extend(destination(unit, 2, len)?);
            Ok(("reply", nodes))
        }
        _ => malformed("reply"),
    }
}

/// SOCKS 5's reserved byte, address type, address and port from `at`,
/// filling the segment to `len`.
fn destination(unit: &mut UnitWriter<'_>, at: usize, len: usize) -> Result<Vec<NodeId>, NetError> {
    let mut nodes = vec![
        number(unit, "reserved", at, 1)?.0,
        number(unit, "address_type", at + 1, 1)?.0,
    ];
    let start = at + 2;
    let end = match unit.u8(at + 1)? {
        1 => {
            let address = ipv4(unit.slice(start..start + 4)?).expect("4 bytes");
            nodes.push(unit.make_field("address", start..start + 4, address)?);
            start + 4
        }
        4 => {
            let address = ipv6(unit.slice(start..start + 16)?).expect("16 bytes");
            nodes.push(unit.make_field("address", start..start + 16, address)?);
            start + 16
        }
        3 => {
            let (name, end) = counted(unit, "address", start, len)?;
            nodes.push(name);
            end
        }
        _ => return malformed("address type"),
    };
    if end + 2 != len {
        return malformed("5 address");
    }
    nodes.push(number(unit, "port", end, 2)?.0);
    Ok(nodes)
}

/// Text after a one-byte length at `at`, ending by `limit`.
fn counted(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let (length_field, length) = number(unit, "length", at, 1)?;
    let range = at + 1..at + 1 + length as usize;
    if range.end > limit {
        return malformed(name);
    }
    let mut children = vec![length_field];
    if !range.is_empty() {
        children.push(text(unit, "value", range.clone())?);
    }
    Ok((
        crate::wire::group(unit, name, at..range.end, &children)?,
        range.end,
    ))
}

/// Text ending with a NUL, from `at` and by `limit`.
fn nul_terminated(
    unit: &mut UnitWriter<'_>,
    name: &str,
    at: usize,
    limit: usize,
) -> Result<(NodeId, usize), NetError> {
    let rest = unit.slice(at..limit)?;
    let Some(nul) = rest.iter().position(|&byte| byte == 0) else {
        return malformed(name);
    };
    let value: Range<usize> = at..at + nul;
    let value = String::from_utf8_lossy(unit.slice(value)?).into_owned();
    Ok((
        unit.make_field(name, at..at + nul + 1, value)?,
        at + nul + 1,
    ))
}
