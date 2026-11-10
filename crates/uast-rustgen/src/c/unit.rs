#[allow(unused_imports)]
use super::*;

#[derive(Default)]
pub(crate) struct Unit {
    pub(crate) typedefs: HashMap<String, CType>,
    pub(crate) signatures: BTreeMap<String, Signature>,
    /// Where each function was first declared: file index and span.
    pub(crate) declared_at: HashMap<String, (usize, Span)>,
    pub(crate) defined: HashSet<String>,
    pub(crate) exported: HashSet<String>,
    pub(crate) called: BTreeMap<String, (usize, Span)>,
    pub(crate) functions: Vec<Function>,
    pub(crate) entry: Option<String>,
    pub(crate) next_file: usize,
}
