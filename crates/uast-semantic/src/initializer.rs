use crate::{FallbackReason, TypeId, ValueType};

/// An initializer that may make a value: the record it fills, the
/// borrow of it the initializer takes, its member's name, why no
/// constructor is made of it where none is, and the constructor made of
/// it, once a variable is made by it.
pub(crate) struct Initializer {
    pub(crate) of: TypeId,
    pub(crate) borrow: ValueType,
    pub(crate) name: String,
    pub(crate) declined: Option<FallbackReason>,
    pub(crate) constructor: Option<String>,
}
