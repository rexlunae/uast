use super::{Attribute, DeclarationKind};

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub kind: DeclarationKind,
    pub attributes: Vec<Attribute>,
    /// Its first token.
    pub at: usize,
}
