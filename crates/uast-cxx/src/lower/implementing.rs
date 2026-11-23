/// A class kept as a record that implements an interface: its record,
/// the interface and the field its tag is in.
pub(crate) struct Implementing {
    pub(crate) record: uast_semantic::TypeId,
    pub(crate) interface: uast_semantic::TypeId,
    /// The record's first field, where the class's layout keeps its tag.
    pub(crate) field: String,
}
