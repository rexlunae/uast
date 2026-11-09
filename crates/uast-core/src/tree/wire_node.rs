//! The node vocabulary of the wire dialect: captures, packets and protocol data units.

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the wire dialect.
///
/// Every network protocol shares this vocabulary. Binary protocols agree on a
/// shape — a header of fixed fields, a list of options, and a payload that is
/// the next protocol's unit — and text protocols agree on another: a start
/// line, header fields and a framed body. Which protocol a [`WireNode::Unit`]
/// or [`WireNode::Message`] is written in is its `language` attribute
/// (`code:tcp`, `code:http@1.1`), so a protocol needs a name, not a dialect id.
///
/// Spans count bytes of the message, or of the capture that holds it: a
/// node's span is the bytes it was read from. A field narrower than a byte
/// carries `bit_offset` and `bits` beside a span over the bytes that hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WireNode {
    /// A capture file: its packets, link type and time resolution.
    Capture,
    /// One captured frame: its timestamp and captured and original lengths.
    Packet,
    /// One protocol's data unit: a header, options, and a payload.
    Unit,
    /// A unit's fixed header.
    Header,
    /// One field, with subfields when it is a set of flags or a packed byte.
    Field,
    /// A list of options or extensions.
    Options,
    /// One option, usually a type, a length and a value.
    Option,
    /// Bytes no reader decoded, with the `reason`: an unknown protocol, an
    /// encrypted payload, a truncated capture, or a malformed unit.
    Payload,
    /// One message of a text protocol, whose bytes are all in tokens.
    Message,
    /// A request line, a status line, or a command or reply line.
    StartLine,
    /// One `name: value` header field, continuation lines included.
    HeaderField,
    /// A message body, framed by a length, by chunks or by a terminator.
    Body,
    /// A reassembled conversation, or one direction of one.
    Flow,
}

impl WireNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 13] = [
        Self::Capture,
        Self::Packet,
        Self::Unit,
        Self::Header,
        Self::Field,
        Self::Options,
        Self::Option,
        Self::Payload,
        Self::Message,
        Self::StartLine,
        Self::HeaderField,
        Self::Body,
        Self::Flow,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Capture => "Capture",
            Self::Packet => "Packet",
            Self::Unit => "Unit",
            Self::Header => "Header",
            Self::Field => "Field",
            Self::Options => "Options",
            Self::Option => "Option",
            Self::Payload => "Payload",
            Self::Message => "Message",
            Self::StartLine => "StartLine",
            Self::HeaderField => "HeaderField",
            Self::Body => "Body",
            Self::Flow => "Flow",
        }
    }

    /// The kind a spec name names, the inverse of [`WireNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Capture => 0x01,
            Self::Packet => 0x02,
            Self::Unit => 0x03,
            Self::Header => 0x04,
            Self::Field => 0x05,
            Self::Options => 0x06,
            Self::Option => 0x07,
            Self::Payload => 0x08,
            Self::Message => 0x09,
            Self::StartLine => 0x0A,
            Self::HeaderField => 0x0B,
            Self::Body => 0x0C,
            Self::Flow => 0x0D,
        };

        NodeType::dialect(DialectId::WIRE, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::WIRE {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::WireNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_their_type_ids_and_names() {
        for kind in WireNode::ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::WIRE);
            assert_eq!(WireNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(WireNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            WireNode::from_type(NodeType::dialect(DialectId::WIRE, 0x7F)),
            None
        );
        assert_eq!(WireNode::from_type(NodeType::core(0x01)), None);
        assert_eq!(WireNode::from_name("Frame"), None);
    }
}
