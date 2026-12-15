use uast_semantic::Program;

/// A lowered program, and the name its entry function was given, or the
/// names of the functions a library exports.
#[derive(Debug, Clone)]
pub struct Lowered {
    pub program: Program,
    pub entry: String,
    /// With classes kept ([`lower_classes`](super::lower_classes)), each
    /// class that could be kept as a record and was left as bytes, and
    /// why: one sentence that names it. Those left so for themselves come
    /// first, then each left so because it holds one of them, or one of
    /// these, in a member or an array.
    pub declined: Vec<String>,
    /// For a library ([`lower_library`](super::lower_library)), the name
    /// each function it exports was given; its [`entry`](Self::entry) is
    /// then empty.
    pub exported: Vec<String>,
}
