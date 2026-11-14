use uast_semantic::Expression;

use crate::sema::TypeId;

/// An object to destroy when its scope or full-expression ends.
#[derive(Debug, Clone)]
pub(crate) struct Cleanup {
    /// Its address, free of effects.
    pub(crate) address: Expression,
    pub(crate) ty: TypeId,
}
