use crate::{Code, Map, Scope};
use std::cell::RefCell;
use std::rc::Rc;
use uast_semantic::Function;

/// A function of a program as a value: it runs in a scope nested in the one
/// it was made in.
pub struct Closure {
    pub(crate) code: Rc<Code>,
    pub(crate) index: usize,
    pub(crate) scope: Rc<Scope>,
    /// Members the program has set on the function: its `__dict__`.
    pub fields: Rc<RefCell<Map>>,
    /// What the host keeps about the function, which the program does
    /// not see among its members.
    pub kept: RefCell<Map>,
}

impl Closure {
    pub fn function(&self) -> &Function {
        &self.code.program().functions[self.index]
    }

    pub fn name(&self) -> &str {
        &self.function().name
    }

    /// The scope the function was made in, which its body's scope nests
    /// in: where the names it reads are found.
    pub fn scope(&self) -> &Rc<Scope> {
        self.scope.lend();
        &self.scope
    }

    /// `name` as bound in the outermost scope the function closed over:
    /// its module's top level.
    pub fn module_binding(&self, name: &str) -> Option<crate::Value> {
        let mut scope = &self.scope;
        while let Some(parent) = &scope.parent {
            scope = parent;
        }
        scope.lookup(name)
    }
}
