//! A formula's meaning.

use serde::{Deserialize, Serialize};
use std::fmt;
use uast_core::{NodeId, Rational};

use crate::{MathExpressionKind, MathSymbol, Variable};

/// What a formula, or a part of one, means, and the layout node it was read
/// from.
///
/// The meaning is a value rather than a spine tree: it is not lossless and does
/// not pretend to be. It points back into the layout through `source`, the way
/// the dependency layer points into a discourse tree. Every expression read
/// from a layout node carries that node. Parts the reading supplies rather
/// than reads have none: the head symbol of an application, a constant the
/// reading fills in (the `∞` of an open-ended sum), and the `lambda` around a
/// bound body. To find where such a part was written, go to
/// the nearest enclosing expression that has a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MathExpression {
    kind: MathExpressionKind,
    source: Option<NodeId>,
}

impl MathExpression {
    /// An expression of `kind` read from `source`.
    pub fn new(kind: MathExpressionKind, source: Option<NodeId>) -> Self {
        Self { kind, source }
    }

    /// An exact number.
    pub fn number(value: Rational) -> Self {
        Self::new(MathExpressionKind::Number(value), None)
    }

    /// A variable.
    pub fn variable(variable: Variable) -> Self {
        Self::new(MathExpressionKind::Variable(variable), None)
    }

    /// A symbol.
    pub fn symbol(symbol: MathSymbol) -> Self {
        Self::new(MathExpressionKind::Symbol(symbol), None)
    }

    /// `symbol` applied to `arguments`.
    pub fn apply(symbol: MathSymbol, arguments: Vec<Self>) -> Self {
        Self::new(
            MathExpressionKind::Apply {
                head: Box::new(Self::symbol(symbol)),
                arguments,
            },
            None,
        )
    }

    /// `head` applied to `arguments`.
    pub fn apply_to(head: Self, arguments: Vec<Self>) -> Self {
        Self::new(
            MathExpressionKind::Apply {
                head: Box::new(head),
                arguments,
            },
            None,
        )
    }

    /// `variables` bound by `binder` over `body`.
    pub fn bind(binder: MathSymbol, variables: Vec<Variable>, body: Self) -> Self {
        Self::new(
            MathExpressionKind::Bind {
                binder,
                variables,
                body: Box::new(body),
            },
            None,
        )
    }

    /// An expression with no meaning, and why.
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(MathExpressionKind::Error(message.into()), None)
    }

    /// This expression, read from `source`.
    pub fn at(mut self, source: NodeId) -> Self {
        self.source = Some(source);
        self
    }

    /// The form of the expression.
    pub fn kind(&self) -> &MathExpressionKind {
        &self.kind
    }

    /// The layout node the expression was read from, when there is one.
    pub fn source(&self) -> Option<NodeId> {
        self.source
    }

    /// The symbol at the head of an application, or the symbol itself.
    pub fn head_symbol(&self) -> Option<MathSymbol> {
        match &self.kind {
            MathExpressionKind::Symbol(symbol) => Some(*symbol),
            MathExpressionKind::Apply { head, .. } => match head.kind {
                MathExpressionKind::Symbol(symbol) => Some(symbol),
                _ => None,
            },
            _ => None,
        }
    }

    /// The arguments of an application; empty for anything else.
    pub fn arguments(&self) -> &[Self] {
        match &self.kind {
            MathExpressionKind::Apply { arguments, .. } => arguments,
            _ => &[],
        }
    }

    /// The variable this expression is, if it is one.
    pub fn as_variable(&self) -> Option<&Variable> {
        match &self.kind {
            MathExpressionKind::Variable(variable) => Some(variable),
            _ => None,
        }
    }

    /// Whether this expression, or any part of it, is an error.
    pub fn has_error(&self) -> bool {
        match &self.kind {
            MathExpressionKind::Error(_) => true,
            MathExpressionKind::Apply { head, arguments } => {
                head.has_error() || arguments.iter().any(Self::has_error)
            }
            MathExpressionKind::Bind { body, .. } => body.has_error(),
            _ => false,
        }
    }
}

/// Prefix notation with symbols by their name: `eq(plus(x, 1), 0)`,
/// `sum(integer_interval(1, n), lambda[i](i))`.
impl fmt::Display for MathExpression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            MathExpressionKind::Number(value) => write!(f, "{value}"),
            MathExpressionKind::Variable(variable) => write!(f, "{variable}"),
            MathExpressionKind::Symbol(symbol) => f.write_str(symbol.name()),
            MathExpressionKind::Apply { head, arguments } => {
                write!(f, "{head}(")?;
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{argument}")?;
                }
                f.write_str(")")
            }
            MathExpressionKind::Bind {
                binder,
                variables,
                body,
            } => {
                write!(f, "{}[", binder.name())?;
                for (index, variable) in variables.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{variable}")?;
                }
                write!(f, "]({body})")
            }
            MathExpressionKind::Text(text) => write!(f, "{text:?}"),
            MathExpressionKind::Error(message) => write!(f, "error({message:?})"),
        }
    }
}
