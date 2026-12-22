use crate::{TypeId, Variance};
use serde::{Deserialize, Serialize};

/// A generic type parameter declared on a function or type definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeParameter {
    pub name: String,
    /// Interface bounds that any type argument must implement.
    #[serde(default)]
    pub bounds: Vec<TypeId>,
    #[serde(default)]
    pub variance: Variance,
}
