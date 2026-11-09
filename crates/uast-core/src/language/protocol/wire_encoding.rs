//! Whether a protocol is written in bytes or in text.

use serde::{Deserialize, Serialize};
use std::fmt;

/// How a protocol's messages are written on the wire.
///
/// This decides what a tree of one of its messages holds: text protocols keep
/// every byte in a token, so the message writes back out byte for byte; binary
/// ones locate every field by a byte span and keep the bytes beside the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireEncoding {
    /// Fixed-layout fields, lengths and type–length–value records.
    Binary,
    /// Lines of text: commands, status lines and header fields. A framed body
    /// (an HTTP entity, a STOMP frame's body) may hold any bytes, but it is a
    /// payload the message carries, not part of the protocol's own text.
    Text,
    /// Text and bytes both belong to the protocol: SSH opens with a text
    /// version line and then switches to binary packets, Telnet interleaves
    /// option bytes with text, and RESP frames its values in text but writes
    /// each bulk string as length-prefixed bytes that need not be text at all.
    Mixed,
}

impl WireEncoding {
    /// The encoding's name as written in the catalog and the wire form.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Binary => "binary",
            Self::Text => "text",
            Self::Mixed => "mixed",
        }
    }
}

impl fmt::Display for WireEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
