use crate::Expression;
use serde::{Deserialize, Serialize};

/// One argument of an [`Invoke`](crate::ExpressionKind::Invoke).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Argument {
    /// The next positional argument.
    Positional(Expression),
    /// The argument for the parameter of this name.
    Keyword(String, Expression),
    /// Each element of a list or tuple, as positional arguments.
    Spread(Expression),
    /// Each entry of a map with string keys, as keyword arguments.
    SpreadKeywords(Expression),
}
