use crate::c_units::is_included;
use crate::frontends::c_tree::parse_c;
use crate::frontends::preprocess::preprocess;
use crate::{
    FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    MigrationNote,
};
use std::path::Path;
use uast_core::ProgressSink;
use uast_rustgen::{COptions, CSource};
use uast_semantic::Program;

/// Lowers C translation units to the semantic layer through `uast-rustgen`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CFrontend;

impl CFrontend {
    /// A C frontend.
    pub fn new() -> Self {
        Self
    }
}

impl Frontend for CFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::C
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("c") => Some(FileRole::CompiledUnit),
            Some("h" | "inc" | "inl" | "ipp" | "def" | "tcc" | "tpp") => {
                Some(FileRole::IncludedHeader)
            }
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let path = input.path.to_string_lossy().into_owned();
        if is_included(&path) {
            return Ok(
                LoweredUnit::new(LanguageId::C, input.path, Program::default())
                    .with_mode(input.mode())
                    .with_notes(vec![MigrationNote::at(
                        path,
                        "header read through the C units that include it",
                    )]),
            );
        }
        let (preprocessed, constants) = preprocess(input, sink)?;
        let tree = parse_c(&preprocessed.text).map_err(|error| {
            FrontendError::new(format!("{path}: {error}")).with_path(input.path)
        })?;
        let source = CSource {
            path: &path,
            source: &preprocessed.text,
            tree: &tree,
            constants: &constants,
        };
        let mut sources = [source];
        let options = COptions {
            separate_units: true,
            ..COptions::default()
        };
        let (program, exported, entry) =
            uast_rustgen::lower_c_set_with_exports(&mut sources[..], &options).map_err(
                |error| FrontendError::new(format!("{path}: {error}")).with_path(input.path),
            )?;
        let mut unit = LoweredUnit::new(LanguageId::C, input.path, program)
            .with_mode(input.mode())
            .with_exported(exported);
        if let Some(entry) = entry {
            unit = unit.with_entry(entry);
        }
        Ok(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::CFrontend;
    use crate::{FileContext, Frontend, FrontendInput, LanguageId, TranslateOptions};
    use std::path::Path;
    use uast_core::NullProgress;

    #[test]
    fn c_main_lowers_to_a_program_with_an_entry() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let source = "int twice(int v) { return v * 2; }\nint main(void) { return twice(3); }\n";
        std::fs::write(root.join("main.c"), source).unwrap();
        let context = FileContext::whole_tree(root);
        let options = TranslateOptions::default();
        let input = FrontendInput::new(Path::new("main.c"), source, &context, &options);
        let unit = CFrontend.lower(&input, &NullProgress).unwrap();
        assert_eq!(unit.language, LanguageId::C);
        assert!(unit.entry.is_some(), "a C program has an entry");
        assert!(unit.program.functions.iter().any(|f| f.name == "twice"));
    }
}
