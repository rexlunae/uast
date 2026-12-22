use serde::{Deserialize, Serialize};

/// Thread-safety guarantees of a type (Rust `Send`/`Sync`, Swift `Sendable`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThreadSafety {
    /// May be transferred across threads (`Send`).
    Send,
    /// May be shared by immutable reference across threads (`Sync`).
    Sync,
    /// Both `Send` and `Sync`.
    SendSync,
    /// Confined to one thread (`!Send + !Sync`).
    Unsync,
}
