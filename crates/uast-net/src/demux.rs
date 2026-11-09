use crate::{EtherType, IpProtocolNumber, LinkType, PortNumber, Transport};
use uast_core::Grammar;

/// What a unit says about the protocol of its payload.
///
/// A unit names its payload by a number from some registry, and the number
/// space is part of the claim: 6 is TCP as an IP protocol number and nothing
/// as an EtherType. A dissector hands one of these on, and the table resolves
/// it to a grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Demux {
    /// An Ethernet, SNAP or VLAN type field.
    EtherType(EtherType),
    /// An IPv4 protocol or IPv6 next-header field.
    IpProtocol(IpProtocolNumber),
    /// A pair of ports on a transport; the registered one decides.
    Ports {
        /// The transport the ports belong to.
        transport: Transport,
        /// The sender's port.
        source: PortNumber,
        /// The receiver's port.
        destination: PortNumber,
    },
    /// A capture's link type.
    LinkType(LinkType),
    /// An IP packet whose own version field says which IP it is.
    IpVersion,
    /// A protocol the unit names outright: a SNAP header with an OUI, an
    /// ALPN identifier, a negotiated upgrade.
    Grammar(Grammar),
}

impl Demux {
    /// The grammar this names for a payload whose first byte is `first`, when
    /// the registry knows the value.
    pub fn resolve(&self, first: Option<u8>) -> Option<Grammar> {
        match self {
            Self::EtherType(value) => value.protocol(),
            Self::IpProtocol(value) => value.protocol(),
            Self::Ports {
                transport,
                source,
                destination,
            } => PortNumber::conversation(*source, *destination, *transport),
            Self::LinkType(LinkType::RAW) | Self::IpVersion => match first.map(|byte| byte >> 4) {
                Some(4) => "ipv4".parse().ok(),
                Some(6) => "ipv6".parse().ok(),
                _ => None,
            },
            Self::LinkType(value) => value.protocol(),
            Self::Grammar(grammar) => Some(grammar.clone()),
        }
    }
}
