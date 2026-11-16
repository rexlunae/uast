use super::ArgumentSource;
use std::collections::BTreeSet;

/// A call of a function the program defines.
#[derive(Debug, Clone)]
pub(crate) struct CallSite {
    pub(crate) callee: String,
    pub(crate) sources: Vec<ArgumentSource>,
    /// The variables each argument names, in any way.
    pub(crate) mentions: Vec<BTreeSet<String>>,
}
