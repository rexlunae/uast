use crate::Value;

/// A class member read and written through functions rather than stored
/// (Python's `property`, C#'s and JavaScript's getters and setters): reading
/// it from an object calls `get` with the object, setting it calls `set`
/// with the object and the value, deleting it calls `delete`.
pub struct Accessor {
    pub get: Option<Value>,
    pub set: Option<Value>,
    pub delete: Option<Value>,
    /// What describes it (Python's `__doc__`).
    pub doc: Value,
}
