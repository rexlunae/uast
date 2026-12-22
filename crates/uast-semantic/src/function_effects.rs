use crate::ValueType;
use serde::{Deserialize, Serialize};

/// Computational effects and guarantees of a function or external declaration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FunctionEffects {
    /// Asynchronous function that may execute [`ExpressionKind::Await`](crate::ExpressionKind::Await).
    #[serde(default)]
    pub is_async: bool,
    /// Generator/coroutine function that may execute [`ExpressionKind::Yield`](crate::ExpressionKind::Yield).
    #[serde(default)]
    pub is_generator: bool,
    /// Type yielded by `Yield` inside a generator function.
    #[serde(default)]
    pub yield_type: Option<ValueType>,
    /// Typed exception that this function may throw (Swift `throws(E)`, Java `throws E`).
    #[serde(default)]
    pub throws: Option<ValueType>,
    /// Function has no observable side effects (may be memoized or eliminated if unused).
    #[serde(default)]
    pub is_pure: bool,
    /// Function never returns normally (C++ `[[noreturn]]`, Rust `-> !`).
    #[serde(default)]
    pub no_return: bool,
    /// Function executes in constant time with respect to secret inputs: analyses and
    /// emitters must not introduce early exits or secret-dependent branches.
    #[serde(default)]
    pub constant_time: bool,
}
