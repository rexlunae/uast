use crate::{
    scope::Scope,
    template::Template,
    value::{Members, Value},
};
use std::{collections::HashMap, rc::Rc};

/// What one scope holds.
#[derive(Default)]
pub(crate) struct ScopeData {
    pub vars: HashMap<Rc<str>, Value>,
    pub templates: HashMap<Rc<str>, Rc<Template>>,
    /// `set_defaults` values, by target type or template name.
    pub defaults: HashMap<Rc<str>, Rc<Members>>,
    /// The scope it is nested in, whose variables it can read.
    pub parent: Option<Scope>,
}
