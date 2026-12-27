#[allow(unused_imports)]
use super::*;

/// A typedef declaration: the type it names, the file that declares it, the
/// namespaces it was declared in, and whether its underlying type is itself
/// fixed where written (`::` or another fixed typedef) instead of moving with
/// the file when the file is included inside a namespace.
pub(crate) struct Typedef {
    pub(crate) ty: CType,
    pub(crate) file: usize,
    /// The C++ namespaces the typedef's underlying tag name is looked up
    /// from: its own declaration scope, or the scope of the typedef it
    /// aliases when typedefs are chained across namespaces, so a `static`
    /// prototype written through it binds its underlying tag from where the
    /// tag was resolved.
    pub(crate) namespace: Vec<String>,
    pub(crate) fixed: bool,
}
