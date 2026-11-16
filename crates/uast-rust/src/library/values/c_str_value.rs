use super::*;

/// A `CStr` (and `CString`): bytes without a NUL among them, a NUL kept
/// after them where they are stored.
pub struct CStrValue(pub Rc<[u8]>);
