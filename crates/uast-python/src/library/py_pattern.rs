use stdpython::stdlib::re::Regex;

/// A compiled regular expression (`re.compile`).
pub(crate) struct PyPattern {
    pub regex: Regex,
    pub pattern: String,
    pub flags: i128,
}
