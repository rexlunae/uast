use std::rc::Rc;

use crate::syntax::{Tokens, TypeName};

/// A non-static data member.
#[derive(Debug, Clone)]
pub struct Field {
    pub ty: Rc<TypeName>,
    pub bit_width: Option<Tokens>,
    pub mutable: bool,
    /// Its default member initializer: after `=`, or inside braces.
    pub default: Option<Tokens>,
}
