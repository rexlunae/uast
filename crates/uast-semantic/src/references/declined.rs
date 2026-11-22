use crate::{Fallback, TypeId};
use std::collections::{BTreeSet, HashMap};

/// A value for which interfaces are not made of the functions that find
/// a record by the number it holds, with which: the interfaces of the
/// records whose numbers the value holds or reaches, or may. What is
/// stated of those interfaces and their records is then left out, and
/// the rest is inferred as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declined {
    /// The value, by its function and its name there, with the reason.
    pub(crate) fallback: Fallback,
    /// The interfaces not made for it.
    pub(crate) interfaces: BTreeSet<TypeId>,
}

impl Declined {
    /// `declined` with each value given once, in the order they were
    /// found, with all the interfaces found for it.
    pub(crate) fn merged(declined: Vec<Self>) -> Vec<Self> {
        let mut merged: Vec<Self> = vec![];
        let mut at: HashMap<Fallback, usize> = HashMap::new();
        for one in declined {
            match at.get(&one.fallback) {
                Some(index) => merged[*index].interfaces.extend(one.interfaces),
                None => {
                    at.insert(one.fallback.clone(), merged.len());
                    merged.push(one);
                }
            }
        }
        merged
    }
}
