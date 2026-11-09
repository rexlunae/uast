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
