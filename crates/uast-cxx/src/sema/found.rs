use super::{EntityId, TypeId};

/// What a name was found to mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Found {
    Entity(EntityId),
    Type(TypeId),
}
