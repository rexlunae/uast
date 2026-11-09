//! One version of a protocol that differs on the wire.

use super::{ByteOrderRule, ProtocolStatus, WireEncoding};

/// One version of a protocol whose messages differ on the wire from the
/// others', named the way the `code:<name>@<version>` form writes it.
///
/// A version can change more than the status: HTTP/1.1 is text and HTTP/2 is
/// binary, so the encoding and the byte order are per version too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProtocolRevision {
    /// The version as written after the `@`: `1.1`, `2c`, `0-9-1`.
    pub version: &'static str,
    /// Whether this version is still in use.
    pub status: ProtocolStatus,
    /// How this version is written on the wire.
    pub encoding: WireEncoding,
    /// How this version orders its multi-byte fields.
    pub byte_order: ByteOrderRule,
}

impl ProtocolRevision {
    /// A version, its status, its encoding and its byte order.
    pub const fn new(
        version: &'static str,
        status: ProtocolStatus,
        encoding: WireEncoding,
        byte_order: ByteOrderRule,
    ) -> Self {
        Self {
            version,
            status,
            encoding,
            byte_order,
        }
    }
}
