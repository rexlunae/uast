use crate::Class;
use crate::interned::interned;
use rustc_hash::FxHashMap;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

thread_local! {
    /// How many times the names of any class's members have changed (one
    /// added, one removed) since the classes' members began to be watched.
    static CHANGES: Cell<u64> = const { Cell::new(0) };
}

/// Notes that the names of some class's members have changed: what every
/// class remembers of where its members are is forgotten.
pub(crate) fn names_changed() {
    CHANGES.with(|changes| changes.set(changes.get().wrapping_add(1)));
}

/// What a class has worked out about where its members are found, kept so
/// that reading a member does not work it out again: the classes searched
/// after it, which never change, and which of them each name asked for
/// was found in, which holds until the names of some class's members
/// change.
#[derive(Default)]
pub struct Resolution {
    /// The classes searched after the class, in order. They are held
    /// weakly: the class's bases hold them.
    after: OnceCell<Box<[Weak<Class>]>>,
    /// Where each name asked for is: `Some(0)` in the class itself,
    /// `Some(n)` in the `n`th class after it, `None` in none of them.
    found: RefCell<FxHashMap<Rc<str>, Option<usize>>>,
    /// How many times names had changed when `found` was begun.
    as_of: Cell<u64>,
}

impl Resolution {
    /// The classes searched after `class`, whose `Resolution` this is,
    /// worked out the first time. `None` while the members of one of them
    /// are being changed, when nothing can be kept.
    pub(crate) fn after(&self, class: &Class) -> Option<&[Weak<Class>]> {
        if let Some(after) = self.after.get() {
            return Some(after);
        }
        let classes = class.search_order();
        // Each class's members say when their names change, from here on.
        class.members.try_borrow().ok()?.watch_names();
        for class in &classes {
            class.members.try_borrow().ok()?.watch_names();
        }
        Some(
            self.after
                .get_or_init(|| classes.iter().map(Rc::downgrade).collect()),
        )
    }

    /// Where `name` was found when it was last asked for, if it has been
    /// since the names of any class's members last changed.
    pub(crate) fn found(&self, name: &str) -> Option<Option<usize>> {
        let now = CHANGES.with(Cell::get);
        if self.as_of.get() != now {
            self.found.borrow_mut().clear();
            self.as_of.set(now);
            return None;
        }
        self.found.borrow().get(name).copied()
    }

    /// Keeps `place` as where `name` is.
    pub(crate) fn keep(&self, name: &str, place: Option<usize>) {
        self.found.borrow_mut().insert(interned(name), place);
    }
}
