use std::rc::Rc;
use uast_eval::Value;

/// A successful match: each group's span in bytes of `string`, or `None`
/// when the group took no part.
pub(crate) struct PyMatch {
    /// Whether it matched bytes (held here as their Latin-1 string).
    pub bytes: bool,
    pub string: Rc<str>,
    /// What was searched, as it was given: what `string` gives back, and
    /// for a buffer that can change, where groups are read from as it is
    /// when they are asked for.
    pub subject: Value,
    pub groups: Vec<Option<(usize, usize)>>,
    pub names: Vec<Option<String>>,
    /// Where the search started and ended (`pos`, `endpos`).
    pub pos: usize,
    pub endpos: usize,
    /// The group that closed last (`lastindex`).
    pub last: Option<usize>,
}
