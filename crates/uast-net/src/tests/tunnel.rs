use super::name;
use crate::{Demux, Dissector, Handoff, IpProtocolNumber, NetError, UnitWriter};
use uast_core::GrammarName;

/// A tunnel that claims to carry itself, forever.
pub(super) struct Tunnel;

impl Dissector for Tunnel {
    fn protocol(&self) -> GrammarName {
        name("ipip")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("marker", 0..1, unit.u8(0)?)?;
        Ok(Handoff::to(
            1..unit.len(),
            Demux::IpProtocol(IpProtocolNumber(4)),
        ))
    }
}
