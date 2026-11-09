use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// Novell's SPX (obsolete), the connection protocol over IPX: connection
/// control flags, a datastream type, both ends' connection ids, a sequence
/// number, an acknowledgment number and an allocation number, then data.
pub struct Spx;

impl Dissector for Spx {
    fn protocol(&self) -> GrammarName {
        "spx".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.packed(
            "connection_control",
            0..1,
            &[
                ("system_packet", bits(0, 1)),
                ("send_ack", bits(1, 1)),
                ("attention", bits(2, 1)),
                ("end_of_message", bits(3, 1)),
                ("reserved", bits(4, 4)),
            ],
        )?;
        unit.field("datastream_type", 1..2, unit.u8(1)?)?;
        unit.field("source_connection", 2..4, unit.u16(2)?)?;
        unit.field("destination_connection", 4..6, unit.u16(4)?)?;
        unit.field("sequence", 6..8, unit.u16(6)?)?;
        unit.field("acknowledgment", 8..10, unit.u16(8)?)?;
        unit.field("allocation", 10..12, unit.u16(10)?)?;
        Ok(Handoff::opaque(12..unit.len(), PayloadReason::Data))
    }
}
