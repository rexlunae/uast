use std::collections::HashMap;
use std::rc::Rc;

use super::EntityId;

/// The names declared in a namespace, class or enumeration, for lookup.
#[derive(Debug, Clone, Default)]
pub struct ScopeTable {
    pub names: HashMap<Rc<str>, Vec<EntityId>>,
    /// Namespaces whose members it sees, each from where it is written
    /// (none for an unnamed namespace): `using namespace`, unnamed
    /// namespaces.
    pub using: Vec<(EntityId, Option<usize>)>,
    /// Inline namespaces, whose members are its members too.
    pub inline: Vec<EntityId>,
}

impl ScopeTable {
    pub fn add(&mut self, name: &Rc<str>, entity: EntityId) {
        if !name.is_empty() {
            self.names.entry(name.clone()).or_default().push(entity);
        }
    }
}
