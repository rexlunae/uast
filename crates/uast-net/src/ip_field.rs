//! The IP header fields the flow reader reads back from a dissected packet.

/// A field of an IPv4 or IPv6 packet's tree that the flow reader consumes.
/// The dissectors write each under [`IpField::name`] and the flow reader looks
/// it up by the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum IpField {
    Source,
    Destination,
}

impl IpField {
    /// The field name written into the wire tree.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Destination => "destination",
        }
    }
}
