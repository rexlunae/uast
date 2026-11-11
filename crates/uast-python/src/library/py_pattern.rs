use crate::library::py_regex::PyRegex;

/// A compiled regular expression (`re.compile`).
pub(crate) struct PyPattern {
    pub regex: PyRegex,
    pub pattern: String,
    pub flags: i128,
}
