use std::rc::Rc;

use super::{EntityId, FunctionKind};
use crate::syntax::{Definition, Tokens, TypeName};

/// A function or member function declaration.
#[derive(Debug, Clone)]
pub struct Function {
    pub kind: FunctionKind,
    pub ty: Rc<TypeName>,
    pub definition: Definition,
    pub is_static: bool,
    pub is_virtual: bool,
    pub constexpr: bool,
    /// A function template's parameters.
    pub parameters: Option<Vec<EntityId>>,
    /// The symbol name from an `asm("...")` / `__asm("...")` label, if written.
    pub asm_label: Option<Rc<str>>,
    /// Trailing `requires` clause on the declarator, if written.
    pub trailing_requires: Option<Tokens>,
}
