use std::rc::Rc;

use super::{EntityId, EntityKind};
use crate::syntax::Attribute;

/// A declared thing: a namespace, class, field, alias, template parameter
/// and so on, as a compiler's front end knows it. Each declaration of a
/// thing is an entity of its own, as each is a cursor to libclang; a class
/// declared then defined is two, the first of which names the class.
#[derive(Debug, Clone)]
pub struct Entity {
    pub kind: EntityKind,
    /// Empty when it has none.
    pub name: Rc<str>,
    /// The scope it is a member of.
    pub parent: Option<EntityId>,
    /// The token that names it, or begins it when it has no name.
    pub at: Option<usize>,
    pub attributes: Rc<[Attribute]>,
    /// What it declares within it, in order: a namespace's or class's
    /// members, an enumeration's enumerators.
    pub children: Vec<EntityId>,
    /// The member of a template it was made from, for a member of a
    /// class template's specialization.
    pub pattern: Option<EntityId>,
}
