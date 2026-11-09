//! One version of a protocol that differs on the wire.

use super::{ByteOrderRule, ProtocolStatus, WireEncoding};
use crate::language::GrammarVersion;

/// One version of a protocol whose messages differ on the wire from the
/// others', named the way the `code:<name>@<version>` form writes it.
///
/// A version can change more than the status: HTTP/1.1 is text and HTTP/2 is
/// binary, so the encoding and the byte order are per version too.
///
/// Revisions exist only in the catalog, which is built at compile time; the
/// version is kept as the literal it was written as, and a test parses every
/// one as a [`GrammarVersion`], so [`ProtocolRevision::version`] always has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProtocolRevision {
    version: &'static str,
    status: ProtocolStatus,
    encoding: WireEncoding,
    byte_order: ByteOrderRule,
}

impl ProtocolRevision {
    /// A version, its status, its encoding and its byte order, for the catalog.
    pub(crate) const fn new(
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

impl ProtocolRevision {
    /// The version, as written after the `@`: `1.1`, `2c`, `0-9-1`.
    pub fn version(&self) -> GrammarVersion {
        self.version
            .parse()
            .expect("every catalogued version is checked to parse")
    }

    /// Whether the version written after the `@` is this one.
    pub fn is(&self, version: &GrammarVersion) -> bool {
        self.version == version.as_str()
    }

    /// Whether this version is still in use.
    pub const fn status(&self) -> ProtocolStatus {
        self.status
    }

    /// How this version is written on the wire.
    pub const fn encoding(&self) -> WireEncoding {
        self.encoding
    }

    /// How this version orders its multi-byte fields.
    pub const fn byte_order(&self) -> ByteOrderRule {
        self.byte_order
    }
}
