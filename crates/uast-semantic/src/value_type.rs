use serde::{Deserialize, Serialize};
/// Scalar semantics, independent of source spellings and target representation.
/// Integer is mathematical (unbounded); Float is IEEE-754 binary64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ValueType {
    Integer,
    Float,
    Boolean,
    String,
    Unit,
}
