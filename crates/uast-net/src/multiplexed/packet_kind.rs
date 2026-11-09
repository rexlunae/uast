/// The kind of a QUIC packet with a long header, which says what follows
/// its connection ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PacketKind {
    Initial,
    ZeroRtt,
    Handshake,
    Retry,
    VersionNegotiation,
}

impl PacketKind {
    /// The kind version 1 numbers `raw` (RFC 9000 §17.2); version 2 turns
    /// its numbers round by one (RFC 9369 §3.2).
    pub(super) fn from_type(raw: u8, version_2: bool) -> Self {
        let index = if version_2 { (raw + 3) % 4 } else { raw % 4 };
        match index {
            0 => Self::Initial,
            1 => Self::ZeroRtt,
            2 => Self::Handshake,
            _ => Self::Retry,
        }
    }

    /// The packet's name as a message.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::ZeroRtt => "0rtt",
            Self::Handshake => "handshake",
            Self::Retry => "retry",
            Self::VersionNegotiation => "version_negotiation",
        }
    }
}
