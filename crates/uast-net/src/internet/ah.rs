use crate::address::hex;
use crate::{Demux, Dissector, Handoff, IpProtocolNumber, NetError, UnitWriter};
use uast_core::GrammarName;

/// The IP Authentication Header (RFC 4302): a next header, a length in
/// 32-bit words less two, a security parameters index, a sequence number and
/// an integrity check value, over a payload that stays in the clear.
pub struct Ah;

impl Dissector for Ah {
    fn protocol(&self) -> GrammarName {
        "ah".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let next = unit.u8(0)?;
        unit.field("next_header", 0..1, next)?;
        let words = usize::from(unit.u8(1)?);
        unit.field("payload_length", 1..2, words as u64)?;
        let end = (words + 2) * 4;
        if end < 12 {
            return Err(NetError::Malformed(format!(
                "AH length {words} is shorter than its fixed fields"
            )));
        }
        unit.field("reserved", 2..4, unit.u16(2)?)?;
        unit.field("spi", 4..8, unit.u32(4)?)?;
        unit.field("sequence", 8..12, unit.u32(8)?)?;
        if end > 12 {
            unit.field("icv", 12..end, hex(unit.slice(12..end)?))?;
        }
        Ok(Handoff::to(
            end..unit.len(),
            Demux::IpProtocol(IpProtocolNumber(next)),
        ))
    }
}
