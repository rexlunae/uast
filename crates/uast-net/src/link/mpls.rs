use crate::{BitRange, Demux, Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// Multiprotocol Label Switching: a stack of four-byte labels, the last one
/// marked bottom-of-stack. The stack does not say what follows it; an IP
/// packet's own version nibble does.
pub struct Mpls;

impl Dissector for Mpls {
    fn protocol(&self) -> GrammarName {
        "mpls".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let mut at = 0;
        loop {
            let (_, word) = unit.packed(
                "label_entry",
                at..at + 4,
                &[
                    ("label", BitRange::new(0, 20).unwrap()),
                    ("traffic_class", BitRange::new(20, 3).unwrap()),
                    ("bottom_of_stack", BitRange::new(23, 1).unwrap()),
                    ("ttl", BitRange::new(24, 8).unwrap()),
                ],
            )?;
            at += 4;
            if word & 0x100 != 0 {
                break;
            }
        }
        Ok(Handoff::to(at..unit.len(), Demux::IpVersion))
    }
}
