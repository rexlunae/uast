use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use uast_preprocessor::{Files, MacroDefined, Preprocessed, preprocess};

use super::{Cursor, CursorId, Diagnostic, Invocation, Location};
use crate::FileId;
use crate::sema::{EntityId, EntityKind, Sema};

/// A C++ translation unit read with its meaning, shown as libclang shows
/// one: cursors for its declarations and their parts, types, and
/// locations in the files read.
pub struct TranslationUnit {
    pub sema: Sema,
    /// The main file as named on the command line.
    pub spelling: String,
    /// Each file read, by [`FileId`]: its path and contents.
    pub(crate) files: Vec<(PathBuf, Rc<[u8]>)>,
    /// Where each line of a file begins, made when first asked for.
    lines: HashMap<FileId, Rc<[u32]>>,
    pub(crate) macros: Vec<MacroDefined>,
    /// Whether the unit's macro definitions are among its children, as
    /// libclang lists them with `PARSE_DETAILED_PROCESSING_RECORD`.
    pub detailed: bool,
    pub diagnostics: Vec<Diagnostic>,
    cursors: Vec<Cursor>,
    ids: HashMap<Cursor, CursorId>,
    /// Each declaration's references in its type's expressions, once found.
    pub(crate) references: HashMap<EntityId, Rc<[Cursor]>>,
    /// The declarations written in each container that are declared in
    /// another ([`Sema::lexical`]).
    pub(crate) written_in: HashMap<EntityId, Vec<EntityId>>,
}

impl TranslationUnit {
    /// Reads `source` as clang reads it for the command line `args`
    /// (`-I`, `-D`, `-std=` and so on), its files from `files`. A unit
    /// that cannot be preprocessed is an empty one with a fatal
    /// diagnostic, as libclang gives.
    pub fn parse(source: &Path, args: &[String], files: &mut dyn Files) -> TranslationUnit {
        let invocation = Invocation::new(args);
        let spelling = source.display().to_string();
        match preprocess(source, &invocation.config, files) {
            Ok(pp) => TranslationUnit::from_preprocessed(spelling, &pp),
            Err(e) => {
                let mut tu = TranslationUnit::from_unit(
                    spelling,
                    crate::Unit {
                        tokens: vec![],
                        declarations: vec![],
                        errors: vec![],
                        files: std::rc::Rc::from(Vec::new()),
                        main_file: None,
                        presumed_lines: std::rc::Rc::default(),
                    },
                    vec![],
                    vec![],
                );
                tu.diagnostics.push(Diagnostic {
                    severity: 4,
                    message: format!("{}:{}:{}: {}", e.path, e.line, e.column, e.message),
                    location: None,
                });
                tu
            }
        }
    }

    /// The unit a preprocessed one is.
    pub fn from_preprocessed(spelling: String, pp: &Preprocessed) -> TranslationUnit {
        let unit = crate::parse(pp);
        TranslationUnit::from_unit(spelling, unit, pp.files.clone(), pp.macros.clone())
    }

    fn from_unit(
        spelling: String,
        unit: crate::Unit,
        files: Vec<(PathBuf, Rc<[u8]>)>,
        macros: Vec<MacroDefined>,
    ) -> TranslationUnit {
        let errors: Vec<(usize, String)> = unit
            .errors
            .iter()
            .map(|e| (e.at, e.message.clone()))
            .collect();
        let mut tu = TranslationUnit {
            sema: Sema::new(unit),
            spelling,
            files,
            lines: HashMap::new(),
            macros,
            detailed: false,
            diagnostics: vec![],
            cursors: vec![],
            ids: HashMap::new(),
            references: HashMap::new(),
            written_in: HashMap::new(),
        };
        for (e, at) in tu.sema.lexical.clone() {
            tu.written_in.entry(at).or_default().push(e);
        }
        tu.name_unnamed();
        for (at, message) in errors {
            let location = tu.token_location(at);
            tu.diagnostics.push(Diagnostic {
                severity: 3,
                message,
                location,
            });
        }
        tu
    }

    /// Gives each unnamed class and enumeration the name clang prints
    /// for it.
    fn name_unnamed(&mut self) {
        let unnamed: Vec<EntityId> = (0..self.sema.entities.len())
            .map(|i| EntityId(i as u32))
            .filter(|e| {
                let entity = self.sema.entity(*e);
                entity.name.is_empty()
                    && matches!(
                        entity.kind,
                        EntityKind::Record(_) | EntityKind::Enumeration(_)
                    )
            })
            .collect();
        for e in unnamed {
            let name = self.spelling(Cursor::Entity(e));
            self.sema.unnamed.insert(e, Rc::from(name));
        }
    }

    /// The id of a cursor, the same each time it is asked for.
    pub fn id(&mut self, c: Cursor) -> CursorId {
        if let Some(id) = self.ids.get(&c) {
            return *id;
        }
        let id = CursorId(self.cursors.len() as u32);
        self.cursors.push(c);
        self.ids.insert(c, id);
        id
    }

    /// The cursor an id is of.
    pub fn cursor(&self, id: CursorId) -> Option<Cursor> {
        self.cursors.get(id.0 as usize).copied()
    }

    /// A file's path, as it was opened.
    pub fn file_name(&self, file: FileId) -> Option<&Path> {
        self.files.get(file.0 as usize).map(|(p, _)| p.as_path())
    }

    /// Where byte `offset` of `file` is. The command line (file 0) has no
    /// file.
    pub fn location(&mut self, file: FileId, offset: u32) -> Option<Location> {
        if file.0 == 0 {
            return Some(Location {
                file: None,
                line: 0,
                column: 0,
                offset: 0,
            });
        }
        let starts = match self.lines.get(&file) {
            Some(s) => s.clone(),
            None => {
                let bytes = &self.files.get(file.0 as usize)?.1;
                let mut starts = vec![0u32];
                starts.extend(
                    bytes
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| **b == b'\n')
                        .map(|(i, _)| i as u32 + 1),
                );
                let starts: Rc<[u32]> = Rc::from(starts);
                self.lines.insert(file, starts.clone());
                starts
            }
        };
        let line = starts.partition_point(|s| *s <= offset);
        let start = starts[line.saturating_sub(1)];
        Some(Location {
            file: Some(file),
            line: line as u32,
            column: offset - start + 1,
            offset,
        })
    }

    /// Where a token of the unit was written, or used for one a macro
    /// made.
    pub fn token_location(&mut self, at: usize) -> Option<Location> {
        let t = self.sema.tokens.get(at)?;
        let (file, offset) = (t.file, t.at);
        self.location(file, offset)
    }
}
