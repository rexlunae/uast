use crate::internet::bits;
use crate::wire::uint;
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// VXLAN (RFC 7348): eight bytes of flags, reserved bits and the 24-bit
/// network identifier, then the Ethernet frame it carries. The I flag says
/// the identifier is valid and must be set.
pub struct Vxlan;

impl Dissector for Vxlan {
    fn protocol(&self) -> GrammarName {
        "vxlan".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, flags) = unit.packed(
            "flags",
            0..1,
            &[
                ("reserved_high", bits(0, 4)),
                ("vni_valid", bits(4, 1)),
                ("reserved_low", bits(5, 3)),
            ],
        )?;
        if flags & 0x08 == 0 {
            return Err(NetError::Malformed(
                "a VXLAN header without its I flag".into(),
            ));
        }
        unit.field("reserved1", 1..4, uint(unit, 1, 3)?)?;
        unit.field("vni", 4..7, uint(unit, 4, 3)?)?;
        unit.field("reserved2", 7..8, unit.u8(7)?)?;
        Ok(Handoff::to(
            8..unit.len(),
            Demux::Grammar("ethernet".parse().expect("listed")),
        ))
    }
}
