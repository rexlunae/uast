use std::rc::Rc;

use super::Storage;
use crate::sema::TypeId;

/// A local variable or parameter in scope.
#[derive(Debug, Clone)]
pub(crate) struct Local {
    /// Its name in the source.
    pub(crate) name: Rc<str>,
    /// The binding that holds it, unique in its function.
    pub(crate) binding: String,
    /// Its type, without the reference a reference has.
    pub(crate) ty: TypeId,
    pub(crate) storage: Storage,
}
