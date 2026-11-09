use crate::link::ethernet::length_coded;
use crate::{BitRange, Demux, Dissector, EtherType, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// An IEEE 802.1Q VLAN tag, or an 802.1ad service tag: a priority, a drop
/// eligibility bit and a 12-bit VLAN id, then the EtherType of what follows,
/// which may be another tag (Q-in-Q).
pub struct Vlan;

impl Dissector for Vlan {
    fn protocol(&self) -> GrammarName {
        "vlan".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.packed(
            "tci",
            0..2,
            &[
                ("priority", BitRange::new(0, 3).unwrap()),
                ("drop_eligible", BitRange::new(3, 1).unwrap()),
                ("vlan_id", BitRange::new(4, 12).unwrap()),
            ],
        )?;
        let kind = unit.u16(2)?;
        if EtherType(kind).is_length() {
            return length_coded(unit, 2, kind);
        }
        unit.field("ether_type", 2..4, kind)?;
        Ok(Handoff::to(
            4..unit.len(),
            Demux::EtherType(EtherType(kind)),
        ))
    }
}
