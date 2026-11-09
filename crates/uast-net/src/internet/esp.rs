use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// Encapsulating Security Payload (RFC 4303): a security parameters index and
/// a sequence number in the clear, then the encrypted payload, whose padding,
/// next header and integrity check value cannot be told apart from it
/// without the key.
pub struct Esp;

impl Dissector for Esp {
    fn protocol(&self) -> GrammarName {
        "esp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        unit.field("spi", 0..4, unit.u32(0)?)?;
        unit.field("sequence", 4..8, unit.u32(4)?)?;
        Ok(Handoff::opaque(8..unit.len(), PayloadReason::Encrypted))
    }
}
