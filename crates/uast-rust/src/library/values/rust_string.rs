use super::*;

/// An owned, growable `String`. A string literal (`&str`) is a plain
/// string value; a `String` can change in place, through every name it
/// is reachable by, as `push_str` on a `&mut String` changes the caller's.
pub struct RustString(pub RefCell<String>);
