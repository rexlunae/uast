use serde::{Deserialize, Serialize};

/// How a single variable is captured by an
/// [`ExpressionKind::Closure`](crate::ExpressionKind::Closure).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureMode {
    /// Copied or moved into the closure by value.
    #[default]
    ByValue,
    /// Captured by shared immutable borrow (`&T`).
    ByBorrow,
    /// Captured by exclusive mutable borrow (`&mut T`).
    ByMutBorrow,
    /// Captured via a shared reference/cell (Go/JS/Python/C# closure variable).
    ByShared,
}
