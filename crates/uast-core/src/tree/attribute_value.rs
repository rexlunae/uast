use serde::{Deserialize, Serialize};

use super::NodeId;

/// The value of one node attribute (spec 0001 §5.3): a string, a boolean,
/// a signed integer, or a reference to another node of the same tree.
///
/// The classification mirrors the serialization tags of spec 0002 §2.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttributeValue {
    Text(String),
    Flag(bool),
    Integer(i64),
    NodeRef(NodeId),
}

impl AttributeValue {
    /// The text value, when this is a `Text`.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AttributeValue, NodeId};

    #[test]
    fn text_values_are_read_back() {
        let value = AttributeValue::Text("word".to_string());
        assert_eq!(value.as_text(), Some("word"));
        assert_eq!(AttributeValue::NodeRef(NodeId::new(7)).as_text(), None);
    }
}
