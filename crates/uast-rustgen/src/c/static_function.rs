#[allow(unused_imports)]
use super::*;

/// A function a file declares `static`: its kept name and signature, so a
/// same-named overload with other parameters is a distinct function.
pub(crate) struct StaticFunction {
    pub(crate) name: String,
    pub(crate) signature: Signature,
}
