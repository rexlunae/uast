//! An attribute of a model description whose value this reader checks.

use serde::{Deserialize, Serialize};

/// An attribute of a model description whose value this reader checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FmiAttribute {
    Name,
    ValueReference,
    Causality,
    Variability,
    Initial,
    /// A `BaseUnit` exponent, such as `kg`.
    Exponent,
    Factor,
    Offset,
    /// A model structure's `index` (2.0) or `valueReference` (3.0).
    Index,
    Dependencies,
    Derivative,
}

impl FmiAttribute {
    /// The attribute name, `valueReference`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::ValueReference => "valueReference",
            Self::Causality => "causality",
            Self::Variability => "variability",
            Self::Initial => "initial",
            Self::Exponent => "exponent",
            Self::Factor => "factor",
            Self::Offset => "offset",
            Self::Index => "index",
            Self::Dependencies => "dependencies",
            Self::Derivative => "derivative",
        }
    }
}
