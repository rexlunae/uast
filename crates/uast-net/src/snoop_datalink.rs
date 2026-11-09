use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::Grammar;

/// A snoop capture's link-layer code (RFC 1761): snoop's own numbering, which
/// is not the tcpdump `LINKTYPE_` registry a [`LinkType`](crate::LinkType) is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SnoopDatalink(pub u32);

impl SnoopDatalink {
    /// IEEE 802.3.
    pub const IEEE_802_3: Self = Self(0);
    /// IEEE 802.5, Token Ring.
    pub const IEEE_802_5: Self = Self(2);
    /// Ethernet.
    pub const ETHERNET: Self = Self(4);
    /// FDDI.
    pub const FDDI: Self = Self(8);
    /// ATM.
    pub const ATM: Self = Self(18);

    /// The protocol a frame of this datalink begins with, when one here does.
    pub fn protocol(self) -> Option<Grammar> {
        let name = match self {
            Self::IEEE_802_3 | Self::ETHERNET => "ethernet",
            Self::IEEE_802_5 => "token-ring",
            Self::FDDI => "fddi",
            Self::ATM => "atm",
            _ => return None,
        };
        name.parse().ok()
    }
}

impl fmt::Display for SnoopDatalink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
