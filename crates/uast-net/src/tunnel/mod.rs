//! Tunnels and proxies: VXLAN, which carries Ethernet over UDP; L2TP and
//! PPTP, which carry PPP; WireGuard and OpenVPN, which carry sealed
//! packets; and SOCKS, which asks a proxy to open a connection.
//!
//! Each reads what it says in the clear, and hands on what it carries when
//! a reader here knows it: Ethernet from VXLAN, PPP from L2TP. PPTP's own
//! PPP rides in enhanced GRE, which the internet layer reads.

mod l2tp;
mod l2tp_avp;
mod openvpn;
mod pptp;
mod socks;
mod vxlan;
mod wireguard;

#[cfg(test)]
mod tests;

pub use l2tp::L2tp;
pub use openvpn::OpenVpn;
pub use pptp::Pptp;
pub use socks::Socks;
pub use vxlan::Vxlan;
pub use wireguard::WireGuard;

use crate::{DissectorTable, FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// Registers the tunnels' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(L2tp { ip: false });
    table.register(L2tp { ip: true });
    table.register(OpenVpn);
    table.register(Pptp);
    table.register(Socks);
    table.register(Vxlan);
    table.register(WireGuard);
}

/// A message named `name` in `language` over `range`.
pub(super) fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    language: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text(language.into())),
        ],
        children,
    )
}

/// A fixed-width text field padded with NULs, its value the text before
/// the first NUL.
pub(super) fn padded_text(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
) -> Result<NodeId, NetError> {
    let raw = unit.slice(range.clone())?;
    let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
    let value = String::from_utf8_lossy(&raw[..end]).into_owned();
    unit.make_field(name, range, value)
}
