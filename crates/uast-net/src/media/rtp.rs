use crate::address::hex;
use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// RTP (RFC 3550): the version, padding, extension and CSRC count, the
/// marker and payload type, the sequence number, timestamp and
/// synchronization source, the contributing sources, a header extension's
/// profile and words, the payload, kept as data, and its padding.
pub struct Rtp;

impl Dissector for Rtp {
    fn protocol(&self) -> GrammarName {
        "rtp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let first = unit.u8(0)?;
        if first >> 6 != 2 {
            return Err(NetError::Malformed(format!("RTP version {}", first >> 6)));
        }
        unit.packed(
            "header",
            0..2,
            &[
                ("version", bits(0, 2)),
                ("padding", bits(2, 1)),
                ("extension", bits(3, 1)),
                ("csrc_count", bits(4, 4)),
                ("marker", bits(8, 1)),
                ("payload_type", bits(9, 7)),
            ],
        )?;
        unit.field("sequence_number", 2..4, unit.u16(2)?)?;
        unit.field("timestamp", 4..8, unit.u32(4)?)?;
        unit.field("ssrc", 8..12, unit.u32(8)?)?;
        let mut at = 12;
        for _ in 0..first & 0x0F {
            unit.field("csrc", at..at + 4, unit.u32(at)?)?;
            at += 4;
        }
        if first & 0x10 != 0 {
            let words = usize::from(unit.u16(at + 2)?);
            unit.field("profile", at..at + 2, unit.u16(at)?)?;
            unit.field("extension_length", at + 2..at + 4, words as u64)?;
            let end = at + 4 + words * 4;
            if words > 0 {
                unit.field("extension_data", at + 4..end, hex(unit.slice(at + 4..end)?))?;
            }
            at = end;
        }
        let mut end = unit.len();
        if first & 0x20 != 0 {
            let pad = usize::from(unit.u8(end - 1)?);
            if pad == 0 || end < at + pad {
                return Err(NetError::Malformed(format!("RTP padding of {pad}")));
            }
            end -= pad;
            let range = end..unit.len();
            unit.trailer("padding", range.clone(), hex(unit.slice(range)?))?;
        }
        if at > end {
            return Err(NetError::Malformed("an RTP header overruns".into()));
        }
        Ok(Handoff::opaque(at..end, PayloadReason::Data))
    }
}
