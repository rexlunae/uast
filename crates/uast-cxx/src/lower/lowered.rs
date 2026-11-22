use uast_semantic::Program;

/// A lowered program, and the name its entry function was given.
#[derive(Debug, Clone)]
pub struct Lowered {
    pub program: Program,
    pub entry: String,
    /// With classes kept ([`lower_classes`](super::lower_classes)), each
    /// class that could be kept as a record and was left as bytes, and
    /// why: one sentence that names it.
    pub declined: Vec<String>,
}
