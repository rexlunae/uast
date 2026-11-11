use crate::{Code, Scope};
use std::rc::Rc;
use uast_semantic::Function;

/// A function of a program as a value: it runs in a scope nested in the one
/// it was made in.
pub struct Closure {
    pub(crate) code: Rc<Code>,
    pub(crate) index: usize,
    pub(crate) scope: Rc<Scope>,
}

impl Closure {
    pub fn function(&self) -> &Function {
        &self.code.program.functions[self.index]
    }

    pub fn name(&self) -> &str {
        &self.function().name
    }
}
