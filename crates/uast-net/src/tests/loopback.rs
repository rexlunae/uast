use super::name;
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// BSD loopback: a four-byte family in whatever order it inherits.
pub(super) struct Loopback;

impl Dissector for Loopback {
    fn protocol(&self) -> GrammarName {
        name("bsd-loopback")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let family = unit.u32(0)?;
        unit.field("family", 0..4, family)?;
        Ok(if family == 2 {
            Handoff::to(4..unit.len(), Demux::IpVersion)
        } else {
            Handoff::none()
        })
    }
}
