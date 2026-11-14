use crate::lexer::Token;
use std::rc::Rc;

/// A call's arguments, unexpanded, and its `)`.
pub(crate) type Arguments = (Vec<Vec<Token>>, Token);

#[derive(Debug)]
pub(crate) struct Macro {
    pub(crate) function: bool,
    pub(crate) params: Vec<Rc<str>>,
    /// The last parameter takes the rest of the arguments.
    pub(crate) variadic: bool,
    pub(crate) body: Vec<Token>,
    /// Where its name was written in its `#define`.
    pub(crate) origin: crate::lexer::Origin,
}
