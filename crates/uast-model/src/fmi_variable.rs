//! A variable a model description declares.

use serde::{Deserialize, Serialize};
use uast_core::{Causality, Initial, Variability};

use crate::FmiType;

/// A variable a model description declares, with FMI's defaults applied
/// where the description leaves an attribute out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmiVariable {
    /// Byte offset of the variable's element.
    pub offset: u64,
    pub name: String,
    pub value_reference: Option<u64>,
    pub variable_type: FmiType,
    pub causality: Causality,
    pub variability: Variability,
    pub initial: Option<Initial>,
    /// The unit, stated on the variable or on its declared type.
    pub unit: Option<String>,
    pub declared_type: Option<String>,
}
