use crate::TypeId;
use serde::{Deserialize, Serialize};

/// What a frontend states of a record whose values say which record
/// they are ([`Claims::tagged`](crate::Claims::tagged)): the interface
/// it implements, and the number each value of it holds in a field of
/// its own, which no value of another record of the interface holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tagged {
    /// The [`Interface`](crate::TypeDefinition::Interface).
    pub interface: TypeId,
    /// The record's first field, 64 bits wide, that holds the number.
    pub field: String,
    /// The number.
    pub tag: u64,
}
