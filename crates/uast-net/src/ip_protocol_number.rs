use crate::ether_type::lookup;
use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::Grammar;

/// An IP protocol number: IPv4's protocol field and IPv6's next-header field,
/// from the IANA registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IpProtocolNumber(pub u8);

impl IpProtocolNumber {
    /// ICMP.
    pub const ICMP: Self = Self(1);
    /// TCP.
    pub const TCP: Self = Self(6);
    /// UDP.
    pub const UDP: Self = Self(17);
    /// SCTP.
    pub const SCTP: Self = Self(132);
    /// UDP-Lite.
    pub const UDP_LITE: Self = Self(136);

    const PROTOCOLS: &'static [(u8, &'static str)] = &[
        (1, "icmp"),
        (2, "igmp"),
        (4, "ipip"),
        (6, "tcp"),
        (17, "udp"),
        (33, "dccp"),
        (41, "ipv6"),
        (47, "gre"),
        (50, "esp"),
        (51, "ah"),
        (58, "icmpv6"),
        (80, "clnp"),
        (89, "ospf"),
        (103, "pim"),
        (112, "vrrp"),
        (115, "l2tp-ip"),
        (124, "isis"),
        (132, "sctp"),
        (136, "udp-lite"),
        (137, "mpls"),
    ];

    /// The protocol a payload with this number is written in, when it is registered here.
    pub fn protocol(self) -> Option<Grammar> {
        lookup(Self::PROTOCOLS, self.0)
    }
}

impl fmt::Display for IpProtocolNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::IpProtocolNumber;

    #[test]
    fn every_registered_number_names_a_catalogued_protocol() {
        for (value, name) in IpProtocolNumber::PROTOCOLS {
            let grammar = IpProtocolNumber(*value)
                .protocol()
                .unwrap_or_else(|| panic!("{name}"));
            assert!(grammar.name.protocol().is_some(), "{name}");
        }
        assert_eq!(
            IpProtocolNumber::TCP.protocol().unwrap().name.as_str(),
            "tcp"
        );
        assert_eq!(
            IpProtocolNumber(253).protocol(),
            None,
            "reserved for experiments"
        );
    }
}
