#[allow(unused_imports)]
use super::*;

/// A function a file declares `static`: its kept name and signature, so a
/// same-named overload with other parameters is a distinct function.
pub(crate) struct StaticFunction {
    pub(crate) name: String,
    pub(crate) signature: Signature,
    /// The C++ namespaces the signature's types were resolved in, relative
    /// to the declaring file, so an include in another namespace rebinds its
    /// tag names there.
    pub(crate) namespace: Vec<String>,
    /// Whether each signature type keeps the record bound where it was
    /// written (`::` or a fixed typedef) instead of rebinding in an include
    /// namespace.
    pub(crate) pinned: PinnedTypes,
}
