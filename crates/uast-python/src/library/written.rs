/// What a parser was given that options did not take, as `parse` hands it
/// to `finish`: the positionals and where each stood among the tokens,
/// where a `--` stood, and the tokens it did not recognize with where each
/// stood, so what is left over keeps the order it was written in.
pub(crate) struct Written {
    pub positionals: Vec<String>,
    pub positional_at: Vec<usize>,
    /// Where among the positionals a `--` stood, and whether an option
    /// came between it and the positional before it.
    pub dash: Option<(usize, bool)>,
    /// Where among the tokens the `--` stood.
    pub dash_at: usize,
    pub extras: Vec<(usize, String)>,
}
