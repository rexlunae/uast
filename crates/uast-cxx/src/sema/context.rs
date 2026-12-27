use std::rc::Rc;

use super::{EntityId, Env};

/// Where something written is read: the scope its names are looked up
/// from, and the values of the template parameters it may use.
#[derive(Debug, Clone)]
pub struct Context {
    pub scope: EntityId,
    pub env: Option<Rc<Env>>,
}

impl Context {
    pub fn new(scope: EntityId, env: Option<Rc<Env>>) -> Self {
        Self { scope, env }
    }

    pub fn at(&self, scope: EntityId) -> Self {
        Self {
            scope,
            env: self.env.clone(),
        }
    }

    /// Whether this reads the syntax of a template instantiation, with a
    /// template parameter bound.
    pub fn instantiating(&self) -> bool {
        self.env.as_ref().is_some_and(|e| !e.bindings.is_empty())
    }
}
