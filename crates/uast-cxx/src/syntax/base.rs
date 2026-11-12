use super::{Access, Name};

#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub name: Name,
    pub access: Option<Access>,
    pub virtual_: bool,
    pub pack: bool,
}
