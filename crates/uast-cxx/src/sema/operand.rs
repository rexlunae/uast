use std::rc::Rc;

use super::{Arg, Category, EntityId, TypeId};

/// What part of an expression is, before the operators around it apply.
#[derive(Debug, Clone)]
pub(crate) enum Operand {
    /// A value of a type.
    Value(TypeId, Category),
    /// Functions a name names, not yet called: their template arguments
    /// as written, and the name argument-dependent lookup may find more
    /// of.
    Overload {
        candidates: Vec<EntityId>,
        arguments: Option<Vec<Arg>>,
        name: Option<Rc<str>>,
    },
    /// A type, as a functional cast's or a qualified name's.
    Type(TypeId),
}
