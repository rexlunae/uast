//! Link-layer protocols: what a frame begins with.

mod arp;
mod bsd_loopback;
mod ethernet;
mod fddi;
mod lacp;
mod llc;
mod lldp;
mod mpls;
mod ppp;
mod pppoe;
mod slip;
mod sll;
mod snap;
mod stp;
mod tlv;
mod token_ring;
mod vlan;
mod wlan;

#[cfg(test)]
mod tests;

pub use arp::Arp;
pub use bsd_loopback::BsdLoopback;
pub use ethernet::Ethernet;
pub use fddi::Fddi;
pub use lacp::Lacp;
pub use llc::Llc;
pub use lldp::Lldp;
pub use mpls::Mpls;
pub use ppp::Ppp;
pub use pppoe::Pppoe;
pub use slip::Slip;
pub use sll::Sll;
pub use snap::Snap;
pub use stp::Stp;
pub use token_ring::TokenRing;
pub use vlan::Vlan;
pub use wlan::Wlan;

use crate::DissectorTable;

/// Registers every link-layer reader.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Arp::ARP);
    table.register(Arp::RARP);
    table.register(BsdLoopback);
    table.register(Ethernet);
    table.register(Fddi);
    table.register(Lacp);
    table.register(Llc);
    table.register(Lldp);
    table.register(Mpls);
    table.register(Ppp);
    table.register(Pppoe);
    table.register(Sll);
    table.register(Slip);
    table.register(Snap);
    table.register(Stp);
    table.register(TokenRing);
    table.register(Vlan);
    table.register(Wlan);
}
