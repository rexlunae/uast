//! What a buffer that can change keeps where a program does not reach.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{Object, Value};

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
    /// a bytearray's values. Only whole numbers are put in it, so it
    /// holds nothing the collector has to follow.
    items: RefCell<Value>,
}

impl BufferState {
    /// What `object` keeps, made as it is first asked for: no items, in
    /// a state of its own.
    fn of(object: &Object) -> Option<&BufferState> {
        object
            .kept
            .get_or_init(|| {
                Rc::new(BufferState {
                    stamp: Cell::new(fresh()),
                    items: RefCell::new(Value::list(Vec::new())),
                }) as Rc<dyn Any>
            })
            .downcast_ref::<BufferState>()
    }

    /// The state the items of `object` are in; `None` for one whose class
    /// never set it up (nothing was asked of it yet).
    pub(crate) fn stamp(object: &Object) -> Option<u64> {
        let state = object.kept.get()?.downcast_ref::<BufferState>()?;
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
}
