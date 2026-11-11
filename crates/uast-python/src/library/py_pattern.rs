use crate::library::py_regex::PyRegex;

/// A compiled regular expression (`re.compile`).
pub(crate) struct PyPattern {
    pub regex: PyRegex,
    pub pattern: String,
    pub flags: i128,
    /// Whether it is a bytes pattern, whose matches are bytes.
    pub bytes: bool,
}
