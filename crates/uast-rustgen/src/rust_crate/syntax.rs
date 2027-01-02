/// One Rust syntax node or token, before it is placed in a [`uast_core::Tree`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Syntax {
    pub kind: String,
    pub field: Option<String>,
    pub named: bool,
    /// Token text, for a leaf.
    pub text: Option<String>,
    pub children: Vec<Syntax>,
}

impl Syntax {
    /// A named node with children.
    pub fn node(kind: &str, children: Vec<Syntax>) -> Self {
        Self {
            kind: kind.into(),
            field: None,
            named: true,
            text: None,
            children,
        }
    }
    /// An anonymous token: punctuation or a keyword, whose kind is its text.
    pub fn token(text: &str) -> Self {
        Self {
            kind: text.into(),
            field: None,
            named: false,
            text: Some(text.into()),
            children: vec![],
        }
    }
    /// A named leaf, such as an `identifier` or `integer_literal`.
    pub fn leaf(kind: &str, text: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            field: None,
            named: true,
            text: Some(text.into()),
            children: vec![],
        }
    }
    /// The same node as the parent's `field` child.
    pub fn at(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }
}
