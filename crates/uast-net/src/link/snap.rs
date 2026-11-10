use crate::address::hex;
use crate::{Demux, Dissector, EtherType, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The Subnetwork Access Protocol: an organization's identifier and a protocol
/// number it assigns. Organization zero's numbers are EtherTypes, which is how
/// IP rode on 802 networks that had no EtherType field; Apple's are how
/// AppleTalk did.
pub struct Snap;

impl Dissector for Snap {
    fn protocol(&self) -> GrammarName {
        "snap".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let oui = unit.slice(0..3)?;
        unit.field("oui", 0..3, hex(oui))?;
        let pid = unit.u16(3)?;
        unit.field("protocol_id", 3..5, pid)?;
        let rest = 5..unit.len();
        Ok(match (oui, pid) {
            ([0, 0, 0], _) | ([0, 0, 0xF8], _) => {
                Handoff::to(rest, Demux::EtherType(EtherType(pid)))
            }
            ([0x08, 0x00, 0x07], 0x809B) => {
                Handoff::to(rest, Demux::Grammar("ddp".parse().expect("listed")))
            }
            _ => Handoff::opaque(rest, PayloadReason::Unknown),
        })
    }
}
