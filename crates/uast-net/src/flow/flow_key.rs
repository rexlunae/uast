use crate::PortNumber;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::IpAddr;

/// One direction of a TCP conversation: who sends, and to whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FlowKey {
    /// The sender's address.
    pub source: IpAddr,
    /// The sender's port.
    pub source_port: PortNumber,
    /// The receiver's address.
    pub destination: IpAddr,
    /// The receiver's port.
    pub destination_port: PortNumber,
}

impl FlowKey {
    /// The other direction of the same conversation.
    pub fn reversed(self) -> Self {
        Self {
            source: self.destination,
            source_port: self.destination_port,
            destination: self.source,
            destination_port: self.source_port,
        }
    }
}

impl fmt::Display for FlowKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} port {} to {} port {}",
            self.source, self.source_port.0, self.destination, self.destination_port.0
        )
    }
}
