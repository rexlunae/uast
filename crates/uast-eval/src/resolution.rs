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
    /// Whether the members of every class searched have been asked to say
    /// when their names change, since `found` was begun.
    watching: Cell<bool>,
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
        Some(
            self.after
                .get_or_init(|| classes.iter().map(Rc::downgrade).collect()),
        )
    }

    /// Where `name` was found when it was last asked for, if it has been
    /// since the names of any class's members last changed. When they
    /// have changed, what was kept is forgotten and the members of `class`
    /// and of each class in `after` are watched again, whichever maps
    /// hold them now; `Err` when one of them is being changed, so that
    /// nothing can be kept of this search.
    pub(crate) fn found(
        &self,
        class: &Class,
        after: &[Weak<Class>],
        name: &str,
    ) -> Result<Option<Option<usize>>, ()> {
        let now = CHANGES.with(Cell::get);
        if self.as_of.get() == now && self.watching.get() {
            return Ok(self.found.borrow().get(name).copied());
        }
        self.found.borrow_mut().clear();
        self.watching.set(false);
        // Each class's members say when their names change, from here on.
        class.members.try_borrow().map_err(drop)?.watch_names();
        for class in after {
            if let Some(class) = class.upgrade() {
                class.members.try_borrow().map_err(drop)?.watch_names();
            }
        }
        self.as_of.set(now);
        self.watching.set(true);
        Ok(None)
    }

    /// Keeps `place` as where `name` is.
    pub(crate) fn keep(&self, name: &str, place: Option<usize>) {
        self.found.borrow_mut().insert(interned(name), place);
    }
}
