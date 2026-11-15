use crate::{Map, Resolution, Value};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A class: its members, and the classes searched after it.
pub struct Class {
    pub name: Rc<str>,
    /// The classes it derives from, which do not change once a member of
    /// it has been read: the order its members are searched in is worked
    /// out once.
    pub bases: Vec<Rc<Class>>,
    pub members: RefCell<Map>,
    /// The member a call of the class runs on the new object.
    pub constructor: Rc<str>,
    /// What it has worked out about where its members are found: nothing,
    /// for a class just made.
    pub resolution: Resolution,
}

impl Class {
    /// The member `name` of this class or the first class after it in its
    /// method resolution order (see [`ancestors`](Self::ancestors)) that
    /// has it.
    pub fn member(&self, name: &str) -> Option<Value> {
        if self.bases.is_empty() {
            return self.members.borrow().get_str(name);
        }
        let Some(after) = self.resolution.after(self) else {
            return self.searched(name);
        };
        let of = |place: usize| match place {
            0 => self.members.borrow().get_str(name),
            n => after[n - 1].upgrade()?.members.borrow().get_str(name),
        };
        let kept = self.resolution.found(self, after, name);
        if let Ok(Some(place)) = kept {
            return place.and_then(of);
        }
        let found = (0..=after.len()).find_map(|place| Some((place, of(place)?)));
        if kept.is_ok() {
            self.resolution
                .keep(name, found.as_ref().map(|(place, _)| *place));
        }
        found.map(|(_, value)| value)
    }

    /// The member `name`, searched for with nothing kept of the search.
    fn searched(&self, name: &str) -> Option<Value> {
        if let Some(v) = self.members.borrow().get_str(name) {
            return Some(v);
        }
        self.search_order()
            .iter()
            .find_map(|c| c.members.borrow().get_str(name))
    }

    /// The classes searched for a member after this one, in Python's
    /// method resolution order (C3 linearization): every class comes
    /// before its bases, and bases keep the order they are listed in.
    /// For bases with no consistent order (which [`linearize`]
    /// (Self::linearize) reports, so that such a class is refused when it
    /// is made) the classes come depth first, left to right, each kept
    /// where it is last reached.
    pub fn ancestors(&self) -> Vec<Rc<Class>> {
        match self.resolution.after(self) {
            Some(after) => after.iter().filter_map(Weak::upgrade).collect(),
            None => self.search_order(),
        }
    }

    /// [`ancestors`](Self::ancestors), worked out.
    pub(crate) fn search_order(&self) -> Vec<Rc<Class>> {
        self.linearize().unwrap_or_else(|| {
            fn walk(c: &Rc<Class>, out: &mut Vec<Rc<Class>>) {
                out.push(c.clone());
                for base in &c.bases {
                    walk(base, out);
                }
            }
            let mut all = vec![];
            for base in &self.bases {
                walk(base, &mut all);
            }
            let mut out: Vec<Rc<Class>> = vec![];
            for (n, c) in all.iter().enumerate() {
                if !all[n + 1..].iter().any(|later| Rc::ptr_eq(later, c)) {
                    out.push(c.clone());
                }
            }
            out
        })
    }

    /// The C3 linearization of this class's bases (the classes after it in
    /// its method resolution order), or `None` when the bases admit no
    /// consistent order, as for `class X(A, B)` with `B` deriving from `A`.
    pub fn linearize(&self) -> Option<Vec<Rc<Class>>> {
        let mut sequences: Vec<Vec<Rc<Class>>> = Vec::with_capacity(self.bases.len() + 1);
        for base in &self.bases {
            let mut sequence = vec![base.clone()];
            sequence.extend(base.linearize()?);
            sequences.push(sequence);
        }
        sequences.push(self.bases.clone());
        let mut out = vec![];
        loop {
            sequences.retain(|s| !s.is_empty());
            if sequences.is_empty() {
                return Some(out);
            }
            // The first head that is in no sequence's tail.
            let next = sequences.iter().map(|s| &s[0]).find(|head| {
                !sequences
                    .iter()
                    .any(|s| s[1..].iter().any(|c| Rc::ptr_eq(c, head)))
            })?;
            let next = next.clone();
            for sequence in &mut sequences {
                if Rc::ptr_eq(&sequence[0], &next) {
                    sequence.remove(0);
                }
            }
            out.push(next);
        }
    }

    /// Whether this class is `other` or derives from it.
    pub fn derives(&self, other: &Class) -> bool {
        if std::ptr::eq(self, other) {
            return true;
        }
        if self.bases.is_empty() {
            return false;
        }
        match self.resolution.after(self) {
            Some(after) => after.iter().any(|c| std::ptr::eq(c.as_ptr(), other)),
            None => self.bases.iter().any(|b| b.derives(other)),
        }
    }
}
