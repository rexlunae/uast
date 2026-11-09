//! An equation of an SBML or CellML model.

use serde::{Deserialize, Serialize};
use uast_core::Span;

use crate::EquationKind;

/// An equation, rule or rate law, with the span of the Content MathML that
/// states it, kept as written so that a Content MathML reader can be given
/// exactly that text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEquation {
    /// Byte offset of the element the tree re-types as the `Equation`.
    pub offset: u64,
    pub kind: EquationKind,
    /// What the equation defines: an assignment's variable, a kinetic
    /// law's reaction, a function's name.
    pub target: Option<String>,
    /// The CellML component or the SBML reaction the equation belongs to.
    pub scope: Option<String>,
    /// The MathML: in SBML the `math` element, in CellML one expression
    /// directly inside a `math` element. `None` when an SBML element that
    /// takes math has none.
    pub math: Option<Span>,
}

impl ModelEquation {
    /// The MathML text of the equation, from the document it was read from.
    pub fn mathml<'s>(&self, source: &'s str) -> Option<&'s str> {
        let span = self.math?;
        source.get(span.start as usize..span.end as usize)
    }
}
