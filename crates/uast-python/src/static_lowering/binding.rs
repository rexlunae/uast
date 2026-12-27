//! The module-level binding a Python source name refers to.

/// One visible binding of a source name in a module, with the byte position
/// where the binding executes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binding {
    Function(usize),
    Class(usize),
    FunctionImport(usize),
    ModuleImport(usize),
    Variable(usize),
}

impl Binding {
    pub(crate) fn position(self) -> usize {
        match self {
            Binding::Function(position)
            | Binding::Class(position)
            | Binding::FunctionImport(position)
            | Binding::ModuleImport(position)
            | Binding::Variable(position) => position,
        }
    }
}
