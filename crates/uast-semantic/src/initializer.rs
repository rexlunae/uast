use crate::{TypeId, ValueType};

/// An initializer that can make a value: the record it fills, the
/// borrow of it the initializer takes, and the constructor made of it,
/// once a variable is made by it.
pub(crate) struct Initializer {
    pub(crate) of: TypeId,
    pub(crate) borrow: ValueType,
    pub(crate) constructor: Option<String>,
}
