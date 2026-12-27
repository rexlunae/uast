use std::cell::{Cell, RefCell};
use uast_eval::Value;

/// A JavaScript `Promise`, resolved eagerly to its value as Core ECMAScript
/// without an event loop needs.
pub(crate) struct JsPromise {
    value: RefCell<Value>,
    rejected: Cell<bool>,
}

impl JsPromise {
    pub(crate) fn new(value: Value, rejected: bool) -> Self {
        Self {
            value: RefCell::new(value),
            rejected: Cell::new(rejected),
        }
    }

    pub(crate) fn value(&self) -> Value {
        self.value.borrow().clone()
    }

    pub(crate) fn rejected(&self) -> bool {
        self.rejected.get()
    }

    pub(crate) fn resolve(&self, value: Value) {
        *self.value.borrow_mut() = value;
        self.rejected.set(false);
    }

    pub(crate) fn reject(&self, reason: Value) {
        *self.value.borrow_mut() = reason;
        self.rejected.set(true);
    }
}
