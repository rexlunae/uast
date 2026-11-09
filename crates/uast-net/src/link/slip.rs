use crate::address::hex;
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// Serial Line IP as captures record it (`LINKTYPE_SLIP`): a direction byte
/// and the fifteen bytes a compressed-SLIP link would have used for the
/// header it elided, then the IP packet. SLIP itself has no header; its
/// framing bytes are gone by the time a packet is captured.
pub struct Slip;

impl Dissector for Slip {
    fn protocol(&self) -> GrammarName {
        "slip".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("direction", 0..1, unit.u8(0)?)?;
        unit.field("compression", 1..16, hex(unit.slice(1..16)?))?;
        Ok(Handoff::to(16..unit.len(), Demux::IpVersion))
    }
}
