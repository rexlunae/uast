//! Transport-layer protocols, and which transport a port belongs to.

mod dccp;
mod sctp;
mod spx;
mod tcp;
mod udp;

#[cfg(test)]
mod tests;

pub use dccp::Dccp;
pub use sctp::Sctp;
pub use spx::Spx;
pub use tcp::Tcp;
pub use udp::Udp;

use crate::DissectorTable;
use serde::{Deserialize, Serialize};

/// Which transport a port number belongs to: the same number names different
/// services over TCP and over UDP (514 is rsh over TCP and syslog over UDP).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// TCP.
    Tcp,
    /// UDP, and UDP-Lite, which shares its port space.
    Udp,
    /// SCTP.
    Sctp,
    /// DCCP.
    Dccp,
}

/// Registers every transport-layer reader.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Dccp);
    table.register(Sctp);
    table.register(Spx);
    table.register(Tcp);
    table.register(Udp::UDP);
    table.register(Udp::LITE);
}
