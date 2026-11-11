use crate::{label::Label, value::Members};

/// A `config("name") { ... }` definition.
pub(crate) struct ConfigDef {
    /// The directory of the file that defined it, source-absolute with `/`.
    pub dir: String,
    /// The variables its block set.
    pub values: Members,
    /// The configurations it brings in (its `configs`).
    pub configs: Vec<Label>,
}
