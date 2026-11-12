use super::{Meaning, ScopeId, ScopeKind};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Debug)]
pub struct Scope {
    pub kind: ScopeKind,
    pub parent: Option<ScopeId>,
    pub names: HashMap<Rc<str>, Meaning>,
    /// Named namespaces and classes declared in it.
    pub children: HashMap<Rc<str>, ScopeId>,
    /// Namespaces whose names it sees (`using namespace`, inline
    /// namespaces).
    pub using: Vec<ScopeId>,
    /// Inline namespaces, whose members are also its members.
    pub inline: Vec<ScopeId>,
    /// The scopes of a class's bases, as far as they are known.
    pub bases: Vec<ScopeId>,
    /// A class whose bases include one not known (a template parameter):
    /// a name not found in it may still be one of its members.
    pub open: bool,
}

impl Scope {
    pub(super) fn new(kind: ScopeKind, parent: Option<ScopeId>) -> Self {
        Self {
            kind,
            parent,
            names: HashMap::new(),
            children: HashMap::new(),
            using: vec![],
            inline: vec![],
            bases: vec![],
            open: false,
        }
    }
}
