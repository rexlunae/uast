use crate::address::{hex, ipv4, mac};
use crate::{Dissector, Handoff, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId};

/// DHCP (RFC 2131) and the obsolete BOOTP (RFC 951) it extends: a fixed
/// 236-byte message — operation, hardware type and length, hops, a
/// transaction id, seconds, flags, four addresses, the client's hardware
/// address, a server name and a boot file — then, after the magic cookie,
/// options. A message without the cookie is BOOTP, whose last 64 bytes are a
/// vendor area kept as hex.
///
/// Options are read by code where their meaning is fixed: the message type,
/// addresses and lists of addresses, lease times, names, and the parameter
/// request list.
pub struct Dhcp {
    name: GrammarName,
}

impl Dhcp {
    /// DHCP and BOOTP.
    pub fn all() -> [Self; 2] {
        ["dhcp", "bootp"].map(|name| Self {
            name: name.parse().expect("listed"),
        })
    }
}

const COOKIE: [u8; 4] = [99, 130, 83, 99];

impl Dissector for Dhcp {
    fn protocol(&self) -> GrammarName {
        self.name
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let op = unit.u8(0)?;
        if !(1..=2).contains(&op) {
            return Err(NetError::Malformed(format!("BOOTP op {op}")));
        }
        unit.field("op", 0..1, op)?;
        unit.field("htype", 1..2, unit.u8(1)?)?;
        let hlen = usize::from(unit.u8(2)?);
        unit.field("hlen", 2..3, hlen as u64)?;
        unit.field("hops", 3..4, unit.u8(3)?)?;
        unit.field("xid", 4..8, unit.u32(4)?)?;
        unit.field("secs", 8..10, unit.u16(8)?)?;
        unit.field("flags", 10..12, unit.u16(10)?)?;
        for (index, name) in ["ciaddr", "yiaddr", "siaddr", "giaddr"]
            .into_iter()
            .enumerate()
        {
            let at = 12 + index * 4;
            unit.field(
                name,
                at..at + 4,
                ipv4(unit.slice(at..at + 4)?).expect("4 bytes"),
            )?;
        }
        let used = hlen.min(16);
        unit.field("chaddr", 28..28 + used, mac(unit.slice(28..28 + used)?))?;
        if used < 16 {
            unit.field(
                "chaddr_padding",
                28 + used..44,
                hex(unit.slice(28 + used..44)?),
            )?;
        }
        unit.field("sname", 44..108, c_string(unit.slice(44..108)?))?;
        unit.field("file", 108..236, c_string(unit.slice(108..236)?))?;
        if unit.slice(236..240).ok() == Some(&COOKIE[..]) {
            unit.field("magic_cookie", 236..240, hex(&COOKIE))?;
            options(unit, 240..unit.len())?;
        } else if unit.len() > 236 {
            let vendor = 236..unit.len();
            unit.field("vendor", vendor.clone(), hex(unit.slice(vendor)?))?;
        }
        Ok(Handoff::none())
    }
}

/// A fixed-size string field: its text up to the first NUL.
fn c_string(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// DHCP options: pad (0) and end (255) are one byte, and every other option
/// a code, a length and data. Bytes after the end option are padding, which
/// it holds.
fn options(unit: &mut UnitWriter<'_>, range: Range<usize>) -> Result<(), NetError> {
    let mut at = range.start;
    while at < range.end {
        let code = unit.u8(at)?;
        let mut fields = vec![unit.make_field("code", at..at + 1, code)?];
        let end = match code {
            0 => at + 1,
            255 => {
                if at + 1 < range.end {
                    fields.push(unit.make_field("padding", at + 1..range.end, 0u8)?);
                }
                range.end
            }
            _ => {
                let length = usize::from(unit.u8(at + 1)?);
                let data = at + 2..at + 2 + length;
                unit.slice(data.clone())?;
                fields.push(unit.make_field("length", at + 1..at + 2, length as u64)?);
                fields.extend(option_data(unit, code, data.clone())?);
                data.end
            }
        };
        unit.option(code, at..end, &fields)?;
        at = end;
    }
    Ok(())
}

fn option_data(
    unit: &mut UnitWriter<'_>,
    code: u8,
    data: Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = data.start;
    let bytes = unit.slice(data.clone())?;
    let mut fields = Vec::new();
    match (code, bytes.len()) {
        (_, 0) => {}
        // Message type.
        (53, 1) => fields.push(unit.make_field("message_type", data, bytes[0])?),
        // Subnet mask, requested address, server identifier.
        (1 | 50 | 54, 4) => {
            fields.push(unit.make_field("address", data, ipv4(bytes).expect("4 bytes"))?)
        }
        // Routers, name servers, NTP servers: lists of addresses.
        (3 | 6 | 42, len) if len % 4 == 0 => {
            for start in (at..data.end).step_by(4) {
                let address = ipv4(unit.slice(start..start + 4)?).expect("4 bytes");
                fields.push(unit.make_field("address", start..start + 4, address)?);
            }
        }
        // Lease, renewal and rebinding times.
        (51 | 58 | 59, 4) => fields.push(unit.make_field("seconds", data, unit.u32(at)?)?),
        // Host name, domain name, vendor class, message.
        (12 | 15 | 56 | 60, _) => {
            let text = String::from_utf8_lossy(bytes).into_owned();
            fields.push(unit.make_field("text", data, text)?);
        }
        // Parameter request list.
        (55, _) => {
            for (index, &parameter) in bytes.iter().enumerate() {
                fields.push(unit.make_field("parameter", at + index..at + index + 1, parameter)?);
            }
        }
        // Client identifier: a hardware type and address.
        (61, len) if len > 1 => {
            fields.push(unit.make_field("hardware_type", at..at + 1, bytes[0])?);
            fields.push(unit.make_field("identifier", at + 1..data.end, mac(&bytes[1..]))?);
        }
        _ => fields.push(unit.make_field("data", data, hex(bytes))?),
    }
    Ok(fields)
}
