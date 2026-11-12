use std::collections::HashMap;

use super::{Arg, EntityId};

/// The values of template parameters, where a template's members are
/// made for a specialization.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub bindings: HashMap<EntityId, Arg>,
}

impl Env {
    pub fn get(&self, parameter: EntityId) -> Option<&Arg> {
        self.bindings.get(&parameter)
    }
}
