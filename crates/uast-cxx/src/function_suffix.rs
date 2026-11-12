use crate::syntax::{FunctionType, TypeName};

/// A function declarator's parameters, and its trailing return type.
pub(crate) struct FunctionSuffix {
    pub(crate) ty: FunctionType,
    pub(crate) trailing: Option<TypeName>,
}
