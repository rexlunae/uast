use crate::{Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// A reader of one protocol's units.
///
/// A dissector reads its header through the [`UnitWriter`], writing each field
/// where it found it, and hands back where its payload is and what protocol
/// that payload is written in. It never reads the payload itself: the
/// [`DissectorTable`](crate::DissectorTable) does, with whatever reader is
/// registered for the protocol the handoff names, so a tunnel nests any
/// protocol inside any other without either knowing.
///
/// One dissector reads every version of its protocol, telling them apart from
/// the bytes.
pub trait Dissector: Send + Sync {
    /// The protocol this reads.
    fn protocol(&self) -> GrammarName;

    /// Reads one unit's header and says what follows it.
    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError>;
}
