use std::rc::Rc;

/// A successful match: each group's span in bytes of `string`, or `None`
/// when the group took no part.
pub(crate) struct PyMatch {
    /// Whether it matched bytes (held here as their Latin-1 string).
    pub bytes: bool,
    pub string: Rc<str>,
    pub groups: Vec<Option<(usize, usize)>>,
    pub names: Vec<Option<String>>,
    /// Where the search started and ended (`pos`, `endpos`).
    pub pos: usize,
    pub endpos: usize,
    /// The group that closed last (`lastindex`).
    pub last: Option<usize>,
}
