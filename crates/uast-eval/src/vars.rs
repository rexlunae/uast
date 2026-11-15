//! The variables of one scope.

use crate::Value;
use hashbrown::HashTable;
use rustc_hash::FxHasher;
use std::hash::Hasher;
use std::rc::Rc;

/// The variables of one scope, in the order they were first bound.
///
/// Most scopes (a call's, a loop body's) hold a few variables, found by
/// comparing their names in turn, which costs less than hashing and makes
/// a scope nothing but its entries. One that holds more than
/// [`Vars::FEW`] (a module's) keeps a table of where each is.
#[derive(Default)]
pub(crate) struct Vars {
    entries: Vec<(Rc<str>, Value)>,
    /// Where each name is in `entries`, once there are more than a few.
    places: Option<Box<HashTable<usize>>>,
}

impl Vars {
    /// The most variables a scope has without a table.
    const FEW: usize = 8;

    fn hash_of(name: &str) -> u64 {
        let mut h = FxHasher::default();
        h.write(name.as_bytes());
        h.finish()
    }

    fn place(&self, name: &str) -> Option<usize> {
        match &self.places {
            None => self.entries.iter().position(|(n, _)| &**n == name),
            Some(places) => places
                .find(Self::hash_of(name), |&at| &*self.entries[at].0 == name)
                .copied(),
        }
    }

    pub fn contains(&self, name: &str) -> bool {
        self.place(name).is_some()
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.place(name).map(|at| &self.entries[at].1)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.place(name).map(|at| &mut self.entries[at].1)
    }

    /// Adds the variable `name`, which the scope does not have yet.
    pub fn add(&mut self, name: Rc<str>, value: Value) {
        let at = self.entries.len();
        self.entries.push((name, value));
        match &mut self.places {
            Some(places) => {
                let entries = &self.entries;
                places.insert_unique(Self::hash_of(&entries[at].0), at, |&p| {
                    Self::hash_of(&entries[p].0)
                });
            }
            None if self.entries.len() > Self::FEW => {
                let mut places = HashTable::with_capacity(self.entries.len() * 2);
                for (p, (name, _)) in self.entries.iter().enumerate() {
                    places.insert_unique(Self::hash_of(name), p, |_| {
                        unreachable!("the table has room for every entry")
                    });
                }
                self.places = Some(Box::new(places));
            }
            None => {}
        }
    }

    /// Every variable, in the order they were first bound.
    pub fn iter(&self) -> impl Iterator<Item = (&Rc<str>, &Value)> {
        self.entries.iter().map(|(name, value)| (name, value))
    }

    pub fn values(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().map(|(_, value)| value)
    }
}
