use super::name;
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::{ByteOrder, GrammarName};

/// Declares its own byte order in its first byte, as DCE/RPC does, and hands
/// on to a protocol that fixes none.
pub(super) struct Declaring;

impl Dissector for Declaring {
    fn protocol(&self) -> GrammarName {
        name("dce-rpc")
    }
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let label = unit.u8(0)?;
        let order = if label & 0x10 != 0 {
            ByteOrder::Little
        } else {
            ByteOrder::Big
        };
        unit.declare_byte_order(order);
        unit.field("data_representation", 0..1, label)?;
        unit.field("length", 1..3, unit.u16(1)?)?;
        // A field written big end first whatever the unit declared.
        unit.field_in("crc", 3..5, unit.u16_in(3, ByteOrder::Big)?, ByteOrder::Big)?;
        Ok(Handoff::to(
            5..unit.len(),
            Demux::Grammar("bsd-loopback".parse().unwrap()),
        ))
    }
}
