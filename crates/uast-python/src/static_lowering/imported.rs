use uast_semantic::ValueType;

/// A function another local Python module exports that the static subset can
/// call by its qualified name.
#[derive(Clone)]
pub(crate) struct ImportedFunction {
    pub(crate) qualified: String,
    pub(crate) parameters: Vec<ValueType>,
    pub(crate) return_type: ValueType,
}
