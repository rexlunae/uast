//! What an equation of a model does.

use serde::{Deserialize, Serialize};

/// What an equation does in its model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EquationKind {
    /// A CellML equation: one relation among a component's variables.
    Equation,
    /// The target takes the expression's value: an SBML assignment rule or
    /// event assignment, a CellML reset value.
    Assignment,
    /// The target's rate of change is the expression: an SBML rate rule.
    Rate,
    /// The expression is zero: an SBML algebraic rule.
    Algebraic,
    /// The target's value at the start: an SBML initial assignment.
    Initial,
    /// A reaction's rate: an SBML kinetic law.
    RateLaw,
    /// When an event happens: an SBML trigger, a CellML test value.
    Trigger,
    /// How long after its trigger an SBML event's assignments happen.
    Delay,
    /// Which of two simultaneous SBML events goes first.
    Priority,
    /// A condition an SBML model must keep.
    Constraint,
    /// A named function an SBML model defines, a `lambda`.
    Function,
}

impl EquationKind {
    /// The kind as a tree attribute names it, `rate_law`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Equation => "equation",
            Self::Assignment => "assignment",
            Self::Rate => "rate",
            Self::Algebraic => "algebraic",
            Self::Initial => "initial",
            Self::RateLaw => "rate_law",
            Self::Trigger => "trigger",
            Self::Delay => "delay",
            Self::Priority => "priority",
            Self::Constraint => "constraint",
            Self::Function => "function",
        }
    }
}
