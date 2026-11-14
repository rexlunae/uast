use std::rc::Rc;

use super::Init;
use crate::sema::TypeId;

/// One thing a lambda captures: the closure's member holding it, and
/// what the member is made from.
#[derive(Debug, Clone)]
pub(crate) struct Capture {
    pub(crate) name: Rc<str>,
    /// The member's type: a reference for a capture by reference.
    pub(crate) ty: TypeId,
    pub(crate) init: Init,
    pub(crate) at: usize,
}
