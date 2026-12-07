//! The TCP header fields the flow reader reads back from a dissected segment.

/// A field of a TCP segment's tree that the flow reader consumes. The
/// dissector writes each under [`TcpField::name`] and the flow reader looks it
/// up by the same name, so the two stages cannot drift apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TcpField {
    SourcePort,
    DestinationPort,
    Sequence,
    DataOffset,
    Syn,
    Fin,
    Rst,
}

impl TcpField {
    /// The field name written into the wire tree.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::SourcePort => "source_port",
            Self::DestinationPort => "destination_port",
            Self::Sequence => "sequence",
            Self::DataOffset => "data_offset",
            Self::Syn => "syn",
            Self::Fin => "fin",
            Self::Rst => "rst",
        }
    }
}
