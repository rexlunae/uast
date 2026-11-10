use crate::address::{hex, mac};
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// IEEE 802.5 Token Ring, obsolete since the late 1990s: access and frame
/// control bytes, two addresses, a source route when the source address's
/// first bit says one follows, and then 802.2 LLC.
pub struct TokenRing;

impl Dissector for TokenRing {
    fn protocol(&self) -> GrammarName {
        "token-ring".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("access_control", 0..1, unit.u8(0)?)?;
        unit.field("frame_control", 1..2, unit.u8(1)?)?;
        unit.field("destination", 2..8, mac(unit.slice(2..8)?))?;
        unit.field("source", 8..14, mac(unit.slice(8..14)?))?;
        let mut at = 14;
        if unit.u8(8)? & 0x80 != 0 {
            let len = usize::from(unit.u8(14)? & 0x1F);
            unit.field("route", 14..14 + len, hex(unit.slice(14..14 + len)?))?;
            at += len;
        }
        // Frame control type 01 is an LLC frame; 00 is a MAC frame with no LLC.
        if unit.u8(1)? & 0xC0 != 0x40 {
            return Ok(Handoff::opaque(at..unit.len(), crate::PayloadReason::Data));
        }
        Ok(Handoff::to(
            at..unit.len(),
            Demux::Grammar("llc".parse().expect("listed")),
        ))
    }
}
