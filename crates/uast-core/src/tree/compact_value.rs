use serde::{Deserialize, Serialize};

use super::{AttributeValue, NodeId};

/// An attribute value as a [`CompactTree`](super::CompactTree) writes it in
/// its kind table: the bare JSON value rather than a tagged one. Text is a
/// string, a flag a boolean, an integer a number, a node reference
/// `{"node": id}`, and an attribute whose value is the node's own source text
/// the empty object `{}`, so all five stay distinguishable without a tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum CompactValue {
    Text(String),
    Flag(bool),
    Integer(i64),
    NodeRef { node: NodeId },
    Source(SourceMarker),
}

/// The empty object that marks a value held in the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceMarker {}

impl From<&AttributeValue> for CompactValue {
    fn from(value: &AttributeValue) -> Self {
        match value {
            AttributeValue::Text(s) => Self::Text(s.clone()),
            AttributeValue::Flag(b) => Self::Flag(*b),
            AttributeValue::Integer(i) => Self::Integer(*i),
            AttributeValue::NodeRef(id) => Self::NodeRef { node: *id },
        }
    }
}

impl CompactValue {
    /// The attribute value, or `None` for [`Source`](Self::Source), which
    /// names a value held in the source rather than here.
    pub(crate) fn into_attribute(self) -> Option<AttributeValue> {
        match self {
            Self::Text(s) => Some(AttributeValue::Text(s)),
            Self::Flag(b) => Some(AttributeValue::Flag(b)),
            Self::Integer(i) => Some(AttributeValue::Integer(i)),
            Self::NodeRef { node } => Some(AttributeValue::NodeRef(node)),
            Self::Source(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AttributeValue, CompactValue, NodeId};

    #[test]
    fn every_variant_round_trips_untagged() {
        for value in [
            AttributeValue::Text("7".into()),
            AttributeValue::Flag(true),
            AttributeValue::Integer(-7),
            AttributeValue::NodeRef(NodeId::new(7)),
        ] {
            let json = serde_json::to_string(&CompactValue::from(&value)).expect("serializes");
            let back: CompactValue = serde_json::from_str(&json).expect("deserializes");
            assert_eq!(back.into_attribute(), Some(value), "{json}");
        }
        let source: CompactValue = serde_json::from_str("{}").expect("deserializes");
        assert_eq!(source, CompactValue::Source(super::SourceMarker {}));
        assert!(serde_json::from_str::<CompactValue>(r#"{"other":1}"#).is_err());
    }
}
