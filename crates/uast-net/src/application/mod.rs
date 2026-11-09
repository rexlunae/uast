//! Binary application protocols in the clear: name resolution, address
//! configuration, time, file transfer, routing, NetBIOS and RADIUS.

mod dhcp;
mod dhcpv6;
mod dns;
mod names;
mod netbios;
mod ntp;
mod radius;
mod rip;
mod tftp;

#[cfg(test)]
mod tests;

pub use dhcp::Dhcp;
pub use dhcpv6::Dhcpv6;
pub use dns::Dns;
pub use netbios::NetBios;
pub use ntp::Ntp;
pub use radius::Radius;
pub use rip::Rip;
pub use tftp::Tftp;

use crate::DissectorTable;

/// Registers every binary application reader.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Dhcp::DHCP);
    table.register(Dhcp::BOOTP);
    table.register(Dhcpv6);
    table.register(Dns::DNS);
    table.register(Dns::MDNS);
    table.register(Dns::LLMNR);
    table.register(NetBios);
    table.register(Ntp::NTP);
    table.register(Ntp::SNTP);
    table.register(Radius);
    table.register(Rip::RIP);
    table.register(Rip::RIPNG);
    table.register(Tftp);
}
