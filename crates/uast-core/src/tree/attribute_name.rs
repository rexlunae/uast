use super::AttributeKey;

/// Anything that names a node attribute: a core [`AttributeKey`], a
/// dialect's own key type, or the key text itself.
///
/// This is the open half of the key vocabulary. A dialect with a fixed set of
/// keys of its own implements it for an enum of them; a `&str` is accepted for
/// a key read from input (a format's own field name) and for keys not yet
/// given a type.
pub trait AttributeName {
    /// The key as it is written in a tree.
    fn attribute_name(&self) -> &str;
}

impl AttributeName for AttributeKey {
    fn attribute_name(&self) -> &str {
        self.as_str()
    }
}

impl AttributeName for str {
    fn attribute_name(&self) -> &str {
        self
    }
}

impl AttributeName for String {
    fn attribute_name(&self) -> &str {
        self
    }
}

impl<T: AttributeName + ?Sized> AttributeName for &T {
    fn attribute_name(&self) -> &str {
        (**self).attribute_name()
    }
}

#[cfg(test)]
mod tests {
    use super::{AttributeKey, AttributeName};

    #[test]
    fn every_name_spells_its_key() {
        assert_eq!(AttributeKey::Role.attribute_name(), "role");
        let key = &AttributeKey::Role;
        assert_eq!(key.attribute_name(), "role");
        assert_eq!("dialect_key".attribute_name(), "dialect_key");
        assert_eq!(String::from("x").attribute_name(), "x");
    }
}
