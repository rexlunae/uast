//! The FMI entry point.

use serde::{Deserialize, Serialize};

use crate::{FmiDocument, FmiError};

/// A reader for FMI 2.0 and 3.0 model descriptions (`modelDescription.xml`).
///
/// The document is read as XML by `uast-xml` first, so the tree keeps every
/// byte where that reader puts it, and then the elements FMI defines are
/// re-typed into the `model` dialect:
///
/// - the root `fmiModelDescription` is the `Model`;
/// - each `Unit` is a `UnitDefinition` carrying the `dimension` its
///   `BaseUnit` gives and, when its name is UCUM, `dimension_ok`, whether
///   the name has that dimension;
/// - each type definition is a `TypeDefinition`;
/// - each variable (an FMI 2.0 `ScalarVariable`, or an FMI 3.0 `Float64`,
///   `Int32` and so on) is a `Variable` carrying its `name`, `type`,
///   `causality`, `variability`, `initial`, `value_reference` and `unit`,
///   with FMI's defaults applied;
/// - each model-structure entry is a `Dependency` carrying its `kind` and
///   `reference_ok`, whether every variable it names exists.
///
/// The rules a description breaks — a causality and variability FMI does
/// not combine, a unit or type that is not defined, a reference to a
/// variable that is not there — are listed in [`FmiDocument::issues`], and
/// the description is still read.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmiParser;

impl FmiParser {
    /// Reads one model description.
    pub fn parse(source: &str) -> Result<FmiDocument, FmiError> {
        crate::fmi_reader::read(source)
    }
}
