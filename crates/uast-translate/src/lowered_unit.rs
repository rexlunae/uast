use crate::{LanguageId, LoweringMode, MigrationNote};
use std::collections::HashSet;
use std::path::PathBuf;
use uast_semantic::Program;

/// One source unit a frontend lowered into the semantic program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredUnit {
    /// The language the unit was written in.
    pub language: LanguageId,
    /// The source file, relative to the source root.
    pub path: PathBuf,
    /// The lowered program.
    pub program: Program,
    /// The functions code outside the program may call.
    pub exported: HashSet<String>,
    /// The function a binary's `main` runs, when the unit defines the entry.
    pub entry: Option<String>,
    /// How the unit was lowered.
    pub mode: LoweringMode,
    /// What the frontend recorded for the migration notes.
    pub notes: Vec<MigrationNote>,
}

impl LoweredUnit {
    /// A statically lowered unit for `path` holding `program`.
    pub fn new(language: LanguageId, path: impl Into<PathBuf>, program: Program) -> Self {
        Self {
            language,
            path: path.into(),
            program,
            exported: HashSet::new(),
            entry: None,
            mode: LoweringMode::Static,
            notes: Vec::new(),
        }
    }

    /// This unit with `name` as its entry function.
    pub fn with_entry(mut self, name: impl Into<String>) -> Self {
        self.entry = Some(name.into());
        self
    }

    /// This unit with `exported` as the functions outside code may call.
    pub fn with_exported(mut self, exported: HashSet<String>) -> Self {
        self.exported = exported;
        self
    }

    /// This unit lowered in `mode`.
    pub fn with_mode(mut self, mode: LoweringMode) -> Self {
        self.mode = mode;
        self
    }

    /// This unit with `notes` added to its migration notes.
    pub fn with_notes(mut self, notes: Vec<MigrationNote>) -> Self {
        self.notes = notes;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::LoweredUnit;
    use crate::{LanguageId, LoweringMode, MigrationNote};
    use std::collections::HashSet;
    use uast_semantic::Program;

    #[test]
    fn builders_fill_the_unit_fields() {
        let exported = HashSet::from(["run".to_string()]);
        let unit = LoweredUnit::new(
            LanguageId::Other("synthetic".into()),
            "main.syn",
            Program::default(),
        )
        .with_entry("run")
        .with_exported(exported.clone())
        .with_mode(LoweringMode::Hybrid)
        .with_notes(vec![MigrationNote::new("note")]);
        assert_eq!(unit.path, std::path::PathBuf::from("main.syn"));
        assert_eq!(unit.entry.as_deref(), Some("run"));
        assert_eq!(unit.exported, exported);
        assert_eq!(unit.mode, LoweringMode::Hybrid);
        assert_eq!(unit.notes.len(), 1);
    }
}
