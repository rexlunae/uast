use crate::{Demux, PayloadReason};

/// What a payload is, as its unit says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// A protocol named by a registry value, to be read as a unit.
    Protocol(Demux),
    /// Bytes no unit reads, and why.
    Opaque(PayloadReason),
}
