use crate::internet::bits;
use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// AppleTalk's Transaction Protocol (obsolete): the control byte with its
/// function — request, response or release — and its exactly-once,
/// end-of-message, send-status and release-timer bits; the bitmap of a
/// request or the sequence number of a response; the transaction id; and
/// four user bytes. What follows, often ASP or PAP, stays data.
pub struct Atp;

impl Dissector for Atp {
    fn protocol(&self) -> GrammarName {
        "atp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (_, control) = unit.packed(
            "control",
            0..1,
            &[
                ("function", bits(0, 2)),
                ("exactly_once", bits(2, 1)),
                ("end_of_message", bits(3, 1)),
                ("send_status", bits(4, 1)),
                ("release_timer", bits(5, 3)),
            ],
        )?;
        let name = match control >> 6 {
            1 => "bitmap",
            2 | 3 => "sequence_number",
            _ => {
                return Err(NetError::Malformed(
                    "an ATP control byte with no function".into(),
                ));
            }
        };
        unit.field(name, 1..2, unit.u8(1)?)?;
        unit.field("transaction_id", 2..4, unit.u16(2)?)?;
        unit.field("user_bytes", 4..8, unit.u32(4)?)?;
        Ok(Handoff::opaque(8..unit.len(), PayloadReason::Data))
    }
}
