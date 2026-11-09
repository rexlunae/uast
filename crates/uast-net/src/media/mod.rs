//! Real-time media and the traversal it needs: RTP and RTCP, which carry
//! and report on audio and video, and STUN and TURN, which find and relay
//! a path through NAT.
//!
//! RTP and RTCP use ports a session negotiates (in SDP), so they are read
//! when a unit is handed on as them; STUN and TURN have their own port.

mod rtcp;
mod rtp;
mod stun;
mod stun_attribute;

#[cfg(test)]
mod tests;

pub use rtcp::Rtcp;
pub use rtp::Rtp;
pub use stun::Stun;

use crate::DissectorTable;

/// Registers the media protocols' readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Rtcp);
    table.register(Rtp);
    for reader in Stun::all() {
        table.register(reader);
    }
}
