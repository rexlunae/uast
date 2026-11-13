use crate::library::source_digest::SourceDigest;
use uast_eval::Code;

/// One module compiled to Rust ahead of a run.
#[derive(Clone, Copy)]
pub(crate) struct CompiledModule {
    /// What its file held when it was compiled.
    pub(crate) source: SourceDigest,
    /// What makes its code.
    pub(crate) code: fn() -> Code,
}
