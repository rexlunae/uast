use crate::{
    EmittedFile, FileContext, FileRole, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    TranslateOptions,
};
use std::path::Path;
use uast_core::ProgressSink;

/// Translates one source language's files into lowered units.
pub trait Frontend: Send + Sync {
    /// The language this frontend translates.
    fn language(&self) -> LanguageId;

    /// What this frontend makes of `path` in `context`.
    ///
    /// `None` means the file is not one this frontend handles (for example,
    /// another language). `Some(FileRole::Ignored)` means the frontend
    /// recognizes the file and explicitly excludes it from translation, which
    /// is recorded as [`Disposition::Ignored`](crate::Disposition::Ignored)
    /// rather than as an unsupported language file.
    fn handles_file(&self, path: &Path, context: &FileContext<'_>) -> Option<FileRole>;

    /// Lowers one file into a semantic unit.
    fn lower(
        &self,
        input: &FrontendInput<'_>,
        sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError>;

    /// Emits the crate files for dynamically lowered `units`, when this
    /// frontend supports dynamic fallback. `None` means the frontend leaves
    /// dynamic units to the caller and they are refused.
    fn emit_dynamic(
        &self,
        units: &[LoweredUnit],
        package: &str,
        options: &TranslateOptions,
    ) -> Result<Option<Vec<EmittedFile>>, FrontendError> {
        let _ = (units, package, options);
        Ok(None)
    }
}
