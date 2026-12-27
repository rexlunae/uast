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
    /// Whether the return type and each parameter was written with a leading
    /// `::`, naming a global tag an include must not rebind.
    pub(crate) absolute: AbsoluteTypes,
}
