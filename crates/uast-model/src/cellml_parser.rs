//! The CellML entry point.

use serde::{Deserialize, Serialize};

use crate::{CellmlDocument, CellmlError};

/// A reader for CellML 1.0, 1.1 and 2.0 models.
///
/// The document is read as XML by `uast-xml` first, so the tree keeps every
/// byte, and then the elements CellML defines are re-typed into the `model`
/// dialect:
///
/// - the root `model` is the `Model`;
/// - each `units` is a `UnitDefinition` carrying the `dimension` its parts
///   multiply to, worked out through the units it is defined in terms of;
/// - each `component` is a `Component`, and each of its variables a
///   `Variable` carrying its `unit`, its `scope` and, from a CellML 1.x
///   `public_interface`, its `causality`;
/// - each expression directly inside a component's `math` is an `Equation`
///   whose Content MathML stays as it was, whose span is in
///   [`ModelEquation::math`](crate::ModelEquation::math) and whose meaning is
///   in [`ModelEquation::meaning`](crate::ModelEquation::meaning);
/// - each `connection`, and each `map_variables` in it, is a `Connection`
///   carrying the two names it joins and `reference_ok`;
/// - each CellML 2.0 `reset` is an `Event`, and its reset and test values
///   are `Equation`s.
///
/// Only elements in the version's CellML namespace are re-typed; an
/// element in another namespace stays XML.
///
/// The rules a model breaks are listed in [`CellmlDocument::issues`], and
/// the model is still read: duplicate names, units that are not defined or
/// are defined in terms of themselves, and names that name nothing — a
/// connection's component or variable, or a `ci` that is not a variable of
/// its component.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellmlParser;

impl CellmlParser {
    /// Reads one CellML document.
    pub fn parse(source: &str) -> Result<CellmlDocument, CellmlError> {
        crate::cellml_reader::read(source)
    }
}
