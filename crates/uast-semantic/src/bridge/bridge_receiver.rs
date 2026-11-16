use serde::{Deserialize, Serialize};

/// The object a bridge's method is called on, taken by reference.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeReceiver {
    /// The type's name on the declaring side.
    pub type_name: String,
    /// Whether the method may change the object (`&mut self`).
    pub mutable: bool,
    /// Whether the object is pinned (`self: Pin<&mut T>`), as a foreign
    /// object that must not move is.
    pub pinned: bool,
}
