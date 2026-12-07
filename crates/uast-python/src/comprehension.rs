//! The four comprehension forms Python has.

/// A comprehension, as the grammar names it. It is read from the tree-sitter
/// kind once, where the lowering starts on it, and carried as this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Comprehension {
    /// `[x for x in xs]`.
    List,
    /// `{x for x in xs}`.
    Set,
    /// `{k: v for k, v in xs}`.
    Dict,
    /// `(x for x in xs)`.
    Generator,
}

impl Comprehension {
    /// The comprehension the tree-sitter kind `kind` names, `None` for any
    /// other kind.
    pub(crate) fn from_kind(kind: &str) -> Option<Self> {
        match kind {
            "list_comprehension" => Some(Comprehension::List),
            "set_comprehension" => Some(Comprehension::Set),
            "dictionary_comprehension" => Some(Comprehension::Dict),
            "generator_expression" => Some(Comprehension::Generator),
            _ => None,
        }
    }
}
