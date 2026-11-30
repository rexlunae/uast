//! What a buffer that can change keeps where a program does not reach.

use crate::library::array_code::ArrayCode;
use crate::library::exports::Exports;
use std::any::Any;
use std::cell::{Cell, RefCell};
use uast_eval::{HostState, Object, Value};

thread_local! {
    /// The stamp given out last.
    static LAST: Cell<u64> = const { Cell::new(0) };
}

/// A stamp no state of any buffer had before.
fn fresh() -> u64 {
    LAST.with(|last| {
        let next = last.get() + 1;
        last.set(next);
        next
    })
}

/// What the library keeps for a buffer whose bytes can change (a
/// bytearray, an array), with the object and not among its attributes:
/// a class deriving from the buffer's has every name for its own, what
/// it does when an attribute is set is not asked, and none of this is
/// saved or copied with an object as its attributes are.
pub(crate) struct BufferState {
    /// Which state the items are in: a number given anew each time they
    /// are changed, which no state of any buffer had before. While it
    /// stands the buffer holds what it held.
    stamp: Cell<u64>,
    /// The items, a list the library's class reads and changes in place:
    /// a bytearray's values, an array's numbers. The collector follows
    /// it as it follows the object's attributes.
    items: RefCell<Value>,
    /// What an array's items are, its type code; `None` for a bytearray,
    /// and for an array before its class says.
    code: Cell<Option<ArrayCode>>,
    /// How many hold the bytes (a view, a search going through them),
    /// while which the buffer may not change its size.
    exports: Exports,
}

impl HostState for BufferState {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn values(&self, out: &mut dyn FnMut(&Value)) {
        if let Ok(items) = self.items.try_borrow() {
            out(&items);
        }
    }

    fn clear(&self) {
        if let Ok(mut items) = self.items.try_borrow_mut() {
            *items = Value::list(Vec::new());
        }
    }
}

impl BufferState {
    /// How many hold the bytes now.
    pub(crate) fn exports(&self) -> &Exports {
        &self.exports
    }

    /// What `object` keeps, made as it is first asked for: no items, in
    /// a state of its own.
    fn of(object: &Object) -> Option<&BufferState> {
        object
            .host_state
            .get_or_init(|| {
                Box::new(BufferState {
                    stamp: Cell::new(fresh()),
                    items: RefCell::new(Value::list(Vec::new())),
                    code: Cell::new(None),
                    exports: Exports::default(),
                }) as Box<dyn HostState>
            })
            .as_any()
            .downcast_ref::<BufferState>()
    }

    /// The state the items of `object` are in; `None` for one whose class
    /// never set it up (nothing was asked of it yet).
    pub(crate) fn stamp(object: &Object) -> Option<u64> {
        let state = object
            .host_state
            .get()?
            .as_any()
            .downcast_ref::<BufferState>()?;
        Some(state.stamp.get())
    }

    /// The items of `object` were changed: they are in a state no buffer
    /// was in before.
    pub(crate) fn changed(object: &Object) {
        if let Some(state) = Self::of(object) {
            state.stamp.set(fresh());
        }
    }

    /// The list of the items of `object`, the same list each time until
    /// [`set_items`](Self::set_items) puts another in its place; `None`
    /// for an object something else keeps things with.
    pub(crate) fn items(object: &Object) -> Option<Value> {
        Some(Self::of(object)?.items.borrow().clone())
    }

    /// Makes `items` the list of the items of `object`, which changes
    /// them. False for an object something else keeps things with.
    pub(crate) fn set_items(object: &Object, items: Value) -> bool {
        let Some(state) = Self::of(object) else {
            return false;
        };
        state.items.replace(items);
        state.stamp.set(fresh());
        true
    }

    /// The type code of the array `object`: `Some(None)` before its class
    /// gave it one, `None` for an object something else keeps things
    /// with.
    pub(crate) fn code(object: &Object) -> Option<Option<ArrayCode>> {
        Some(Self::of(object)?.code.get())
    }

    /// Gives the array `object` its type code. False for an object
    /// something else keeps things with.
    pub(crate) fn set_code(object: &Object, code: ArrayCode) -> bool {
        let Some(state) = Self::of(object) else {
            return false;
        };
        state.code.set(Some(code));
        true
    }
}
