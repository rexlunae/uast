use serde::{Deserialize, Serialize};

/// What a function that belongs to a type is to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MemberRole {
    /// Called on a value of the type: its first parameter is a borrow of
    /// the type, or an address where no reference has been made of it
    /// yet. A member function in C++, Java, C#, Swift or Kotlin, a
    /// method with a receiver in Go, a `self` method in Rust or Python.
    Method,
    /// A method that gives a value of the type its first state: it is
    /// called on a value that holds the type's zero, before anything
    /// else uses the value, and gives nothing. A constructor in C++,
    /// `__init__` in Python, an initializer in Objective-C. Where a
    /// variable is bound to the zero and filled at once,
    /// [`Program::construct`](crate::Program::construct) binds it to
    /// what a [`Constructor`](Self::Constructor) made of this gives.
    Initializer,
    /// Belongs to the type and is called on no value of it: a static
    /// member function, a class method, an associated function.
    Associated,
    /// Gives a new value of the type, or a new owner of one, and is
    /// called on no value of it: a constructor, an `init`, `new`.
    Constructor,
    /// A method the program itself calls on a value of the type as the
    /// last thing done with it: a frontend that writes out where each
    /// value ends states the method it calls there so (a destructor in
    /// C++ as `uast-cxx` lowers it, `Destroy` in Pascal).
    /// [`Program::finalize`](crate::Program::finalize) makes it the
    /// type's [`Finalizer`](Self::Finalizer) where every call of it is
    /// one a finalizer runs.
    Destructor,
    /// Run on a value of the type once, when the value's life ends: its
    /// one parameter is a borrow of the type that always reaches a value,
    /// and it gives nothing. A destructor in C++, a `deinit` in Swift, `Drop` in Rust.
    Finalizer,
}
