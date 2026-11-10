use crate::{Demux, Dissector, Handoff, NetError, PayloadReason, UnitWriter};
use uast_core::GrammarName;

/// BSD loopback encapsulation (`LINKTYPE_NULL`): a four-byte address family in
/// the byte order of the host that captured it. The grammar fixes no order,
/// so this reader uses the one it inherits — the capture file's — which is the
/// order the host wrote both in.
pub struct BsdLoopback;

impl Dissector for BsdLoopback {
    fn protocol(&self) -> GrammarName {
        "bsd-loopback".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let family = unit.u32(0)?;
        unit.field("family", 0..4, family)?;
        let rest = 4..unit.len();
        Ok(match family {
            2 => Handoff::to(rest, Demux::Grammar("ipv4".parse().expect("listed"))),
            // AF_INET6 differs by BSD: 24 on NetBSD and OpenBSD, 28 on FreeBSD,
            // 30 on macOS.
            24 | 28 | 30 => Handoff::to(rest, Demux::Grammar("ipv6".parse().expect("listed"))),
            _ => Handoff::opaque(rest, PayloadReason::Unknown),
        })
    }
}
