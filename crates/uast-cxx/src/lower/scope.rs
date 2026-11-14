use super::{Cleanup, Local};

/// A block's scope: the locals it declares, and the objects to destroy
/// when it ends, in the order they were made.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    pub(crate) locals: Vec<Local>,
    pub(crate) cleanups: Vec<Cleanup>,
}
