use serde::{Deserialize, Serialize};

/// Dispatch and subtyping semantics of a class, interface, or object type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectModel {
    /// Nominal subtyping/traits (Rust, C++, Java, C#, Kotlin, Swift).
    #[default]
    Nominal,
    /// Structural subtyping by member shape (Go interfaces, TypeScript interfaces).
    Structural,
    /// Prototype-delegation object model (JavaScript, Lua metatables).
    Prototype,
    /// Dynamic selector/message dispatch (Objective-C, Smalltalk, Ruby).
    MessagePassing,
}
