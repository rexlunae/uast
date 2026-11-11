use serde::{Deserialize, Serialize};

/// How a [`Parameter`](crate::Parameter) receives its argument.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParameterKind {
    /// By position or by name.
    #[default]
    Positional,
    /// By name only.
    KeywordOnly,
    /// The positional arguments left over, as a tuple.
    Rest,
    /// The keyword arguments left over, as a map from names to values.
    Keywords,
}
