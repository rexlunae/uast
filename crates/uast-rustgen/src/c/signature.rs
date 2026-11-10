#[allow(unused_imports)]
use super::*;

/// A function's C signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Signature {
    pub(crate) parameters: Vec<CType>,
    pub(crate) ret: CType,
}
