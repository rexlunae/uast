//! What a view of a buffer (a memoryview) keeps where a program does not
//! reach.

use crate::library::exports::{Exports, export, unexport};
use std::any::Any;
use std::cell::RefCell;
use uast_eval::{HostState, Value};

/// The buffer a view holds the bytes of, which may not change its size
/// until the view is released or freed, and how many hold the view's own
/// bytes (a search going through it), which it may not be released while
/// they do.
#[derive(Default)]
pub(crate) struct ViewHold {
    held: RefCell<Option<Value>>,
    exports: Exports,
}

impl ViewHold {
    /// How many hold the view's own bytes.
    pub(crate) fn exports(&self) -> &Exports {
        &self.exports
    }

    /// Holds the bytes of `buffer` until [`let_go`](Self::let_go), in
    /// place of what was held before.
    pub(crate) fn hold(&self, buffer: Value) {
        export(&buffer);
        if let Some(before) = self.held.replace(Some(buffer)) {
            unexport(&before);
        }
    }

    /// Lets go of the buffer held, if any: the view was released.
    pub(crate) fn let_go(&self) {
        let held = self
            .held
            .try_borrow_mut()
            .ok()
            .and_then(|mut held| held.take());
        if let Some(buffer) = held {
            unexport(&buffer);
        }
    }
}

impl HostState for ViewHold {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn values(&self, out: &mut dyn FnMut(&Value)) {
        if let Ok(held) = self.held.try_borrow()
            && let Some(buffer) = &*held
        {
            out(buffer);
        }
    }

    /// A view in a cycle nothing else reaches is freed, and lets go of
    /// what it held, as when it is released.
    fn clear(&self) {
        self.let_go();
    }
}

/// A view freed without being released lets go of what it held.
impl Drop for ViewHold {
    fn drop(&mut self) {
        self.let_go();
    }
}
