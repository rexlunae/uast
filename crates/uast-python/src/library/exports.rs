//! How many hold the bytes of a buffer that can change, as CPython counts
//! a buffer's exports: while any do, a bytearray or an array may not
//! change its size (its bytes may not move), and a view may not be
//! released.

use crate::library::buffer_state::BufferState;
use crate::library::view_hold::ViewHold;
use std::cell::Cell;
use uast_eval::{Object, Value};

/// The count, kept with the buffer where the program does not reach.
#[derive(Default)]
pub(crate) struct Exports(Cell<usize>);

impl Exports {
    /// How many hold the bytes now.
    pub(crate) fn count(&self) -> usize {
        self.0.get()
    }

    fn add(&self) {
        self.0.set(self.0.get() + 1);
    }

    fn remove(&self) {
        self.0.set(self.0.get().saturating_sub(1));
    }

    /// The count `object` keeps: a bytearray's or an array's, or a view's
    /// of its own bytes; `None` for an object that keeps none.
    fn of(object: &Object) -> Option<&Exports> {
        let state = object.host_state.get()?.as_any();
        if let Some(buffer) = state.downcast_ref::<BufferState>() {
            return Some(buffer.exports());
        }
        state.downcast_ref::<ViewHold>().map(ViewHold::exports)
    }
}

/// How many hold the bytes of `value` now: 0 for what keeps no count.
pub(crate) fn exports(value: &Value) -> usize {
    match value {
        Value::Object(object) => Exports::of(object).map_or(0, Exports::count),
        _ => 0,
    }
}

/// One more holds the bytes of `value`, which keeps the count if it
/// keeps one. Each is let go of with [`unexport`].
pub(crate) fn export(value: &Value) {
    if let Value::Object(object) = value
        && let Some(exports) = Exports::of(object)
    {
        exports.add();
    }
}

/// One that held the bytes of `value` let go of them.
pub(crate) fn unexport(value: &Value) {
    if let Value::Object(object) = value
        && let Some(exports) = Exports::of(object)
    {
        exports.remove();
    }
}
