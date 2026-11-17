use serde::{Deserialize, Serialize};

/// What a function that belongs to a type is to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MemberRole {
    /// Called on a value of the type: its first parameter is a borrow of
    /// the type, or an address where no reference has been made of it
    /// yet. A member function in C++, Java, C#, Swift or Kotlin, a
    /// method with a receiver in Go, a `self` method in Rust or Python.
    Method,
    /// Belongs to the type and is called on no value of it: a static
    /// member function, a class method, an associated function.
    Associated,
    /// Gives a new value of the type, or a new owner of one, and is
    /// called on no value of it: a constructor, an `init`, `new`.
    Constructor,
    /// Run on a value of the type once, when the value's life ends: its
    /// one parameter is a borrow of the type that writes, and it gives
    /// nothing. A destructor in C++, a `deinit` in Swift, `Drop` in Rust.
    Finalizer,
}
