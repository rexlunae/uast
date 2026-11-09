//! Routing protocols: BGP between autonomous systems, OSPF and IS-IS
//! within one, VRRP's shared gateways and PIM's multicast trees.
//!
//! OSPF, VRRP and PIM ride on IP by their own protocol numbers, IS-IS on
//! the OSI network layer under LLC, and BGP on TCP port 179.

mod bgp;
mod isis;
mod ospf;
mod ospf_reader;
mod pim;
mod vrrp;

#[cfg(test)]
mod tests;

pub use bgp::Bgp;
pub use isis::Isis;
pub use ospf::Ospf;
pub use pim::Pim;
pub use vrrp::Vrrp;

use crate::address::{ipv4, ipv6};
use crate::{DissectorTable, NetError, UnitWriter, internet_checksum};
use std::ops::Range;
use uast_core::NodeId;

/// Registers the routing protocols' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Bgp);
    table.register(Isis);
    table.register(Ospf);
    table.register(Pim);
    table.register(Vrrp);
}

/// An IPv4 address field at `at`.
pub(super) fn v4(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<NodeId, NetError> {
    let text = ipv4(unit.slice(at..at + 4)?).expect("4 bytes");
    unit.make_field(name, at..at + 4, text)
}

/// An IPv6 address field at `at`.
pub(super) fn v6(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<NodeId, NetError> {
    let text = ipv6(unit.slice(at..at + 16)?).expect("16 bytes");
    unit.make_field(name, at..at + 16, text)
}

/// States `checksum_valid` for an Internet checksum over `range`, summed
/// with the pseudo-header for IP protocol `protocol` when `pseudo` says the
/// protocol covers one. Without the IP packet's addresses, a checksum that
/// needs them is left unchecked.
pub(super) fn checksum(
    unit: &mut UnitWriter<'_>,
    protocol: u8,
    range: Range<usize>,
    pseudo: bool,
) -> Result<(), NetError> {
    let bytes = unit.slice(range.clone())?;
    let header = match (pseudo, unit.endpoints()) {
        (false, _) => Vec::new(),
        (true, Some(endpoints)) => endpoints.pseudo_header(protocol, range.len()),
        (true, None) => return Ok(()),
    };
    unit.attribute("checksum_valid", internet_checksum(&[&header, bytes]) == 0);
    Ok(())
}

/// An IPv4 address field at `at` in the unit's header.
pub(super) fn header_v4(unit: &mut UnitWriter<'_>, name: &str, at: usize) -> Result<(), NetError> {
    let text = ipv4(unit.slice(at..at + 4)?).expect("4 bytes");
    unit.field(name, at..at + 4, text)?;
    Ok(())
}
