//! How a protocol decides the order of its multi-byte fields.

use crate::ByteOrder;
use serde::{Deserialize, Serialize};
use std::fmt;

/// How a protocol decides the byte order of its multi-byte fields.
///
/// Byte order is a fact of the grammar, and it is stated once, here, wherever
/// the grammar fixes it: an IPv4 header is big-endian ("network byte order")
/// in every packet, so no node of an IPv4 tree repeats it. Only a
/// [`ByteOrderRule::Declared`] protocol puts a `byte_order` attribute in its
/// trees, on the node the declaration governs, because only there does the
/// same bytes' meaning depend on which order the message chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByteOrderRule {
    /// Every message uses this order.
    Fixed(ByteOrder),
    /// Each message (or file, or connection) says which order it uses: a pcap
    /// file's magic number, a pcapng section's byte-order magic, a DCE/RPC
    /// data representation label, the first byte of an X11 connection.
    Declared,
    /// No field is wider than a byte, or the protocol is text: byte order
    /// cannot change what a message means.
    Unordered,
}

impl ByteOrderRule {
    /// The order a message uses when the grammar fixes it.
    pub const fn fixed(self) -> Option<ByteOrder> {
        match self {
            Self::Fixed(order) => Some(order),
            Self::Declared | Self::Unordered => None,
        }
    }

    /// Whether a tree of this protocol must say which order it was read in.
    pub const fn is_declared(self) -> bool {
        matches!(self, Self::Declared)
    }
}

impl fmt::Display for ByteOrderRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(order) => write!(f, "{}-endian", order.name()),
            Self::Declared => f.write_str("declared"),
            Self::Unordered => f.write_str("unordered"),
        }
    }
}
