//! What can be said about a formula from its meaning alone.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use uast_core::Rational;

use crate::{
    Binding, EvaluationError, Evaluator, MathDiagnostic, MathExpression, MathExpressionKind,
    MathSymbol, Polynomial, PolynomialIdentity, StatementKind, Variable,
};

/// What can be said about a formula from its meaning alone: the kind of
/// statement it makes, its free and bound variables, its exact value or truth
/// when it has no free variables, whether a polynomial equation holds
/// identically, and diagnostics.
///
/// ```
/// use uast_math::{
///     Conventions, FormulaAnalysis, Interpretation, LatexReader, PolynomialIdentity,
///     StatementKind,
/// };
///
/// let tree = LatexReader::parse("(x+1)^2 = x^2 + 2x + 1").unwrap();
/// let meaning = Interpretation::of(&tree, &Conventions::default());
/// let analysis = FormulaAnalysis::of(meaning.expression());
/// assert_eq!(analysis.kind(), StatementKind::Equation);
/// assert_eq!(analysis.identity(), Some(&PolynomialIdentity::Holds));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormulaAnalysis {
    kind: StatementKind,
    free: Vec<Variable>,
    bound: Vec<Binding>,
    value: Option<Rational>,
    truth: Option<bool>,
    identity: Option<PolynomialIdentity>,
    diagnostics: Vec<MathDiagnostic>,
}

impl FormulaAnalysis {
    /// Analyses a meaning.
    pub fn of(expression: &MathExpression) -> Self {
        let mut walk = Walk::default();
        walk.visit(expression, None);
        let free: Vec<Variable> = walk.free.iter().cloned().collect();
        let mut diagnostics = walk.diagnostics;
        for binding in &walk.bound {
            let variable = binding.variable();
            if walk.free.contains(variable)
                && !diagnostics.iter().any(|diagnostic| {
                    matches!(diagnostic, MathDiagnostic::FreeAndBound { variable: known } if known == variable)
                })
            {
                diagnostics.push(MathDiagnostic::FreeAndBound {
                    variable: variable.clone(),
                });
            }
        }
        let kind = kind_of(expression);
        let evaluator = Evaluator::new();
        let closed = free.is_empty() && !expression.has_error();
        let (value, truth) = match kind {
            _ if !closed => (None, None),
            StatementKind::Expression => (
                note(evaluator.value(expression), expression, &mut diagnostics),
                None,
            ),
            _ => (
                None,
                note(evaluator.truth(expression), expression, &mut diagnostics),
            ),
        };
        if !closed {
            // An open formula is not evaluated, but a closed part of it that
            // divides by zero is undefined all the same.
            undefined_divisions(expression, &evaluator, &mut diagnostics);
        }
        let identity = match kind {
            StatementKind::Equation => identity_of(expression),
            _ => None,
        };
        Self {
            kind,
            free,
            bound: walk.bound,
            value,
            truth,
            identity,
            diagnostics,
        }
    }

    /// The kind of statement the formula makes.
    pub fn kind(&self) -> StatementKind {
        self.kind
    }

    /// The variables the formula leaves free, sorted. A function name applied
    /// to arguments (`f` in `f(x)`) is one of them.
    pub fn free_variables(&self) -> &[Variable] {
        &self.free
    }

    /// The variables the formula binds, in the order their binders appear.
    pub fn bound_variables(&self) -> &[Binding] {
        &self.bound
    }

    /// The exact value of a term with no free variables, when it is rational.
    pub fn value(&self) -> Option<Rational> {
        self.value
    }

    /// Whether a statement with no free variables is true, when that can be
    /// decided exactly.
    pub fn truth(&self) -> Option<bool> {
        self.truth
    }

    /// For a polynomial equation, whether it holds identically, never holds,
    /// or is a condition on its unknowns.
    pub fn identity(&self) -> Option<&PolynomialIdentity> {
        self.identity.as_ref()
    }

    /// Things worth knowing about the formula.
    pub fn diagnostics(&self) -> &[MathDiagnostic] {
        &self.diagnostics
    }
}

/// A walk over a meaning that collects its variables and unreadable parts.
#[derive(Default)]
struct Walk {
    free: BTreeSet<Variable>,
    bound: Vec<Binding>,
    scope: Vec<Variable>,
    diagnostics: Vec<MathDiagnostic>,
}

