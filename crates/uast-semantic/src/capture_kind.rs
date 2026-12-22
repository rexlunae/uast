use serde::{Deserialize, Serialize};

/// How a typed callable ([`TypeDefinition::Function`](crate::TypeDefinition::Function))
/// captures and uses its environment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureKind {
    /// Plain function pointer with no captured environment (`fn(...) -> R`).
    #[default]
    None,
    /// Callable with immutable environment (Rust `Fn`).
    Immutable,
    /// Callable that may mutate its captured environment (Rust `FnMut`).
    Mutable,
    /// Callable that consumes its captured environment on call (Rust `FnOnce`).
    Once,
    /// Shared/GC-allocated closure (Go, Java, C#, Swift, JS/TS, Python, ML).
    Shared,
}
