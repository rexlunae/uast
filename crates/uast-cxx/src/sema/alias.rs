use std::rc::Rc;

use super::EntityId;
use crate::syntax::TypeName;

/// `typedef T A;` or `using A = T;`, possibly an alias template.
#[derive(Debug, Clone)]
pub struct Alias {
    pub ty: Rc<TypeName>,
    /// Written `using A = ...` rather than with `typedef`.
    pub using: bool,
    /// An alias template's parameters.
    pub parameters: Option<Vec<EntityId>>,
}
