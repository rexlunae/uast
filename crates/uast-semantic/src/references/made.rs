use crate::{Tagged, TypeId};
use std::collections::{BTreeMap, BTreeSet};

/// What of the interfaces stated a program goes by
/// ([`Dispatch::made`](super::Dispatch::made)).
#[derive(Debug, Default)]
pub(crate) struct Made<'c> {
    /// The records stated to hold a number that the program goes by,
    /// with what is stated of each.
    pub(crate) records: BTreeMap<TypeId, &'c Tagged>,
    /// The interfaces those records implement, and those the program
    /// has methods of because they were stated written out.
    pub(crate) interfaces: BTreeSet<TypeId>,
}
