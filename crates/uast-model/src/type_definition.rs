//! A type a model description defines, as the reader keeps it.

/// A type a description defines, kept for the variables that declare it:
/// the unit it carries.
pub(crate) struct TypeDefinition {
    pub(crate) unit: Option<String>,
}
