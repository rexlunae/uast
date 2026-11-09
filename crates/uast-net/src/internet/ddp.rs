use super::bits;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// AppleTalk's Datagram Delivery Protocol (obsolete), in the long form that
/// EtherTalk and TokenTalk carry: a hop count and length packed in one word,
/// a checksum, network numbers, node ids and sockets for each end, and a
/// type naming the protocol inside.
///
/// A checksum of zero means none was computed; any other is checked, and the
/// verdict is `checksum_valid`. Bytes past the length are the link's padding.
pub struct Ddp;

impl Ddp {
    /// The protocol a DDP type names, when one here does.
    fn payload_of(kind: u8) -> Option<&'static str> {
        match kind {
            2 => Some("nbp"),
            3 => Some("atp"),
            _ => None,
        }
    }
}

impl Dissector for Ddp {
    fn protocol(&self) -> GrammarName {
        "ddp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, word) = unit.packed(
            "hops_length",
            0..2,
            &[
                ("reserved", bits(0, 2)),
                ("hop_count", bits(2, 4)),
                ("length", bits(6, 10)),
            ],
        )?;
        let length = (word & 0x03FF) as usize;
        if length < 13 {
            return Err(NetError::Malformed(format!(
                "DDP length {length} is under its 13-byte header"
            )));
        }
        let checksum = unit.u16(2)?;
        unit.field("checksum", 2..4, checksum)?;
        unit.field("destination_network", 4..6, unit.u16(4)?)?;
        unit.field("source_network", 6..8, unit.u16(6)?)?;
        unit.field("destination_node", 8..9, unit.u8(8)?)?;
        unit.field("source_node", 9..10, unit.u8(9)?)?;
        unit.field("destination_socket", 10..11, unit.u8(10)?)?;
        unit.field("source_socket", 11..12, unit.u8(11)?)?;
        let kind = unit.u8(12)?;
        unit.field("type", 12..13, kind)?;
        let end = length.min(unit.len());
        if checksum != 0 && end == length {
            unit.attribute(
                "checksum_valid",
                ddp_checksum(unit.slice(4..end)?) == checksum,
            );
        }
        if length < unit.len() {
            unit.trailer("padding", length..unit.len(), 0u8)?;
        }
        Ok(match Self::payload_of(kind) {
            Some(name) => Handoff::to(13..end, Demux::Grammar(name.parse().expect("listed"))),
            None => Handoff::opaque(13..end, PayloadReason::Unknown),
        })
    }
}

/// Inside AppleTalk's checksum: add each byte, then rotate the 16-bit sum
/// left one bit; a result of zero is sent as all ones.
fn ddp_checksum(bytes: &[u8]) -> u16 {
    let sum = bytes.iter().fold(0u16, |sum, &byte| {
        sum.wrapping_add(u16::from(byte)).rotate_left(1)
    });
    if sum == 0 { 0xFFFF } else { sum }
}
