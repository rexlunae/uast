use super::{Name, Tokens, TypeName};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum TemplateParameter {
    /// `typename T = int`, `class... Ts`, or a constrained `C T`.
    Type {
        name: Option<Rc<str>>,
        pack: bool,
        default: Option<TypeName>,
        constraint: Option<Name>,
    },
    /// `int N = 3`, `auto V`.
    Value {
        name: Option<Rc<str>>,
        ty: TypeName,
        pack: bool,
        default: Option<Tokens>,
    },
    /// `template <class> class C`.
    Template {
        parameters: Vec<TemplateParameter>,
        name: Option<Rc<str>>,
        pack: bool,
        default: Option<Name>,
    },
}

impl TemplateParameter {
    pub fn name(&self) -> Option<&Rc<str>> {
        match self {
            Self::Type { name, .. } | Self::Value { name, .. } | Self::Template { name, .. } => {
                name.as_ref()
            }
        }
    }
}
