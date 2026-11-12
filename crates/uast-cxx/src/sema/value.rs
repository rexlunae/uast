use super::{EntityId, ObjectId, TypeId};

/// The value of a constant expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Value {
    /// An integer, `bool`, character or enumerator, with its type.
    Integer(i128, TypeId),
    /// The address of an entity, or a reference to it.
    Address(EntityId),
    Null,
    /// A constant of class type.
    Object(ObjectId),
}

impl Value {
    pub fn integer(self) -> Option<i128> {
        match self {
            Value::Integer(i, _) => Some(i),
            Value::Null => Some(0),
            Value::Address(_) | Value::Object(_) => None,
        }
    }
}
