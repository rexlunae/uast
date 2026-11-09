//! Internet-layer protocols: what a link carries and what routes a packet.

mod ah;
mod ddp;
mod esp;
mod gre;
mod icmp;
mod icmpv6;
mod igmp;
mod ipip;
mod ipv4;
mod ipv6;
mod ipx;

#[cfg(test)]
mod tests;

pub use ah::Ah;
pub use ddp::Ddp;
pub use esp::Esp;
pub use gre::Gre;
pub use icmp::Icmp;
pub use icmpv6::Icmpv6;
pub use igmp::Igmp;
pub use ipip::Ipip;
pub use ipv4::Ipv4;
pub use ipv6::Ipv6;
pub use ipx::Ipx;

use crate::{BitRange, DissectorTable};

/// Registers every internet-layer reader.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Ah);
    table.register(Ddp);
    table.register(Esp);
    table.register(Gre);
    table.register(Icmp);
    table.register(Icmpv6);
    table.register(Igmp);
    table.register(Ipip);
    table.register(Ipv4);
    table.register(Ipv6);
    table.register(Ipx);
}

/// A bit range given by constants, which are in range.
pub(crate) fn bits(offset: u32, width: u32) -> BitRange {
    BitRange::new(offset, width).expect("a constant range")
}
