use super::{Tokens, TypeName};

#[derive(Debug, Clone, PartialEq)]
pub enum TemplateArgument {
    Type(TypeName),
    /// An expression; or a name that may be a type or a value until it is
    /// looked up.
    Expression(Tokens),
    /// Followed by `...`.
    Pack(Box<TemplateArgument>),
}
