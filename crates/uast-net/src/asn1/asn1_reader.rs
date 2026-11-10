use super::ber_reader::BerReader;
use super::prelude::ANY;
use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::{Grammar, GrammarName};

/// BER with no schema: every element read by its universal type, and
/// application, context and private elements kept as bytes or, when
/// constructed, as the elements they hold. Elements after the first are the
/// next unit.
pub struct Asn1;

impl Dissector for Asn1 {
    fn protocol(&self) -> GrammarName {
        "asn.1".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        let (node, end) = BerReader::new(unit, false).read(0, len, &ANY, None)?;
        unit.header.push(node);
        Ok(rest(unit, end, self.protocol()))
    }
}

/// What follows one message: nothing, or the next message of `protocol`.
pub(crate) fn rest(unit: &UnitWriter<'_>, end: usize, protocol: GrammarName) -> Handoff {
    if end < unit.len() {
        Handoff::to(end..unit.len(), Demux::Grammar(Grammar::new(protocol)))
    } else {
        Handoff::none()
    }
}
