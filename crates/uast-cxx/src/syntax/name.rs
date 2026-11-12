use super::{NamePart, UnqualifiedName};

/// A possibly qualified name.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    /// Whether it starts with `::`.
    pub global: bool,
    pub parts: Vec<NamePart>,
}

impl Name {
    pub fn last(&self) -> &NamePart {
        self.parts.last().expect("a name has a part")
    }

    pub fn identifier(&self) -> Option<&str> {
        match &self.last().name {
            UnqualifiedName::Identifier(i) => Some(i),
            _ => None,
        }
    }

    pub fn is_qualified(&self) -> bool {
        self.global || self.parts.len() > 1
    }
}
