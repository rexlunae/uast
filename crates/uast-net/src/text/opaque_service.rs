use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The services whose bytes mean nothing to them (RFC 862, 863, 864): Echo
/// sends back what it gets, Discard drops it, and Character Generator sends
/// lines of printable characters. Their bytes are data.
pub struct OpaqueService {
    name: &'static str,
}

impl OpaqueService {
    /// Echo.
    pub const ECHO: Self = Self { name: "echo" };
    /// Discard.
    pub const DISCARD: Self = Self { name: "discard" };
    /// Character Generator.
    pub const CHARGEN: Self = Self { name: "chargen" };
    /// All three.
    pub const ALL: [Self; 3] = [Self::ECHO, Self::DISCARD, Self::CHARGEN];
}

impl Dissector for OpaqueService {
    fn protocol(&self) -> GrammarName {
        self.name.parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        Ok(Handoff::opaque(0..unit.len(), PayloadReason::Data))
    }
}
