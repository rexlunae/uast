#[allow(unused_imports)]
use super::*;

/// For each type in a function signature, whether it was written with a
/// leading `::`, naming a global tag an include must not rebind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbsoluteTypes {
    pub(crate) ret: bool,
    pub(crate) parameters: Vec<bool>,
}
