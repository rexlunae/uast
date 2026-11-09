//! The layer a network protocol sits at.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Where a protocol sits in the stack, which is what decides what its payload
/// can be and what can carry it.
///
/// The layers are the Internet's (RFC 1122) with the two OSI layers that
/// protocols still name themselves by, and one more for the files packets are
/// captured into, which are not on the wire but are how packets arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolLayer {
    /// A file that records packets: pcap, pcapng, snoop.
    Capture,
    /// One hop of a physical or virtual link: Ethernet, PPP, Token Ring.
    Link,
    /// Addressing and routing between networks: IPv4, IPv6, IPX.
    Internet,
    /// End-to-end delivery between hosts: TCP, UDP, SCTP, QUIC.
    Transport,
    /// A session, security or tunnel layer over a transport: TLS, SSH, NetBIOS.
    Session,
    /// An encoding other protocols are written in: ASN.1, HPACK, X.509.
    Presentation,
    /// What an application says: HTTP, DNS, SMTP.
    Application,
}

impl ProtocolLayer {
    /// The layer's name as written in the catalog and the wire form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::Link => "link",
            Self::Internet => "internet",
            Self::Transport => "transport",
            Self::Session => "session",
            Self::Presentation => "presentation",
            Self::Application => "application",
        }
    }
}

impl fmt::Display for ProtocolLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
