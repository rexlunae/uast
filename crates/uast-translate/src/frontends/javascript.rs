use crate::{
    FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    LoweringMode, MigrationNote,
};
use std::path::Path;
use uast_core::ProgressSink;

/// The Core ECMAScript frontend: provable numeric modules lower statically,
/// everything else runs on the dynamic layer with `uast_javascript::JsHost`.
pub struct JavaScriptFrontend;

impl JavaScriptFrontend {
    /// The frontend.
    pub const fn new() -> Self {
        Self
    }
}

impl Default for JavaScriptFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl Frontend for JavaScriptFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::JavaScript
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("js" | "mjs" | "cjs" | "jsx") => Some(FileRole::CompiledUnit),
            Some("json")
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == "package.json") =>
            {
                Some(FileRole::Ignored)
            }
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let ast = uast_javascript::JavaScriptParser::parse(input.source)
            .map_err(|message| FrontendError::new(message).with_path(input.path))?;
        if input.mode() != LoweringMode::Dynamic {
            match uast_javascript::lower_static(&ast) {
                Ok(Some(program)) => {
                    return Ok(LoweredUnit::new(self.language(), input.path, program)
                        .with_mode(LoweringMode::Static));
                }
                Ok(None) => {}
                Err(error) => {
                    return Err(FrontendError::new(error.to_string()).with_path(input.path));
                }
            }
        }
        if !input.policy().allows_dynamic() {
            return Err(FrontendError::located(
                input.path,
                1,
                1,
                "dynamic module",
                "this module needs the dynamic Core ECMAScript runtime",
            ));
        }
        let program = uast_javascript::lower(&ast)
            .map_err(|error| FrontendError::new(error.to_string()).with_path(input.path))?;
        Ok(LoweredUnit::new(self.language(), input.path, program)
            .with_mode(LoweringMode::Dynamic)
            .with_notes(vec![MigrationNote::at(
                input.path.to_string_lossy(),
                "dynamic Core ECMAScript runtime (JsHost)",
            )]))
    }
}
