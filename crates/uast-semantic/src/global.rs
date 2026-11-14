use crate::{Expression, ValueType};
use serde::{Deserialize, Serialize};
use uast_core::Span;

/// A variable that exists for the whole run of the program, visible in every
/// function and in the top-level body unless a local binding of the same name
/// hides it. Its initial `value` is a constant: built from literals,
/// [`Zero`](crate::ExpressionKind::Zero), records and arrays of constants,
/// conversions and operators applied to constants, and the
/// [`Address`](crate::ExpressionKind::Address) of a global or of a part of one
/// at constant indices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Global {
    pub name: String,
    pub value_type: ValueType,
    pub value: Expression,
    pub span: Span,
    /// Never written: a named constant, as a C macro the preprocessor kept
    /// by name is (`#define BUFSIZE (4 * 1024)`). Its `value` is then built
    /// from literals, operators and other constants only.
    #[serde(default)]
    pub constant: bool,
}
