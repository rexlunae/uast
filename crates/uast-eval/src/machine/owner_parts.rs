use uast_semantic::ValueType;

/// The parts of a value of a record or an array that hold owners, one
/// step down: what the lowering keeps of each such type, so that what it
/// keeps of a chain of nested records is linear in them, where a list of
/// every owner of each record repeated those of the records it holds.
#[derive(Debug)]
pub(crate) enum OwnerParts {
    /// The fields of a record that hold an owner, each with where it
    /// starts, in order.
    Record(Vec<(u64, ValueType)>),
    /// The elements of an array, when they hold an owner: `length` of
    /// `element`, each `size` bytes after the one before.
    Array {
        element: ValueType,
        length: u64,
        size: u64,
    },
    /// Nothing in it holds an owner.
    None,
}
