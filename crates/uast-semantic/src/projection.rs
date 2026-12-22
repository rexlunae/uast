use crate::Expression;
use serde::{Deserialize, Serialize};

/// One step from a value to a part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Projection {
    /// A record's field, or a field of the object a reference reaches.
    Field(String),
    /// An array's element at this `Fixed` index, or the element of the list a
    /// reference reaches at this `Integer` or `Fixed` index; an index outside
    /// the array or list stops the program.
    Index(Expression),
    /// The value a reference to an [`Access`](crate::TypeDefinition::Access)
    /// reaches. Reaching through a reference that reaches nothing stops the
    /// program.
    Target,
    /// The `usize`-th element of a [`Tuple`](crate::TypeDefinition::Tuple).
    TupleIndex(usize),
}
