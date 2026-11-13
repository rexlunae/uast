use super::Tokens;
use std::rc::Rc;

/// An attribute, `[[ns::name(args)]]` or `__attribute__((name(args)))`.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    /// `clang` in `clang::annotate`; none for a plain or GNU name.
    pub namespace: Option<Rc<str>>,
    pub name: Rc<str>,
    /// The tokens between its parentheses, when it has them.
    pub arguments: Option<Tokens>,
    /// The token of its name.
    pub at: usize,
}
