use super::{Parameter, Qualifiers, TypeName};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionType {
    pub result: TypeName,
    pub parameters: Vec<Parameter>,
    pub variadic: bool,
    pub qualifiers: Qualifiers,
    /// `&` or `&&` after the parameters.
    pub reference: Option<Rc<str>>,
    pub noexcept: bool,
}
