use crate::address::mac;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The Fiber Distributed Data Interface, obsolete since the late 1990s: a
/// frame control byte and two addresses, then 802.2 LLC for an LLC frame.
pub struct Fddi;

impl Dissector for Fddi {
    fn protocol(&self) -> GrammarName {
        "fddi".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let control = unit.u8(0)?;
        unit.field("frame_control", 0..1, control)?;
        unit.field("destination", 1..7, mac(unit.slice(1..7)?))?;
        unit.field("source", 7..13, mac(unit.slice(7..13)?))?;
        // Frame control 0101 0xxx is an asynchronous LLC frame.
        if control & 0xF8 == 0x50 {
            Ok(Handoff::to(
                13..unit.len(),
                Demux::Grammar("llc".parse().expect("listed")),
            ))
        } else {
            Ok(Handoff::opaque(13..unit.len(), PayloadReason::Data))
        }
    }
}
