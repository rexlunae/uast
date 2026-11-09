use super::Dns;
use super::names::Names;
use crate::address::ipv4;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// NetBIOS over TCP/IP (RFC 1001, 1002), whose three services share a name
/// and are told apart by their first bytes: the session service (TCP 139) —
/// a type, flags and a 17-bit length, carrying SMB in its session messages;
/// the datagram service (UDP 138) — a type, flags, an id, the source address
/// and port, a length and offset, and encoded source and destination names
/// before SMB; and the name service (UDP 137), which is DNS's format with
/// encoded names.
pub struct NetBios;

impl Dissector for NetBios {
    fn protocol(&self) -> GrammarName {
        "netbios".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let first = unit.u8(0)?;
        let session_length = unit.len() >= 4
            && unit.u8(1)? & 0xFE == 0
            && usize::from(unit.u8(1)? & 1) << 16 | usize::from(unit.u16(2)?) == unit.len() - 4;
        if matches!(first, 0x00 | 0x81..=0x85) && session_length {
            return session(unit);
        }
        if (0x10..=0x16).contains(&first) && unit.len() >= 14 {
            return datagram(unit);
        }
        Dns::netbios_names().dissect(unit)
    }
}

fn session(unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
    let kind = unit.u8(0)?;
    unit.field("type", 0..1, kind)?;
    let flags = unit.u8(1)?;
    unit.field("flags", 1..2, flags)?;
    let length = usize::from(flags & 1) << 16 | usize::from(unit.u16(2)?);
    unit.field("length", 2..4, length as u64)?;
    let body = 4..4 + length;
    Ok(match kind {
        0x00 => Handoff::to(body, Demux::Grammar("smb".parse().expect("listed"))),
        _ => Handoff::opaque(body, PayloadReason::Data),
    })
}

fn datagram(unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
    let kind = unit.u8(0)?;
    unit.field("type", 0..1, kind)?;
    unit.field("flags", 1..2, unit.u8(1)?)?;
    unit.field("datagram_id", 2..4, unit.u16(2)?)?;
    unit.field("source_ip", 4..8, ipv4(unit.slice(4..8)?).expect("4 bytes"))?;
    unit.field("source_port", 8..10, unit.u16(8)?)?;
    if !(0x10..=0x12).contains(&kind) {
        // Errors and queries: a code or a destination name only.
        if kind == 0x13 {
            unit.field("error_code", 10..11, unit.u8(10)?)?;
            return Ok(Handoff::opaque(11..unit.len(), PayloadReason::Data));
        }
        let mut names = Names::netbios();
        let (name, _, end) = names.read(unit, "destination_name", 10)?;
        unit.option("name", 10..end, &[name])?;
        return Ok(Handoff::opaque(end..unit.len(), PayloadReason::Data));
    }
    unit.field("datagram_length", 10..12, unit.u16(10)?)?;
    unit.field("packet_offset", 12..14, unit.u16(12)?)?;
    let mut names = Names::netbios();
    let (source, _, after) = names.read(unit, "source_name", 14)?;
    let (destination, _, end) = names.read(unit, "destination_name", after)?;
    unit.option("names", 14..end, &[source, destination])?;
    Ok(Handoff::to(
        end..unit.len(),
        Demux::Grammar("smb".parse().expect("listed")),
    ))
}
