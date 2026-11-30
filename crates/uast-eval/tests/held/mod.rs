//! What the collector's cases have a host keep with an object.

use std::cell::RefCell;
use uast_eval::{HostState, Value};

/// What a host keeps with an object: one value.
pub struct Held(pub RefCell<Value>);
impl HostState for Held {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn values(&self, out: &mut dyn FnMut(&Value)) {
        out(&self.0.borrow());
    }
    fn clear(&self) {
        self.0.replace(Value::None);
    }
}
