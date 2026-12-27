#[allow(unused_imports)]
use super::*;

/// A typedef declaration: the type it names, the file that declares it, and
/// whether its underlying type is itself fixed where written (`::` or another
/// fixed typedef) instead of moving with the file when the file is included
/// inside a namespace.
pub(crate) struct Typedef {
    pub(crate) ty: CType,
    pub(crate) file: usize,
    pub(crate) fixed: bool,
}
