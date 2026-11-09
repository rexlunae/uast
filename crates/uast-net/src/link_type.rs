use crate::ether_type::lookup;
use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::Grammar;

/// A capture's link-layer header type, from the tcpdump.org `LINKTYPE_` registry
/// that pcap and pcapng both use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LinkType(pub u16);

impl LinkType {
    /// `LINKTYPE_NULL`: a 4-byte address family in the capturing host's byte order.
    pub const NULL: Self = Self(0);
    /// `LINKTYPE_ETHERNET`.
    pub const ETHERNET: Self = Self(1);
    /// `LINKTYPE_RAW`: an IPv4 or IPv6 packet, told apart by its version field.
    pub const RAW: Self = Self(101);
    /// `LINKTYPE_IPV4`.
    pub const IPV4: Self = Self(228);
    /// `LINKTYPE_IPV6`.
    pub const IPV6: Self = Self(229);

    const PROTOCOLS: &'static [(u16, &'static str)] = &[
        (0, "bsd-loopback"),
        (1, "ethernet"),
        (6, "token-ring"),
        (7, "arcnet"),
        (8, "slip"),
        (9, "ppp"),
        (10, "fddi"),
        (50, "ppp"),
        (105, "wlan"),
        (107, "frame-relay"),
        (108, "bsd-loopback"),
        (113, "sll@1"),
        (114, "localtalk"),
        (129, "arcnet"),
        (228, "ipv4"),
        (229, "ipv6"),
        (276, "sll@2"),
    ];

    /// The protocol a frame of this link type begins with, when it is registered
    /// here. [`LinkType::RAW`] has none: the frame's own version field decides.
    pub fn protocol(self) -> Option<Grammar> {
        lookup(Self::PROTOCOLS, self.0)
    }
}

impl fmt::Display for LinkType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::LinkType;

    #[test]
    fn every_registered_link_type_names_a_catalogued_protocol() {
        for (value, name) in LinkType::PROTOCOLS {
            let grammar = LinkType(*value)
                .protocol()
                .unwrap_or_else(|| panic!("{name}"));
            assert!(grammar.name.protocol().is_some(), "{name}");
        }
        assert_eq!(LinkType::RAW.protocol(), None);
    }
}
