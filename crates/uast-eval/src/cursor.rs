//! A place in a list that moves on as the list is gone through.

use crate::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A list being gone through, and how far. Each element is read from the
/// list as it is when it is asked for, so what is added to the list,
/// taken from it or changed in it meanwhile is what later steps meet.
/// Once the list has run out the cursor lets go of it and stays run out,
/// whatever is added afterwards.
///
/// A loop and an iterator object over the same cursor move on together:
/// a loop that is left early leaves the rest to whoever else holds it.
pub struct Cursor {
    /// The list, until it has run out.
    list: RefCell<Option<Rc<RefCell<Vec<Value>>>>>,
    next: Cell<usize>,
}

impl Cursor {
    /// A cursor at the start of `list`.
    pub fn new(list: Rc<RefCell<Vec<Value>>>) -> Self {
        Self {
            list: RefCell::new(Some(list)),
            next: Cell::new(0),
        }
    }

    /// A cursor over elements that are nobody else's.
    pub fn over(elements: Vec<Value>) -> Self {
        Self::new(Rc::new(RefCell::new(elements)))
    }

    /// The list it goes through, or `None` once that has run out.
    pub fn list(&self) -> Option<Rc<RefCell<Vec<Value>>>> {
        self.list.borrow().clone()
    }

    /// The next element, or `None` when the list has no more.
    pub fn step(&self) -> Option<Value> {
        let list = self.list()?;
        let element = list.borrow().get(self.next.get()).cloned();
        match element {
            Some(_) => self.next.set(self.next.get() + 1),
            None => drop(self.list.borrow_mut().take()),
        }
        element
    }

    /// Every element it has yet to give, leaving it run out.
    pub fn rest(&self) -> Vec<Value> {
        let Some(list) = self.list.borrow_mut().take() else {
            return vec![];
        };
        let list = list.borrow();
        list.get(self.next.get()..).unwrap_or_default().to_vec()
    }
}
