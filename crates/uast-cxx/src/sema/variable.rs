use std::rc::Rc;

use super::EntityId;
use crate::syntax::{TemplateArgument, Tokens, TypeName};

/// A variable, or a static data member.
#[derive(Debug, Clone)]
pub struct Variable {
    pub ty: Rc<TypeName>,
    pub initializer: Option<Tokens>,
    pub constexpr: bool,
    pub is_static: bool,
    /// Declared `extern`, or in a one-declaration `extern "C"`.
    pub is_extern: bool,
    /// Declared `inline`.
    pub is_inline: bool,
    /// Defined by a declaration outside its class or namespace
    /// (`int A::n = 1;`), which gave it its initializer, if any: the token
    /// that declaration's name is at, where its initializer runs in order.
    pub defined_outside: Option<usize>,
    /// A variable template's parameters.
    pub parameters: Option<Vec<EntityId>>,
    /// A variable template specialization's arguments, as written.
    pub written_arguments: Option<Rc<[TemplateArgument]>>,
}
