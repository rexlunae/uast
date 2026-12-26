use crate::{FileContext, FileRole, FrontendError, FrontendInput, LanguageId, LoweredUnit};
use std::path::Path;
use uast_core::ProgressSink;

/// Translates one source language's files into lowered units.
pub trait Frontend: Send + Sync {
    /// The language this frontend translates.
    fn language(&self) -> LanguageId;

    /// What this frontend makes of `path` in `context`.
    fn handles_file(&self, path: &Path, context: &FileContext<'_>) -> FileRole;

    /// Lowers one file into a semantic unit.
    fn lower(
        &self,
        input: &FrontendInput<'_>,
        sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError>;
}
