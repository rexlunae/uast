use super::name;
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// UDP-shaped: refuses anything shorter than its header.
pub(super) struct Udp;

impl Dissector for Udp {
    fn protocol(&self) -> GrammarName {
        name("udp")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("source_port", 0..2, unit.u16(0)?)?;
        unit.field("destination_port", 2..4, unit.u16(2)?)?;
        unit.field("length", 4..6, unit.u16(4)?)?;
        Ok(Handoff::opaque(6..unit.len(), PayloadReason::Data))
    }
}
