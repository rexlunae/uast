use super::{Attribute, Tokens};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct Enumerator {
    pub name: Rc<str>,
    pub value: Option<Tokens>,
    pub attributes: Vec<Attribute>,
    pub at: usize,
}
