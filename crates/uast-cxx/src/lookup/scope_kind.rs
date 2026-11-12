#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    Namespace,
    Class,
    /// A template's parameters.
    Template,
    Enum,
    /// A function's parameters.
    Function,
}
