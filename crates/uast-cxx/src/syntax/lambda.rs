use super::{FunctionType, Tokens};

/// A lambda-expression as written: `[captures](parameters) specifiers ->
/// result { body }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Lambda {
    /// The tokens inside the capture brackets.
    pub captures: Tokens,
    /// A generic lambda's template parameters, inside their angles.
    pub template_parameters: Option<Tokens>,
    /// Its function call operator's type: `auto` for its result when no
    /// trailing return type is written, `const` unless it is `mutable`.
    pub ty: FunctionType,
    /// `static`: its call operator is a static member function.
    pub is_static: bool,
    /// The body, braces included.
    pub body: Tokens,
}