impl Walk {
    fn visit(&mut self, expression: &MathExpression, under: Option<MathSymbol>) {
        match expression.kind() {
            MathExpressionKind::Variable(variable) => {
                if !self.scope.contains(variable) {
                    self.free.insert(variable.clone());
                }
            }
            MathExpressionKind::Apply { head, arguments } => {
                self.visit(head, None);
                let symbol = match head.kind() {
                    MathExpressionKind::Symbol(symbol) => Some(*symbol),
                    _ => None,
                };
                for argument in arguments {
                    self.visit(argument, symbol);
                }
            }
            MathExpressionKind::Bind {
                binder,
                variables,
                body,
            } => {
                for variable in variables {
                    if self.scope.contains(variable) {
                        self.diagnostics.push(MathDiagnostic::Shadowed {
                            variable: variable.clone(),
                        });
                    }
                    self.bound
                        .push(Binding::new(variable.clone(), *binder, under));
                }
                let depth = self.scope.len();
                self.scope.extend(variables.iter().cloned());
                self.visit(body, None);
                self.scope.truncate(depth);
            }
            MathExpressionKind::Error(reason) => {
                self.diagnostics.push(MathDiagnostic::Unreadable {
                    node: expression.source(),
                    reason: reason.clone(),
                });
            }
            MathExpressionKind::Number(_)
            | MathExpressionKind::Symbol(_)
            | MathExpressionKind::Text(_) => {}
        }
    }
}

/// A result kept when it is a value, with a division by zero noted.
fn note<T>(
    result: Result<T, EvaluationError>,
    expression: &MathExpression,
    diagnostics: &mut Vec<MathDiagnostic>,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(EvaluationError::DivisionByZero) => {
            diagnostics.push(MathDiagnostic::DivisionByZero {
                node: expression.source(),
            });
            None
        }
        Err(_) => None,
    }
}

/// Diagnoses each division whose divisor is closed and evaluates to zero, as
/// `1/0` in `x + 1/0`.
fn undefined_divisions(
    expression: &MathExpression,
    evaluator: &Evaluator,
    diagnostics: &mut Vec<MathDiagnostic>,
) {
    match expression.kind() {
        MathExpressionKind::Apply { head, arguments } => {
            if expression.head_symbol() == Some(MathSymbol::Divide)
                && let [_, divisor] = arguments.as_slice()
                && is_closed(divisor)
                && evaluator
                    .value(divisor)
                    .is_ok_and(|value| value == Rational::from_integer(0))
            {
                diagnostics.push(MathDiagnostic::DivisionByZero {
                    node: expression.source(),
                });
            }
            // Evaluation stops at the first argument that settles a
            // conjunction (false), a disjunction (true) or an implication's
            // premise (false); what it never reaches is not undefined.
            let settles = match expression.head_symbol() {
                Some(MathSymbol::Piecewise) => {
                    return piecewise_divisions(arguments, evaluator, diagnostics);
                }
                Some(MathSymbol::And | MathSymbol::Implies) => Some(false),
                Some(MathSymbol::Or) => Some(true),
                _ => None,
            };
            if let Some(settling) = settles {
                for argument in arguments {
                    undefined_divisions(argument, evaluator, diagnostics);
                    if is_closed(argument) && evaluator.truth(argument).ok() == Some(settling) {
                        return;
                    }
                }
                return;
            }
            undefined_divisions(head, evaluator, diagnostics);
            for argument in arguments {
                undefined_divisions(argument, evaluator, diagnostics);
            }
        }
        MathExpressionKind::Bind { body, .. } => undefined_divisions(body, evaluator, diagnostics),
        _ => {}
    }
}

/// The divisions by zero in the pieces of a piecewise definition that can be
/// reached, as evaluation chooses them: a piece whose condition is closed and
/// false is never taken, and none after one whose condition is closed and true
/// is. A piece whose condition depends on a variable can be taken.
fn piecewise_divisions(
    pieces: &[MathExpression],
    evaluator: &Evaluator,
    diagnostics: &mut Vec<MathDiagnostic>,
) {
    for piece in pieces {
        match (piece.head_symbol(), piece.arguments()) {
            (Some(MathSymbol::Piece), [value, condition]) => {
                undefined_divisions(condition, evaluator, diagnostics);
                let truth = if is_closed(condition) {
                    evaluator.truth(condition).ok()
                } else {
                    None
                };
                if truth != Some(false) {
                    undefined_divisions(value, evaluator, diagnostics);
                }
                if truth == Some(true) {
                    return;
                }
            }
            _ => undefined_divisions(piece, evaluator, diagnostics),
        }
    }
}

