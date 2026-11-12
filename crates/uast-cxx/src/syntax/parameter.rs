use super::{Tokens, TypeName};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: Option<Rc<str>>,
    pub ty: TypeName,
    pub default: Option<Tokens>,
}
