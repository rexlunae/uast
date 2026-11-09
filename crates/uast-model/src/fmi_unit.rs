//! A unit a model description defines.

use serde::{Deserialize, Serialize};
use uast_core::{Decimal, Dimension};

/// A unit a model description defines: its name and what its `BaseUnit`
/// says it is, `factor * SI + base_offset` of `dimension`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmiUnit {
    /// Byte offset of the `Unit` element.
    pub offset: u64,
    pub name: String,
    /// The dimension its `BaseUnit` gives, or `None` without a `BaseUnit`.
    pub dimension: Option<Dimension>,
    /// The factor as written, exactly whenever `Decimal` holds it (every
    /// literal of up to 38 significant digits) and otherwise the nearest
    /// double.
    pub factor: Decimal,
    /// The base unit's offset, for affine units such as degrees Celsius.
    pub base_offset: Decimal,
    /// Whether the name, read as UCUM, has the dimension the `BaseUnit`
    /// gives; `None` when the name is not UCUM, as `"N.m"` is and `"Nm"` is
    /// not.
    pub dimension_ok: Option<bool>,
}
