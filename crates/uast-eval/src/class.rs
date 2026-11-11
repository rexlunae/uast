use crate::{Map, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// A class: its members, and the classes searched after it.
pub struct Class {
    pub name: Rc<str>,
    pub bases: Vec<Rc<Class>>,
    pub members: RefCell<Map>,
    /// The member a call of the class runs on the new object.
    pub constructor: Rc<str>,
}

impl Class {
    /// The member `name` of this class or the first base that has it,
    /// searching depth first, left to right.
    pub fn member(&self, name: &str) -> Option<Value> {
        if let Some(v) = self.members.borrow().get_str(name) {
            return Some(v);
        }
        self.bases.iter().find_map(|b| b.member(name))
    }

    /// Whether this class is `other` or derives from it.
    pub fn derives(&self, other: &Class) -> bool {
        std::ptr::eq(self, other) || self.bases.iter().any(|b| b.derives(other))
    }
}
