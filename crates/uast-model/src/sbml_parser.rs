//! The SBML entry point.

use serde::{Deserialize, Serialize};

use crate::{SbmlDocument, SbmlError};

/// A reader for SBML Level 2 (Versions 1 to 5) and Level 3 (Versions 1 and
/// 2) core.
///
/// The document is read as XML by `uast-xml` first, so the tree keeps every
/// byte, and then the elements SBML defines are re-typed into the `model`
/// dialect:
///
/// - `model` is the `Model`;
/// - each `unitDefinition` is a `UnitDefinition` carrying the `dimension`
///   its units multiply to;
/// - each compartment, species and parameter, and each kinetic law's local
///   parameter, is a `Variable` carrying its `role`, `unit` and, when SBML
///   states or defaults it, its `variability`;
/// - each reaction is a `Reaction`, and each reactant, product and modifier
///   a `Participant` carrying its `role`, `species`, `stoichiometry` and
///   `reference_ok`;
/// - each rule, initial assignment, kinetic law, constraint, function
///   definition, and each event's trigger, delay, priority and assignment,
///   is an `Equation` carrying its `kind` and, where it has one, its
///   `target` and `reference_ok`. Its Content MathML stays as it was; its span
///   is in [`ModelEquation::math`](crate::ModelEquation::math) and its
///   meaning in [`ModelEquation::meaning`](crate::ModelEquation::meaning);
/// - each event is an `Event`.
///
/// Only elements in the document's SBML namespace are re-typed; an element
/// in another namespace (a package or an annotation) stays XML.
///
/// The rules a model breaks are listed in [`SbmlDocument::issues`], and the
/// model is still read. They include duplicate identifiers, undefined units,
/// references that name nothing (including a `ci` in an equation), an
/// initial quantity that is not a number, a quantity defined twice, and a change to a `constant` quantity.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SbmlParser;

impl SbmlParser {
    /// Reads one SBML document.
    pub fn parse(source: &str) -> Result<SbmlDocument, SbmlError> {
        crate::sbml_reader::read(source)
    }
}
