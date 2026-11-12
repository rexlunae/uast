use std::rc::Rc;

use crate::syntax::TypeName;

/// An enumeration declaration.
#[derive(Debug, Clone)]
pub struct Enumeration {
    pub scoped: bool,
    /// Its fixed underlying type, when written.
    pub underlying: Option<Rc<TypeName>>,
    pub defined: bool,
}
