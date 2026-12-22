use serde::{Deserialize, Serialize};

/// Atomic memory operation performed by
/// [`ExpressionKind::Atomic`](crate::ExpressionKind::Atomic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AtomicOp {
    /// Atomically reads a value at `address`.
    Load,
    /// Atomically writes `value` to `address`, returning `Unit`.
    Store,
    /// Atomically replaces the value at `address` with `value`, returning the previous value.
    Exchange,
    /// Atomically compares `*address` with `expected`, replacing with `value` if equal;
    /// returns the previous value (or success boolean via `CompareExchangeWeak`).
    CompareExchange,
    /// Atomically adds `value` to `*address`, returning the previous value.
    FetchAdd,
    /// Atomically subtracts `value` from `*address`, returning the previous value.
    FetchSub,
    /// Atomically bitwise-ANDs `value` into `*address`, returning the previous value.
    FetchAnd,
    /// Atomically bitwise-ORs `value` into `*address`, returning the previous value.
    FetchOr,
    /// Atomically bitwise-XORs `value` into `*address`, returning the previous value.
    FetchXor,
}
