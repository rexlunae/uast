//! Obsolete network protocols: X.25's packet layer, Frame Relay, ATM's
//! AAL5 as captures record it, DECnet Phase IV, the OSI connectionless
//! network protocol and ES-IS, NetBEUI's NetBIOS Frames, and AppleTalk's
//! transaction and name binding protocols.
//!
//! DECnet and NetBEUI write their integers little-endian; the rest are
//! big-endian.

mod atm;
mod atp;
mod clnp;
mod decnet;
mod frame_relay;
mod mac_roman;
mod nbp;
mod netbeui;
mod x25;

#[cfg(test)]
mod tests;

pub use atm::Atm;
pub use atp::Atp;
pub use clnp::Clnp;
pub use decnet::Decnet;
pub use frame_relay::FrameRelay;
pub use nbp::Nbp;
pub use netbeui::Netbeui;
pub use x25::X25;

use crate::{DissectorTable, FieldValue, NetError, UnitWriter};
use std::ops::Range;
use uast_core::{NodeId, WireNode};

/// Registers the obsolete protocols' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Atm);
    table.register(Atp);
    table.register(Clnp);
    table.register(Decnet);
    table.register(FrameRelay);
    table.register(Nbp);
    table.register(Netbeui);
    table.register(X25);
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
