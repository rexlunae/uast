use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// The Time protocol (RFC 868): the seconds since 1900 as one 32-bit
/// big-endian number, or nothing (a UDP request).
pub struct Time;

impl Dissector for Time {
    fn protocol(&self) -> GrammarName {
        "time".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        if !unit.is_empty() {
            if unit.len() != 4 {
                return Err(NetError::Malformed(format!(
                    "a time reply is 4 bytes, not {}",
                    unit.len()
                )));
            }
            unit.field("seconds_since_1900", 0..4, unit.u32(0)?)?;
        }
        Ok(Handoff::none())
    }
}
