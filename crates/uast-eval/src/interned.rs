//! The names of variables, each held once.

use rustc_hash::FxHashSet;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// The names variables are bound by, each held once: every scope with
    /// a variable `name` keys it by the same string, so that binding one
    /// allocates nothing.
    static NAMES: RefCell<FxHashSet<Rc<str>>> = RefCell::default();
}

/// The one string held for the variable name `name`.
pub(crate) fn interned(name: &str) -> Rc<str> {
    NAMES.with(|names| {
        let mut names = names.borrow_mut();
        if let Some(held) = names.get(name) {
            return held.clone();
        }
        let held: Rc<str> = Rc::from(name);
        names.insert(held.clone());
        held
    })
}

/// Forgets the names no scope binds a variable by any more.
pub(crate) fn forget_unused() {
    NAMES.with(|names| names.borrow_mut().retain(|name| Rc::strong_count(name) > 1));
}
