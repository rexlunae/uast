use crate::internet::bits;
use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// ATM cells' AAL5 frames as Sun's ATM captures and snoop record them
/// (obsolete): a pseudo-header of direction and traffic type, the virtual
/// path and the virtual channel, then the reassembled AAL5 payload, its
/// trailer already stripped. LLC-multiplexed traffic is handed to LLC, and
/// LAN emulation traffic, after its two-byte LE client id, to Ethernet.
pub struct Atm;

impl Dissector for Atm {
    fn protocol(&self) -> GrammarName {
        "atm".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, flags) = unit.packed(
            "flags",
            0..1,
            &[
                ("direction", bits(0, 1)),
                ("reserved", bits(1, 3)),
                ("traffic_type", bits(4, 4)),
            ],
        )?;
        unit.field("vpi", 1..2, unit.u8(1)?)?;
        unit.field("vci", 2..4, unit.u16(2)?)?;
        let len = unit.len();
        let grammar = |name: &str| Demux::Grammar(name.parse().expect("listed"));
        Ok(match flags & 0x0F {
            1 => {
                unit.field("lec_id", 4..6, unit.u16(4)?)?;
                Handoff::to(6..len, grammar("ethernet"))
            }
            2 => Handoff::to(4..len, grammar("llc")),
            _ => Handoff::opaque(4..len, PayloadReason::Unknown),
        })
    }
}
