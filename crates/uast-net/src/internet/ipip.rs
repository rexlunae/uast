use crate::{Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// IP in IP (RFC 2003, and IPv6 in IPv4 by RFC 4213): no header of its own.
/// The IP protocol number says a packet is tunnelled, and the inner packet's
/// version field says which IP it is.
pub struct Ipip;

impl Dissector for Ipip {
    fn protocol(&self) -> GrammarName {
        "ipip".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        Ok(Handoff::to(0..unit.len(), Demux::IpVersion))
    }
}
