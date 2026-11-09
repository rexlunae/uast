use serde::{Deserialize, Serialize};
use std::fmt;

/// Why bytes were left as a payload rather than read as a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadReason {
    /// The unit named no protocol for its payload, or one no registry here knows.
    Unknown,
    /// The protocol is known, and no reader for it is registered.
    Undecoded,
    /// The bytes are encrypted.
    Encrypted,
    /// A reader refused the bytes: they break a rule of the protocol they were
    /// said to be in, or end before it does.
    Malformed,
    /// The bytes end before the unit they were said to be does: a capture
    /// that kept only the first bytes of each packet, or a cut-off file.
    Truncated,
    /// Opaque application data the protocol carries without interpreting.
    Data,
    /// One piece of a unit split across several, as an IP fragment is: read
    /// once the pieces are put back together, not alone.
    Fragment,
}

impl PayloadReason {
    /// The reason as written in the `reason` attribute.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Undecoded => "undecoded",
            Self::Encrypted => "encrypted",
            Self::Malformed => "malformed",
            Self::Truncated => "truncated",
            Self::Data => "data",
            Self::Fragment => "fragment",
        }
    }
}

impl fmt::Display for PayloadReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
