#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateKind {
    /// A class or alias template: `X<int>` is a type.
    Type,
    /// A function or variable template: `f<int>` is a value.
    Value,
    Concept,
}
