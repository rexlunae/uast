//! A formula's meaning together with the choices made to find it.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{Ambiguity, Conventions, MathExpression, interpreter};

/// What a formula means, read from its layout tree, and every choice between
/// readings that took.
///
/// ```
/// use uast_math::{Conventions, Interpretation, LatexReader};
///
/// let tree = LatexReader::parse(r"\sum_{i=1}^{n} i^2").unwrap();
/// let meaning = Interpretation::of(&tree, &Conventions::default());
/// assert_eq!(
///     meaning.expression().to_string(),
///     "sum(integer_interval(1, n), lambda[i](power(i, 2)))"
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interpretation {
    expression: MathExpression,
    ambiguities: Vec<Ambiguity>,
}

impl Interpretation {
    /// Reads the meaning of the formula in a `math` layout tree, whichever
    /// notation it was written in.
    pub fn of(tree: &Tree, conventions: &Conventions) -> Self {
        let (expression, ambiguities) = interpreter::interpret(tree, conventions);
        Self {
            expression,
            ambiguities,
        }
    }

    /// The meaning.
    pub fn expression(&self) -> &MathExpression {
        &self.expression
    }

    /// The choices between readings made to find it.
    pub fn ambiguities(&self) -> &[Ambiguity] {
        &self.ambiguities
    }
}
