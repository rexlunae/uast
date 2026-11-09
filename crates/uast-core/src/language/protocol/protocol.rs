//! A network protocol's catalog entry.

use super::{ByteOrderRule, ProtocolLayer, ProtocolRevision, ProtocolStatus, WireEncoding};
use crate::language::{Grammar, GrammarName, GrammarVersion};

/// What the repository knows about a network protocol before reading any of
/// its messages: the layer it sits at, how it is written on the wire, how it
/// orders its bytes, whether it is still in use, and the document that defines
/// it.
///
/// A protocol is an artificial language, so its identity is a [`GrammarName`]
/// written `code:<name>[@<version>]` (`code:tcp`, `code:http@2`,
/// `code:ssl@3.0`), and this entry is looked up from it rather than stored on
/// every node. Obsolete protocols are catalogued beside current ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Protocol {
    /// The grammar name the protocol is written as.
    pub name: GrammarName,
    /// The protocol's usual title.
    pub title: &'static str,
    /// Where it sits in the stack.
    pub layer: ProtocolLayer,
    /// How it is written on the wire, when no version says otherwise.
    pub encoding: WireEncoding,
    /// Whether it is still in use, when no version says otherwise.
    pub status: ProtocolStatus,
    /// How it orders multi-byte fields, when no version says otherwise.
    pub byte_order: ByteOrderRule,
    /// The document that defines it: an RFC, a standard, or a vendor specification.
    pub standard: &'static str,
    /// The versions that differ on the wire, oldest first; empty when one
    /// grammar covers every version the catalog knows.
    pub revisions: &'static [ProtocolRevision],
}

impl Protocol {
    /// Every catalogued protocol, by layer and then roughly by importance.
    pub const CATALOG: &'static [Protocol] = super::catalog::CATALOG;

    /// The entry for a protocol name.
    pub fn of(name: GrammarName) -> Option<&'static Protocol> {
        Self::CATALOG.iter().find(|protocol| protocol.name == name)
    }

    /// The entry for a grammar, when it names a protocol. A version the
    /// catalog does not list still finds the protocol; [`Protocol::revision`]
    /// is how to tell.
    pub fn of_grammar(grammar: &Grammar) -> Option<&'static Protocol> {
        Self::of(grammar.name)
    }

    /// The listed version a grammar version names.
    pub fn revision(&self, version: &GrammarVersion) -> Option<&'static ProtocolRevision> {
        self.revisions
            .iter()
            .find(|revision| revision.version == version.as_str())
    }

    /// The status of a version, or of the protocol when the version is not
    /// given or not listed.
    pub fn status_of(&self, version: Option<&GrammarVersion>) -> ProtocolStatus {
        version
            .and_then(|version| self.revision(version))
            .map_or(self.status, |revision| revision.status)
    }

    /// The encoding of a version, or of the protocol when the version is not
    /// given or not listed.
    pub fn encoding_of(&self, version: Option<&GrammarVersion>) -> WireEncoding {
        version
            .and_then(|version| self.revision(version))
            .map_or(self.encoding, |revision| revision.encoding)
    }

    /// The byte-order rule of a version, or of the protocol when the version
    /// is not given or not listed.
    pub fn byte_order_of(&self, version: Option<&GrammarVersion>) -> ByteOrderRule {
        version
            .and_then(|version| self.revision(version))
            .map_or(self.byte_order, |revision| revision.byte_order)
    }
}

impl GrammarName {
    /// The protocol catalog entry for this name, when it names a protocol.
    pub fn protocol(self) -> Option<&'static Protocol> {
        Protocol::of(self)
    }
}
