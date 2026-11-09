//! A rule a model description breaks without being unreadable.

use serde::{Deserialize, Serialize};
use uast_core::{Causality, Variability};

use crate::FmiAttribute;

/// A rule a model description breaks. The description is still read, and
/// the node the issue is about carries a verdict where one applies. Offsets
/// are bytes from the start of the document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FmiIssue {
    /// The attribute at `offset` holds a value FMI does not allow there.
    InvalidValue {
        offset: u64,
        attribute: FmiAttribute,
    },
    /// A variable's causality and variability are not a combination FMI
    /// allows.
    InvalidCombination {
        offset: u64,
        causality: Causality,
        variability: Variability,
    },
    /// A variable that is not a float is continuous.
    ContinuousNonFloat { offset: u64 },
    /// Two variables share a value reference (FMI 3.0, where aliases are
    /// declared, not shared).
    DuplicateValueReference { offset: u64, value_reference: u64 },
    /// A variable names a unit `UnitDefinitions` does not define.
    UndefinedUnit { offset: u64, unit: String },
    /// A variable names a type `TypeDefinitions` does not define.
    UndefinedType { offset: u64, name: String },
    /// A reference names a variable the description does not have: a model
    /// structure's index, a dependency, or a derivative's state.
    DanglingReference { offset: u64, reference: u64 },
    /// A unit's name, read as UCUM, has another dimension than its
    /// `BaseUnit`.
    DimensionMismatch { offset: u64, name: String },
}
