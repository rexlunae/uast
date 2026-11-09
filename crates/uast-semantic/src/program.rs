use crate::{Analysis, Declaration, Diagnostic, Function, Statement};
use serde::{Deserialize, Serialize};

/// A deliberately small, typed semantic IR. It does not claim to model every language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub functions: Vec<Function>,
    pub body: Vec<Statement>,
    /// Functions called but defined elsewhere.
    #[serde(default)]
    pub declarations: Vec<Declaration>,
}

impl Program {
    /// Resolves names, infers local types, checks calls/operators/returns and lexical scope.
    /// No target code should be emitted when this returns diagnostics.
    pub fn check(&self) -> Result<Analysis, Vec<Diagnostic>> {
        crate::checker::check(self)
    }
}
