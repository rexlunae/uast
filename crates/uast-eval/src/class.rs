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
    /// The member `name` of this class or the first class after it in its
    /// order (see [`order`](Self::order)) that has it.
    pub fn member(&self, name: &str) -> Option<Value> {
        if let Some(v) = self.members.borrow().get_str(name) {
            return Some(v);
        }
        match self.bases.as_slice() {
            [] => None,
            // One base: its own order follows this class.
            [base] => base.member(name),
            _ => self.order()[1..]
                .iter()
                .find_map(|c| c.members.borrow().get_str(name)),
        }
    }

    /// The classes searched for a member, this one first: depth first, left
    /// to right, with a class reached more than once (a base two bases
    /// share) kept only where it is last reached, so that every class
    /// comes before its bases. For a shared base this is the order Python
    /// gives (`Path(PathBase, PurePath)` finds `PurePath`'s members before
    /// those of the base both derive from).
    pub fn order(&self) -> Vec<&Class> {
        fn walk<'a>(c: &'a Class, out: &mut Vec<&'a Class>) {
            out.push(c);
            for base in &c.bases {
                walk(base, out);
            }
        }
        let mut all = vec![];
        walk(self, &mut all);
        let mut out: Vec<&Class> = vec![];
        for (n, c) in all.iter().enumerate() {
            if !all[n + 1..].iter().any(|later| std::ptr::eq(*later, *c)) {
                out.push(c);
            }
        }
        out
    }

    /// Whether this class is `other` or derives from it.
    pub fn derives(&self, other: &Class) -> bool {
        std::ptr::eq(self, other) || self.bases.iter().any(|b| b.derives(other))
    }
}
