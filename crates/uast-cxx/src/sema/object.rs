use std::rc::Rc;

use super::{EntityId, TypeId, Value};

/// A constant of class type: its non-static data members' values, its
/// bases' first, in declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Object {
    /// The class, canonical and unqualified.
    pub ty: TypeId,
    pub fields: Rc<[(EntityId, Value)]>,
}
