use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::Grammar;

/// An EtherType: the 16-bit field after an Ethernet frame's addresses that
/// says what protocol its payload is, from the IEEE registry.
///
/// Values below 0x0600 are not EtherTypes but IEEE 802.3 lengths, and the
/// payload then begins with an 802.2 LLC header; [`EtherType::is_length`]
/// is how a reader tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EtherType(pub u16);

impl EtherType {
    /// IPv4.
    pub const IPV4: Self = Self(0x0800);
    /// ARP.
    pub const ARP: Self = Self(0x0806);
    /// IPv6.
    pub const IPV6: Self = Self(0x86DD);
    /// An IEEE 802.1Q VLAN tag.
    pub const VLAN: Self = Self(0x8100);

    /// The registered EtherTypes this repository names a protocol for.
    const PROTOCOLS: &'static [(u16, &'static str)] = &[
        (0x0800, "ipv4"),
        (0x0805, "x25"),
        (0x0806, "arp"),
        (0x6003, "decnet"),
        (0x6558, "ethernet"),
        (0x8035, "rarp"),
        (0x809B, "ddp"),
        (0x8100, "vlan"),
        (0x8137, "ipx"),
        (0x86DD, "ipv6"),
        (0x8809, "lacp"),
        (0x880B, "ppp"),
        (0x8847, "mpls"),
        (0x8848, "mpls"),
        (0x8863, "pppoe"),
        (0x8864, "pppoe"),
        (0x88A8, "vlan"),
        (0x88CC, "lldp"),
    ];

    /// Whether this value is an IEEE 802.3 length rather than a type.
    pub const fn is_length(self) -> bool {
        self.0 <= 1500
    }

    /// The protocol a payload of this type is written in, when it is registered here.
    pub fn protocol(self) -> Option<Grammar> {
        lookup(Self::PROTOCOLS, self.0)
    }
}

impl fmt::Display for EtherType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:04X}", self.0)
    }
}

/// The grammar a numbering table names for a key: `name` or `name@version`.
pub(crate) fn lookup<K: PartialEq + Copy>(table: &[(K, &str)], key: K) -> Option<Grammar> {
    table
        .iter()
        .find(|(k, _)| *k == key)
        .and_then(|(_, name)| name.parse::<Grammar>().ok())
}

#[cfg(test)]
mod tests {
    use super::EtherType;

    #[test]
    fn every_registered_type_names_a_catalogued_protocol() {
        for (value, name) in EtherType::PROTOCOLS {
            let grammar = EtherType(*value)
                .protocol()
                .unwrap_or_else(|| panic!("{name}"));
            assert!(grammar.name.protocol().is_some(), "{name}");
        }
        assert_eq!(EtherType::IPV6.protocol().unwrap().name.as_str(), "ipv6");
        assert!(EtherType(0x05DC).is_length());
        assert!(!EtherType::IPV4.is_length());
        assert_eq!(EtherType(0x1234).protocol(), None);
        assert_eq!(EtherType::ARP.to_string(), "0x0806");
    }
}
