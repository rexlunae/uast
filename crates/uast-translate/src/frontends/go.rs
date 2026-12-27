use crate::{
    FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
};
use std::collections::HashSet;
use std::path::Path;
use uast_core::ProgressSink;

/// The Go frontend: parses Go files with tree-sitter and lowers them to the
/// Spec 0007 static semantic IR.
pub struct GoFrontend;

impl GoFrontend {
    /// The frontend.
    pub const fn new() -> Self {
        Self
    }
}

impl Default for GoFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl Frontend for GoFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Go
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("go") => Some(FileRole::CompiledUnit),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let sources = package_sources(input);
        let refs: Vec<&str> = sources.iter().map(String::as_str).collect();
        let (program, entry) = uast_go::lower_in_package(input.source, &refs).map_err(|error| {
            if error.line > 0 {
                FrontendError::located(
                    input.path,
                    error.line,
                    error.column.max(1),
                    "go lowering",
                    error.message,
                )
            } else {
                FrontendError::new(error.message).with_path(input.path)
            }
        })?;
        let exported: HashSet<String> = program
            .functions
            .iter()
            .filter(|function| {
                function
                    .name
                    .chars()
                    .next()
                    .is_some_and(|character| character.is_uppercase())
            })
            .map(|function| function.name.clone())
            .collect();
        let mut unit = LoweredUnit::new(LanguageId::Go, input.path, program)
            .with_exported(exported)
            .with_mode(input.mode());
        if let Some(entry) = entry {
            unit = unit.with_entry(entry);
        }
        Ok(unit)
    }
}

/// Reads the other Go files of the same package directory so the lowerer
/// sees their declarations. Files that cannot be read fall back to the
/// current file alone.
fn package_sources(input: &FrontendInput<'_>) -> Vec<String> {
    let mut sources = vec![input.source.to_string()];
    let directory = input.path.parent().unwrap_or_else(|| Path::new(""));
    let full_directory = input.context.root.join(directory);
    let Ok(entries) = std::fs::read_dir(&full_directory) else {
        return sources;
    };
    let current = input
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let mut paths: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension().and_then(|extension| extension.to_str()) == Some("go")
                && path.file_name().and_then(|name| name.to_str()) != Some(current)
                && !path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with("_test.go"))
        })
        .collect();
    paths.sort();
    for path in paths {
        if let Ok(source) = std::fs::read_to_string(&path) {
            sources.push(source);
        }
    }
    sources
}
