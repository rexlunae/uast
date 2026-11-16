/// One source file of a program whose spans share one numbering: where its
/// bytes begin in that numbering, and where each of its lines begins in it.
pub(crate) struct PositionFile {
    pub(crate) path: String,
    pub(crate) base: u64,
    pub(crate) end: u64,
    /// The offset each line starts at, the first line's first.
    pub(crate) lines: Vec<u64>,
}
