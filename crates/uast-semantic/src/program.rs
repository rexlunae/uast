use crate::simplifier::Simplifier;
use crate::{Analysis, Declaration, Diagnostic, Function, Statement, ValueType};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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

    /// Folds each function, and the top-level body, into fewer and larger statements,
    /// keeping what they compute (plan step L5c):
    ///
    /// - a definition read once, by the next statement to name its variable in the
    ///   same body, folds into that read, when the variable is dead after it and
    ///   nothing between jumps, changes what the definition reads, or, when the
    ///   definition reads memory, stores or calls;
    /// - a write no path reads is dropped, keeping any call it makes, and so are
    ///   bindings nothing names, code after a jump up to the next label a `Goto`
    ///   names, empty conditionals and labels no `Goto` names;
    /// - a binding whose value is never read moves to the first assignment to it,
    ///   and one read only by the next assignment to it folds into that;
    /// - conversions to a value's own type, between Booleans and bits and back, and
    ///   through wider bits fall away, as do operations with an identity operand;
    ///   `a - b == 0` becomes `a == b`; the low bits of a sum, difference, product
    ///   or bitwise result are worked out from its operands' low bits; adding a
    ///   constant above half its range becomes subtracting its negation.
    ///
    /// A body that binds one name twice, or reuses a parameter's name, is left as
    /// it is. Reading memory is taken to have no effect of its own, so a load whose
    /// value is not used is dropped.
    pub fn simplify(&mut self) {
        self.simplify_bodies();
    }

    /// Gives variables, and the parameters of the functions the program defines, the
    /// types their uses show (plan step L5d), then simplifies:
    ///
    /// - a `Fixed` variable read only through conversions to fewer bits becomes as
    ///   wide as the widest of them, unsigned;
    /// - an unsigned one read only through conversions to signed at its own width
    ///   becomes signed;
    /// - a `Fixed` one read only as the base of an address (converted to a pointer,
    ///   directly or with offsets added to it or taken from it first, or copied into
    ///   another such variable) becomes a pointer.
    ///
    /// Each write to a retyped variable converts its value, and each call converts
    /// what it passes to a retyped parameter. Address arithmetic is taken not to wrap:
    /// run [`simplify`](Self::simplify) first, which turns adding a constant above
    /// half its range into subtracting its negation. A step that would leave a
    /// checked program failing its check is not taken. A body that binds one name
    /// twice, or leaves a binding's type unstated, keeps its types.
    pub fn infer_types(&mut self) {
        crate::retyper::Retyper::program(self);
    }

    fn simplify_bodies(&mut self) {
        let returns: HashMap<String, ValueType> = self
            .functions
            .iter()
            .map(|f| (f.name.clone(), f.return_type))
            .chain(
                self.declarations
                    .iter()
                    .map(|d| (d.name.clone(), d.return_type)),
            )
            .collect();
        for function in &mut self.functions {
            Simplifier::body(&returns, &function.parameters, &mut function.body);
        }
        Simplifier::body(&returns, &[], &mut self.body);
    }
}
