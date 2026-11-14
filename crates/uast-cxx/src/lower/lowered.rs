use uast_semantic::Program;

/// A lowered program, and the name its entry function was given.
#[derive(Debug, Clone)]
pub struct Lowered {
    pub program: Program,
    pub entry: String,
}
