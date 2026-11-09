use serde::{Deserialize, Serialize};
use std::fmt;

/// What one pcapng block is, from its 32-bit block type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PcapngBlockKind {
    /// Opens a section and states its byte order (`0x0A0D0D0A`).
    SectionHeader,
    /// Describes one interface: its link type, snap length and options (1).
    InterfaceDescription,
    /// The obsolete packet block, replaced by the enhanced one (2).
    Packet,
    /// A packet with no interface id or timestamp (3).
    SimplePacket,
    /// Names for addresses (4).
    NameResolution,
    /// Counters for one interface (5).
    InterfaceStatistics,
    /// A packet with its interface, timestamp and options (6).
    EnhancedPacket,
    /// Keys and secrets to decrypt the capture (`0x0A`).
    DecryptionSecrets,
    /// A vendor's own block (`0x0BAD`, `0x40000BAD`).
    Custom,
    /// A type this reader does not know.
    Other(u32),
}

impl PcapngBlockKind {
    /// The kind a block type names.
    pub const fn of(block_type: u32) -> Self {
        match block_type {
            0x0A0D_0D0A => Self::SectionHeader,
            1 => Self::InterfaceDescription,
            2 => Self::Packet,
            3 => Self::SimplePacket,
            4 => Self::NameResolution,
            5 => Self::InterfaceStatistics,
            6 => Self::EnhancedPacket,
            0x0A => Self::DecryptionSecrets,
            0x0BAD | 0x4000_0BAD => Self::Custom,
            other => Self::Other(other),
        }
    }

    /// The kind's name as written in the `block` attribute.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SectionHeader => "section_header",
            Self::InterfaceDescription => "interface_description",
            Self::Packet => "packet",
            Self::SimplePacket => "simple_packet",
            Self::NameResolution => "name_resolution",
            Self::InterfaceStatistics => "interface_statistics",
            Self::EnhancedPacket => "enhanced_packet",
            Self::DecryptionSecrets => "decryption_secrets",
            Self::Custom => "custom",
            Self::Other(_) => "other",
        }
    }

    /// Whether the block carries a captured packet.
    pub const fn carries_packet(self) -> bool {
        matches!(
            self,
            Self::Packet | Self::SimplePacket | Self::EnhancedPacket
        )
    }
}

impl fmt::Display for PcapngBlockKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
