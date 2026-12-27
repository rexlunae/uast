use crate::frontends::cxx_raise::{is_cpp_path, raise, read_unit};
use crate::frontends::preprocess::{frontend_error, preprocess};
use crate::{
    FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    MigrationNote,
};
use std::collections::HashSet;
use std::path::Path;
use uast_core::ProgressSink;
use uast_semantic::Program;

/// Lowers C++ translation units through `uast-cxx`'s semantic layer, raising
/// them with `uast-rustgen`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CxxFrontend;

impl CxxFrontend {
    /// A C++ frontend.
    pub fn new() -> Self {
        Self
    }
}

impl Frontend for CxxFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Cpp
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        let text = path.to_string_lossy();
        if is_cpp_path(&text) {
            return Some(FileRole::CompiledUnit);
        }
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("h" | "hh" | "hpp" | "hxx" | "h++" | "H") => Some(FileRole::IncludedHeader),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let path = input.path.to_string_lossy().into_owned();
        if !is_cpp_path(&path) {
            return Ok(
                LoweredUnit::new(LanguageId::Cpp, input.path, Program::default())
                    .with_mode(input.mode())
                    .with_notes(vec![MigrationNote::at(
                        path,
                        "header read through the C++ units that include it",
                    )]),
            );
        }
        let (preprocessed, _) = preprocess(input, sink)?;
        let mut sema =
            read_unit(&path, &preprocessed).map_err(|error| frontend_error(input, error))?;
        let raised = raise(
            std::slice::from_mut(&mut sema),
            "main",
            "cxx-unit",
            &HashSet::new(),
            None,
        )
        .map_err(|error| frontend_error(input, error))?;
        let _ = &raised.tree;
        let mut notes: Vec<MigrationNote> = raised
            .notes
            .lines(None)
            .into_iter()
            .map(|message| MigrationNote::at(path.clone(), message))
            .collect();
        let left = raised.notes.len();
        if left > 0 {
            notes.push(MigrationNote::at(
                path.clone(),
                format!("{left} C++ lowering notes recorded for this unit"),
            ));
        }
        if !raised.kept {
            notes.push(MigrationNote::at(
                path.clone(),
                "classes were lowered as bytes at their Itanium offsets",
            ));
        }
        let mut unit = LoweredUnit::new(LanguageId::Cpp, input.path, raised.program)
            .with_mode(input.mode())
            .with_notes(notes)
            .with_exported(raised.exported);
        if !raised.entry.is_empty() {
            unit = unit.with_entry(raised.entry);
        }
        Ok(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::CxxFrontend;
    use crate::{FileContext, Frontend, FrontendInput, LanguageId, TranslateOptions};
    use std::path::Path;
    use uast_core::NullProgress;

    #[test]
    fn cpp_class_lowers_through_the_semantic_layer() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let source = "struct Point { int x; int y; };\nstatic int twice(int v) { return v * 2; }\nint main() { Point p; p.x = 3; p.y = 4; int sum = 0; for (int i = 0; i < p.y; i++) { sum += twice(p.x); } return sum; }\n";
        std::fs::write(root.join("main.cpp"), source).unwrap();
        let context = FileContext::whole_tree(root);
        let options = TranslateOptions::default();
        let input = FrontendInput::new(Path::new("main.cpp"), source, &context, &options);
        let unit = CxxFrontend.lower(&input, &NullProgress).unwrap();
        assert_eq!(unit.language, LanguageId::Cpp);
        assert!(unit.entry.is_some(), "a C++ program has an entry");
        assert!(unit.program.functions.iter().any(|f| f.name == "twice"));
        assert!(unit.program.types.iter().any(
            |t| matches!(t, uast_semantic::TypeDefinition::Record { name, .. } if name == "Point")
        ));
    }
}
