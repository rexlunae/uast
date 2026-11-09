use crate::address::{hex, mac};
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// Novell's IPX (obsolete): a thirty-byte header — an unused checksum, a
/// length, a hop count, a packet type, and a destination and source each of
/// a network number, a node address and a socket — then the payload.
///
/// What the payload is comes from the packet type (SPX, NCP) or else the
/// well-known socket at either end. Bytes past the length are the link's
/// padding.
pub struct Ipx;

impl Ipx {
    /// The protocol a packet type or socket names, when one here does.
    fn payload_of(packet_type: u8, sockets: [u16; 2]) -> Option<&'static str> {
        match packet_type {
            5 => return Some("spx"),
            17 => return Some("ncp"),
            _ => {}
        }
        sockets.into_iter().find_map(|socket| match socket {
            0x0451 => Some("ncp"),
            0x0455 => Some("netbios"),
            _ => None,
        })
    }
}

impl Dissector for Ipx {
    fn protocol(&self) -> GrammarName {
        "ipx".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("checksum", 0..2, unit.u16(0)?)?;
        let length = usize::from(unit.u16(2)?);
        unit.field("length", 2..4, length as u64)?;
        if length < 30 {
            return Err(NetError::Malformed(format!(
                "IPX length {length} is under its 30-byte header"
            )));
        }
        unit.field("transport_control", 4..5, unit.u8(4)?)?;
        let packet_type = unit.u8(5)?;
        unit.field("packet_type", 5..6, packet_type)?;
        let mut sockets = [0; 2];
        for (index, (side, at)) in [("destination", 6), ("source", 18)].into_iter().enumerate() {
            unit.field(
                &format!("{side}_network"),
                at..at + 4,
                hex(unit.slice(at..at + 4)?),
            )?;
            unit.field(
                &format!("{side}_node"),
                at + 4..at + 10,
                mac(unit.slice(at + 4..at + 10)?),
            )?;
            sockets[index] = unit.u16(at + 10)?;
            unit.field(&format!("{side}_socket"), at + 10..at + 12, sockets[index])?;
        }
        if length < unit.len() {
            unit.trailer("padding", length..unit.len(), 0u8)?;
        }
        let payload = 30..length.min(unit.len());
        Ok(match Self::payload_of(packet_type, sockets) {
            Some(name) => Handoff::to(payload, Demux::Grammar(name.parse().expect("listed"))),
            None => Handoff::opaque(payload, PayloadReason::Unknown),
        })
    }
}
