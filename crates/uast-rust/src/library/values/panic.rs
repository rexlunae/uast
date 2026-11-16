/// A panic unwinding: its message, and where in the program it was
/// raised (`file:line:column`) when the program's text says so.
pub struct Panic(pub String, pub Option<String>);
