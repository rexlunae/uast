use serde::{Deserialize, Serialize};

/// Order in which sub-expressions (arguments, binary operands) are evaluated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EvaluationOrder {
    /// Strictly left-to-right (Rust, Java, C#, Python, JavaScript, Go, Swift).
    #[default]
    LeftToRight,
    /// Unspecified / indeterminately sequenced (C, C++ prior to sequencing rules).
    Unspecified,
}
