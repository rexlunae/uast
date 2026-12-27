#[allow(unused_imports)]
use super::*;

/// For each type in a function signature, whether an include must keep the
/// record bound where it was written rather than rebind it in the including
/// namespace: the type was written with a leading `::`, naming a global tag,
/// or through a typedef, whose underlying record is bound at the typedef
/// declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinnedTypes {
    pub(crate) ret: bool,
    pub(crate) parameters: Vec<bool>,
}
