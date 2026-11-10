use crate::{Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// The services whose bytes mean nothing to them (RFC 862, 863, 864): Echo
/// sends back what it gets, Discard drops it, and Character Generator sends
/// lines of printable characters. Their bytes are data.
pub struct OpaqueService {
    name: GrammarName,
}

impl OpaqueService {
    /// Echo, Discard and Character Generator.
    pub fn all() -> [Self; 3] {
        ["echo", "discard", "chargen"].map(|name| Self {
            name: name.parse().expect("listed"),
        })
    }
}

impl Dissector for OpaqueService {
    fn protocol(&self) -> GrammarName {
        self.name
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        Ok(Handoff::opaque(0..unit.len(), PayloadReason::Data))
    }
}
