#[allow(unused_imports)]
use super::*;

/// A typedef declaration: the type it names, the file that declares it, the
/// namespaces it was declared in, and whether its underlying type is itself
/// fixed where written (`::` or another fixed typedef) instead of moving with
/// the file when the file is included inside a namespace.
pub(crate) struct Typedef {
    pub(crate) ty: CType,
    pub(crate) file: usize,
    /// The C++ namespaces the typedef was declared in, so a `static`
    /// prototype written through it binds its underlying tag name from the
    /// typedef's declaration scope.
    pub(crate) namespace: Vec<String>,
    pub(crate) fixed: bool,
}
