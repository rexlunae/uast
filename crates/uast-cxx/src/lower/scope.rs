use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::{Cleanup, Local};
use crate::sema::EntityId;

/// A block's scope: the locals it declares, the objects to destroy when
/// it ends, in the order they were made, and the scope names were looked
/// up in when it began, which its end goes back to (aliases it declares
/// end with it).
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    pub(crate) locals: Vec<Local>,
    pub(crate) cleanups: Vec<Cleanup>,
    pub(crate) names: Option<EntityId>,
    /// Where in `locals` the last of each name is, of those read in so
    /// far: the locals declared since are read in when a name is next
    /// looked up, so that each is read once.
    pub(crate) named: RefCell<HashMap<Rc<str>, usize>>,
    /// How many of `locals` are read into `named`.
    pub(crate) read: Cell<usize>,
    /// The names this block's using-declarations bring in (`using
    /// lib::count;`), each with the scope its declaration made: they hide
    /// an outer block's locals of the name, and two of one name in a
    /// block give their overloads together.
    pub(crate) imported: Vec<(Rc<str>, EntityId)>,
}

impl Scope {
    /// The local of this scope named `name`, the last declared.
    pub(crate) fn local(&self, name: &str) -> Option<&Local> {
        let mut named = self.named.borrow_mut();
        if self.read.get() > self.locals.len() {
            named.clear();
            self.read.set(0);
        }
        for (at, local) in self.locals.iter().enumerate().skip(self.read.get()) {
            named.insert(local.name.clone(), at);
        }
        self.read.set(self.locals.len());
        named.get(name).map(|&at| &self.locals[at])
    }
}