/// Whether an expression mentions no variable and binds none, so that it has
/// one value whatever the formula around it says.
fn is_closed(expression: &MathExpression) -> bool {
    match expression.kind() {
        MathExpressionKind::Variable(_)
        | MathExpressionKind::Bind { .. }
        | MathExpressionKind::Error(_) => false,
        MathExpressionKind::Apply { head, arguments } => {
            is_closed(head) && arguments.iter().all(is_closed)
        }
        _ => true,
    }
}

/// The kind of statement at the top of a meaning.
fn kind_of(expression: &MathExpression) -> StatementKind {
    let MathExpressionKind::Apply { head, arguments } = expression.kind() else {
        return match expression.kind() {
            MathExpressionKind::Symbol(MathSymbol::True | MathSymbol::False) => {
                StatementKind::Logical
            }
            MathExpressionKind::Bind {
                binder: MathSymbol::Forall | MathSymbol::Exists,
                ..
            } => StatementKind::Logical,
            _ => StatementKind::Expression,
        };
    };
    let MathExpressionKind::Symbol(symbol) = head.kind() else {
        return StatementKind::Expression;
    };
    match symbol {
        MathSymbol::Eq
        | MathSymbol::Approx
        | MathSymbol::Identical
        | MathSymbol::Congruent
        | MathSymbol::Similar
        | MathSymbol::Proportional => StatementKind::Equation,
        MathSymbol::Neq
        | MathSymbol::Lt
        | MathSymbol::Gt
        | MathSymbol::Leq
        | MathSymbol::Geq
        | MathSymbol::MuchLess
        | MathSymbol::MuchGreater => StatementKind::Inequality,
        MathSymbol::Defined => StatementKind::Definition,
        MathSymbol::In
        | MathSymbol::NotIn
        | MathSymbol::Subset
        | MathSymbol::ProperSubset
        | MathSymbol::NotSubset
        | MathSymbol::NotProperSubset
        | MathSymbol::Superset
        | MathSymbol::ProperSuperset => StatementKind::Membership,
        MathSymbol::Equations => StatementKind::System,
        // A relation chain is the conjunction of its links, and is the kind
        // of its links: an equation if all are, an inequality if any is.
        MathSymbol::And => {
            let kinds: Vec<StatementKind> = arguments.iter().map(kind_of).collect();
            let all = |wanted: &[StatementKind]| kinds.iter().all(|kind| wanted.contains(kind));
            if all(&[StatementKind::Equation]) {
                StatementKind::Equation
            } else if all(&[StatementKind::Equation, StatementKind::Inequality]) {
                StatementKind::Inequality
            } else {
                StatementKind::Logical
            }
        }
        MathSymbol::Or
        | MathSymbol::Not
        | MathSymbol::Implies
        | MathSymbol::Equivalent
        | MathSymbol::Xor
        | MathSymbol::Divides
        | MathSymbol::NotDivides => StatementKind::Logical,
        _ => StatementKind::Expression,
    }
}

/// Whether an equation (or a chain of them) between polynomials holds.
fn identity_of(expression: &MathExpression) -> Option<PolynomialIdentity> {
    let links: Vec<&MathExpression> = match expression.head_symbol() {
        Some(MathSymbol::And) => expression.arguments().iter().collect(),
        Some(MathSymbol::Eq) => vec![expression],
        _ => return None,
    };
    let mut unknowns = Vec::new();
    let mut degree = 0;
    let mut holds = true;
    for link in links {
        let (Some(MathSymbol::Eq), [left, right]) = (link.head_symbol(), link.arguments()) else {
            return None;
        };
        let difference =
            Polynomial::from_expression(left)?.checked_sub(&Polynomial::from_expression(right)?)?;
        if difference.is_zero() {
            continue;
        }
        holds = false;
        if difference.as_constant().is_some() {
            return Some(PolynomialIdentity::Contradiction);
        }
        unknowns.extend(difference.unknowns());
        degree = degree.max(difference.degree());
    }
    if holds {
        return Some(PolynomialIdentity::Holds);
    }
    unknowns.sort();
    unknowns.dedup();
    Some(PolynomialIdentity::Condition { unknowns, degree })
}
