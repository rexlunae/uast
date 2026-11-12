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
}
