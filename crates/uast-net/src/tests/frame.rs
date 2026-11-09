use super::name;
use crate::{Demux, Dissector, EtherType, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// Ethernet-shaped: two addresses, a type, and a four-byte check sequence.
pub(super) struct Frame;

impl Dissector for Frame {
    fn protocol(&self) -> GrammarName {
        name("ethernet")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("destination", 0..6, "ff:ff:ff:ff:ff:ff")?;
        unit.field("source", 6..12, "00:1b:21:3a:4f:5c")?;
        let ether_type = unit.u16(12)?;
        unit.field("ether_type", 12..14, ether_type)?;
        let end = unit.len().checked_sub(4).ok_or(NetError::Truncated {
            offset: 14,
            needed: 4,
            available: unit.len(),
        })?;
        unit.trailer("fcs", end..unit.len(), unit.u32(end)?)?;
        Ok(Handoff::to(
            14..end,
            Demux::EtherType(EtherType(ether_type)),
        ))
    }
}
