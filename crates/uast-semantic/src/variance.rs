use serde::{Deserialize, Serialize};

/// Subtyping variance of a generic [`TypeParameter`](crate::TypeParameter).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Variance {
    #[default]
    Invariant,
    Covariant,
    Contravariant,
}
