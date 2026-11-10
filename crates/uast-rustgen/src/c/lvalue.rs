#[allow(unused_imports)]
use super::*;
use uast_semantic::Projection;

/// What a C lvalue designates.
#[derive(Debug, Clone)]
pub(crate) enum Lvalue {
    /// A variable held as a value, or part of one. `local` is the declaration
    /// of a local variable or parameter, `None` for a global or temporary.
    Place {
        root: String,
        path: Vec<Projection>,
        /// The variable's type, and the type of the part `path` reaches.
        root_ty: CType,
        ty: CType,
        local: Option<Local>,
    },
    /// Bytes in memory at `address`.
    Memory { address: Expression, ty: CType },
}

impl Lvalue {
    pub(crate) fn ty(&self) -> &CType {
        match self {
            Lvalue::Place { ty, .. } | Lvalue::Memory { ty, .. } => ty,
        }
    }
}

/// Where a local variable's declaration is, and so how it is identified when
/// its address is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Local {
    Declared(NodeId),
    /// A temporary the translation made, which has no address.
    Temporary,
}
