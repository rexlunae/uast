use serde::{Deserialize, Serialize};

use crate::sema::EntityId;

/// What a cursor points at: the unit, a declaration, or a part of one
/// libclang shows as a cursor of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cursor {
    /// The translation unit.
    Unit,
    /// A declaration.
    Entity(EntityId),
    /// The `index`th base specifier of a class's definition.
    Base { record: EntityId, index: u32 },
    /// The `index`th attribute libclang shows of a declaration.
    Attribute { entity: EntityId, index: u32 },
    /// The `index`th macro definition read.
    Macro(u32),
    /// A name in an expression of a declaration's type (a template
    /// argument, an array bound) that refers to `target`, at token `at`.
    Reference { target: EntityId, at: u32 },
}
