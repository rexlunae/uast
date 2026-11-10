use crate::Expression;
use serde::{Deserialize, Serialize};

/// One step from a value to a part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Projection {
    /// A record's field.
    Field(String),
    /// An array's element at this `Fixed` index; an index outside the array
    /// stops the program.
    Index(Expression),
}
