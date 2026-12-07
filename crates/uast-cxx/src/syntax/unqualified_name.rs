use super::{Operator, Tokens, TypeName};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum UnqualifiedName {
    Identifier(Rc<str>),
    /// `operator+`, `operator()`, `operator new[]`: the operator named.
    Operator(Operator),
    /// `operator T`.
    Conversion(Box<TypeName>),
    /// `operator""_x`.
    Literal(Rc<str>),
    /// `~T`.
    Destructor(Rc<str>),
    /// `decltype(...)` as a nested-name-specifier.
    Decltype(Tokens),
}
