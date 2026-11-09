use uast_core::{AttributeValue, NodeId};

/// The value of one field, before it becomes an attribute.
///
/// Attributes hold signed 64-bit integers, so an unsigned value that does not
/// fit is written in hexadecimal text; addresses are text in their canonical
/// spelling (`192.0.2.1`, `2001:db8::1`, `00:1b:21:3a:4f:5c`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    /// A number.
    Unsigned(u64),
    /// A number the protocol defines as two's complement: NTP's poll and
    /// precision, which are signed powers of two.
    Signed(i64),
    /// A flag.
    Flag(bool),
    /// Text: an address, a name, a version string.
    Text(String),
    /// Another node of the same tree: where a DNS compression pointer points.
    Reference(NodeId),
}

impl FieldValue {
    /// The attribute this value is written as.
    pub fn into_attribute(self) -> AttributeValue {
        match self {
            Self::Unsigned(value) => match i64::try_from(value) {
                Ok(value) => AttributeValue::Integer(value),
                Err(_) => AttributeValue::Text(format!("0x{value:016X}")),
            },
            Self::Signed(value) => AttributeValue::Integer(value),
            Self::Flag(value) => AttributeValue::Flag(value),
            Self::Text(value) => AttributeValue::Text(value),
            Self::Reference(node) => AttributeValue::NodeRef(node),
        }
    }
}

impl From<i8> for FieldValue {
    fn from(value: i8) -> Self {
        Self::Signed(i64::from(value))
    }
}

impl From<u64> for FieldValue {
    fn from(value: u64) -> Self {
        Self::Unsigned(value)
    }
}

impl From<u32> for FieldValue {
    fn from(value: u32) -> Self {
        Self::Unsigned(value.into())
    }
}

impl From<u16> for FieldValue {
    fn from(value: u16) -> Self {
        Self::Unsigned(value.into())
    }
}

impl From<u8> for FieldValue {
    fn from(value: u8) -> Self {
        Self::Unsigned(value.into())
    }
}

impl From<bool> for FieldValue {
    fn from(value: bool) -> Self {
        Self::Flag(value)
    }
}

impl From<String> for FieldValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for FieldValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::FieldValue;
    use uast_core::AttributeValue;

    #[test]
    fn values_beyond_an_attribute_integer_are_hex_text() {
        assert_eq!(
            FieldValue::from(7u8).into_attribute(),
            AttributeValue::Integer(7)
        );
        assert_eq!(
            FieldValue::from(u64::MAX).into_attribute(),
            AttributeValue::Text("0xFFFFFFFFFFFFFFFF".to_string())
        );
    }
}
