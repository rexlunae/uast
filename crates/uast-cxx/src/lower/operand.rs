use std::rc::Rc;

use uast_semantic::Expression;

use super::Lvalue;
use crate::sema::{Arg, Category, EntityId, TypeId};
use crate::syntax::Tokens;

/// What an expression lowered to, before the operators around it apply.
#[derive(Debug, Clone)]
pub(crate) enum Operand {
    /// A scalar value of a type (a prvalue), free of effects: the effects
    /// computing it has went to the statements before it.
    Value(Expression, TypeId),
    /// An object: where it is, its type, and whether it is an lvalue or an
    /// xvalue. A class prvalue is a temporary object, an xvalue.
    Object(Lvalue, TypeId, Category),
    /// Functions a name names, not yet called: their template arguments as
    /// written, the name argument-dependent lookup looks for, and the
    /// object a member function would run on.
    Overload {
        candidates: Vec<EntityId>,
        explicit: Option<Rc<[Arg]>>,
        name: Option<Rc<str>>,
        object: Option<(Lvalue, TypeId)>,
    },
    /// A type, as a functional cast names it.
    Type(TypeId),
    /// A braced list passed as an argument, its items not yet lowered:
    /// what it initializes is known once the function called is chosen.
    /// Its type is the items' types, a [`Type::InitList`](crate::sema::Type::InitList).
    Braced(Vec<Tokens>, TypeId),
}
