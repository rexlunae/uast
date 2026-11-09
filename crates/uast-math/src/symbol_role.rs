//! What a named symbol of a notation stands for in the layout.

use serde::{Deserialize, Serialize};

/// What a named symbol (`\alpha`, `\sin`, `\leq`) becomes in the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SymbolRole {
    /// A letter or constant: an `Identifier` (`\alpha`, `\infty`).
    Identifier,
    /// A function name set upright: an `Identifier` whose value is the name (`\sin`).
    Function,
    /// A function name that takes limits under it (`\lim`, `\max`).
    LimitFunction,
    /// An operator, relation or fence: an `Operator` whose class the
    /// [`OperatorDictionary`](crate::OperatorDictionary) gives.
    Operator,
}
