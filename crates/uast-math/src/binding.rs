//! A variable bound in a formula.

use serde::{Deserialize, Serialize};

use crate::{MathSymbol, Variable};

/// A variable bound in a formula, and the binder that binds it: the index of
/// a sum (`lambda` under `sum`), the variable of an integral, a quantified
/// variable (`forall`), the variable of a set-builder.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Binding {
    variable: Variable,
    binder: MathSymbol,
    /// The symbol applied to the binding, when there is one: `sum` for the
    /// `lambda` of `∑`, `defint` for an integral's.
    under: Option<MathSymbol>,
}

impl Binding {
    /// `variable` bound by `binder`, inside an application of `under`.
    pub fn new(variable: Variable, binder: MathSymbol, under: Option<MathSymbol>) -> Self {
        Self {
            variable,
            binder,
            under,
        }
    }

    /// The variable bound.
    pub fn variable(&self) -> &Variable {
        &self.variable
    }

    /// The binder: `lambda`, `forall`, `exists`.
    pub fn binder(&self) -> MathSymbol {
        self.binder
    }

    /// What the binding is an argument of: `sum`, `int`, `limit`, `suchthat`.
    pub fn under(&self) -> Option<MathSymbol> {
        self.under
    }
}
