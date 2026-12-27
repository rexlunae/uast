#[allow(unused_imports)]
use super::*;

/// A function definition seen in an input file: the file it is in, its kept
/// name and signature there, and whether that file's own text makes it
/// `static`.
pub(crate) struct Definition {
    pub(crate) file: usize,
    pub(crate) name: String,
    pub(crate) signature: Signature,
    pub(crate) is_static: bool,
}
