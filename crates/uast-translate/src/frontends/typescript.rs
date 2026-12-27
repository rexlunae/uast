use crate::{
    FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    LoweringMode, MigrationNote,
};
use std::path::Path;
use uast_core::ProgressSink;

/// The TypeScript frontend: annotated modules lower statically to Spec `0007`
/// IR; unannotated modules fall back to the dynamic host unless the policy
/// refuses dynamic lowering.
pub struct TypeScriptFrontend;

impl TypeScriptFrontend {
    /// The frontend.
    pub const fn new() -> Self {
        Self
    }
}

impl Default for TypeScriptFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl Frontend for TypeScriptFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::TypeScript
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".d.ts"))
        {
            return Some(FileRole::Ignored);
        }
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("ts" | "tsx") => Some(FileRole::CompiledUnit),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let ast = uast_typescript::TypeScriptParser::parse(input.source)
            .map_err(|message| FrontendError::new(message).with_path(input.path))?;
        if input.mode() != LoweringMode::Dynamic {
            match uast_typescript::lower_static(&ast, input.source) {
                Ok(static_program) => {
                    let mut unit =
                        LoweredUnit::new(self.language(), input.path, static_program.program)
                            .with_mode(LoweringMode::Static);
                    if let Some(entry) = static_program.entry {
                        unit = unit.with_entry(entry);
                    }
                    if !static_program.exported.is_empty() {
                        unit = unit.with_exported(static_program.exported);
                    }
                    return Ok(unit);
                }
                Err(error) => {
                    if !input.policy().allows_dynamic() {
                        return Err(FrontendError::located(
                            input.path,
                            error.line(),
                            error.column(),
                            error.construct(),
                            error.message(),
                        ));
                    }
                }
            }
        } else if !input.policy().allows_dynamic() {
            return Err(FrontendError::located(
                input.path,
                1,
                1,
                "dynamic module",
                "this module needs the dynamic Core ECMAScript runtime",
            ));
        }
        let program = uast_javascript::lower_module(&ast.module)
            .map_err(|error| FrontendError::new(error.to_string()).with_path(input.path))?;
        Ok(LoweredUnit::new(self.language(), input.path, program)
            .with_mode(LoweringMode::Dynamic)
            .with_notes(vec![MigrationNote::at(
                input.path.to_string_lossy(),
                "dynamic Core ECMAScript runtime (JsHost)",
            )]))
    }
}
