use uast_semantic::Expression;

use crate::sema::TypeId;

/// An object to destroy when its scope or full-expression ends.
#[derive(Debug, Clone)]
pub(crate) struct Cleanup {
    /// Its address, free of effects.
    pub(crate) address: Expression,
    pub(crate) ty: TypeId,
    /// A flag set once the object is made, when it is made in one
    /// branch of `?:` only: it is destroyed only if that flag is set.
    pub(crate) guard: Option<Expression>,
    /// When it was made, across temporaries and locals together: a
    /// return destroys them in the reverse of this order.
    pub(crate) order: usize,
}
