use std::rc::Rc;

use super::{EntityId, TypeId, Value};
use crate::syntax::Tokens;

/// A template argument.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Arg {
    Type(TypeId),
    Value(Value),
    /// A value as written (`kTag`), in a type as written.
    Written(Value, Rc<str>),
    Template(EntityId),
    Pack(Rc<[Arg]>),
    /// An expression whose value depends on a template's parameters: its
    /// tokens, and the scope it was written in.
    Dependent(Tokens, EntityId),
}
