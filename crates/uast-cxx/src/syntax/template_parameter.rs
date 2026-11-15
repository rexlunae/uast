use super::{Name, Tokens, TypeName};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum TemplateParameter {
    /// `typename T = int`, `class... Ts`, or a constrained `C T`.
    Type {
        name: Option<Rc<str>>,
        /// The token of its name, or where its name would be.
        at: usize,
        pack: bool,
        default: Option<TypeName>,
        /// Its type-constraint's tokens: `C` or `C<U>`.
        constraint: Option<Tokens>,
    },
    /// `int N = 3`, `auto V`.
    Value {
        name: Option<Rc<str>>,
        at: usize,
        ty: TypeName,
        pack: bool,
        default: Option<Tokens>,
    },
    /// `template <class> class C`.
    Template {
        parameters: Vec<TemplateParameter>,
        name: Option<Rc<str>>,
        at: usize,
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

    /// The token of its name, or where its name would be.
    pub fn at(&self) -> usize {
        match self {
            Self::Type { at, .. } | Self::Value { at, .. } | Self::Template { at, .. } => *at,
        }
    }
}
