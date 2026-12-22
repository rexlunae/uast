use serde::{Deserialize, Serialize};

/// Interior mutability or synchronization strategy of a
/// [`TypeDefinition::Cell`](crate::TypeDefinition::Cell).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CellKind {
    /// Single-threaded interior mutability by copy/replace (Rust `Cell<T>`).
    Copy,
    /// Single-threaded runtime borrow-checked cell (Rust `RefCell<T>`).
    #[default]
    RuntimeChecked,
    /// Mutual-exclusion synchronized container (Rust `Mutex<T>`, Java `synchronized`, Go `sync.Mutex`).
    Mutex,
    /// Reader-writer lock container (Rust `RwLock<T>`, Go `sync.RWMutex`).
    RwLock,
    /// Hardware atomic scalar/pointer cell (`Atomic*`).
    Atomic,
}
