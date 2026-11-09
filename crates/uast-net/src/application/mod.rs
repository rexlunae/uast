//! Binary application protocols in the clear: name resolution, address
//! configuration, time, file transfer, routing, NetBIOS and RADIUS.

mod dhcp;
mod dhcpv6;
mod dns;
mod dns_family;
mod names;
mod netbios;
mod ntp;
mod radius;
mod rip;
mod rip_version;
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
    for reader in Dhcp::all() {
        table.register(reader);
    }
    table.register(Dhcpv6);
    for reader in Dns::all() {
        table.register(reader);
    }
    table.register(NetBios);
    for reader in Ntp::all() {
        table.register(reader);
    }
    table.register(Radius);
    for reader in Rip::all() {
        table.register(reader);
    }
    table.register(Tftp);
}
