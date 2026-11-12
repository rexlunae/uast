use std::rc::Rc;

use super::ParameterKind;
use crate::syntax::{Name, Tokens, TypeName};

/// A template parameter.
#[derive(Debug, Clone)]
pub struct TemplateParameter {
    pub kind: ParameterKind,
    /// Its place among its template's parameters.
    pub index: usize,
    pub pack: bool,
    /// A value parameter's type.
    pub ty: Option<Rc<TypeName>>,
    pub default_type: Option<Rc<TypeName>>,
    pub default_value: Option<Tokens>,
    pub default_template: Option<Rc<Name>>,
}
