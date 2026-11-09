//! One term of a row.

use uast_core::NodeId;

use super::Operand;
use crate::{MathExpression, MathSymbol, Variable};

/// One term of a row.
#[derive(Debug, Clone)]
pub(super) enum Term {
    Operand(Operand),
    Operator {
        value: String,
        node: NodeId,
    },
    /// A big operator (`∑`, `∫`, `lim`) and the layout of its limits.
    Big {
        symbol: MathSymbol,
        under: Option<NodeId>,
        over: Option<NodeId>,
        node: NodeId,
    },
    /// A function name and what its scripts say about it.
    Function {
        head: MathExpression,
        power: Option<MathExpression>,
        inverse: bool,
        base: Option<MathExpression>,
        node: NodeId,
    },
    /// `dx` after an integrand.
    Differential {
        variable: Variable,
        node: NodeId,
    },
    /// `d/dx` or `∂/∂x`, the operator; `of` is set for `dy/dx`.
    Derivative {
        variable: Variable,
        order: u32,
        partial: bool,
        of: Option<MathExpression>,
        node: NodeId,
    },
}
