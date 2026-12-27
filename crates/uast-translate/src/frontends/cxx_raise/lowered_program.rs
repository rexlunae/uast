use super::notes::Notes;
use super::unkept::Unkept;
use crate::frontends::cxx_raise::ENTRY;
use anyhow::{Result, bail};
use std::collections::HashSet;
use std::path::Path;
use uast_cxx::sema::Sema;
use uast_semantic::{MemberRole, Program, TypeDefinition};

/// A C++ program lowered into the semantic layer, with what was left as the
/// lowering wrote it.
pub(crate) struct LoweredProgram {
    pub program: Program,
    pub entry: Option<String>,
    pub exported: HashSet<String>,
    pub notes: Notes,
    pub kept: bool,
}

/// Lowers `units` entered at `entry`, keeping classes where one unit can and
/// falling back to every class as bytes.
pub(crate) fn lower_program(units: &mut [Sema], entry: &str) -> Result<LoweredProgram> {
    let mut notes = Notes::default();
    let kept = match units {
        [unit] => match uast_cxx::lower::lower_classes(unit, entry) {
            Ok(lowered) => Some(lowered),
            Err(error) => {
                notes.failed = true;
                notes.unkept = Some(format!(
                    "Lowered with its classes kept, the program stops: {error}. It is lowered \
                     with every class as bytes at its Itanium offsets instead, and no pointer \
                     is made a reference."
                ));
                None
            }
        },
        _ => {
            notes.unkept = Some(format!(
                "The program links {} translation units, and classes are kept only in a \
                 program of one (`uast_cxx::lower::lower_classes` lowers one unit): every \
                 class is bytes at its Itanium offsets, and no pointer is made a reference.",
                units.len()
            ));
            None
        }
    };
    if let Some(lowered) = kept {
        let mut program = lowered.program;
        let mut kept_notes = Notes {
            declined: lowered.declined,
            ..Notes::default()
        };
        if let [unit] = units {
            kept_notes.bytes = unkept_classes(unit, &program, &kept_notes.declined);
        }
        kept_notes.stayed = program.infer_references();
        kept_notes.destructors = destructors(&program);
        return Ok(LoweredProgram {
            program,
            entry: Some(lowered.entry),
            exported: HashSet::new(),
            notes: kept_notes,
            kept: true,
        });
    }
    let (program, entry, exported) = lower_bytes(units, entry)?;
    Ok(LoweredProgram {
        program,
        entry,
        exported,
        notes,
        kept: false,
    })
}

/// Lowers `units` with every class as bytes at its Itanium offsets, or as a
/// library when the program has no `main`.
pub(crate) fn lower_bytes(
    units: &mut [Sema],
    entry: &str,
) -> Result<(Program, Option<String>, HashSet<String>)> {
    match uast_cxx::lower::lower_units(units, entry) {
        Ok(lowered) => {
            let mut program = lowered.program;
            let entry = if lowered.entry == entry && entry == "main" {
                rename_entry(&mut program, ENTRY);
                Some(ENTRY.to_string())
            } else if lowered.entry.is_empty() {
                None
            } else {
                Some(lowered.entry)
            };
            let exported: HashSet<String> = lowered.exported.into_iter().collect();
            Ok((program, entry, exported))
        }
        Err(program_error) if entry == "main" => {
            let lowered = uast_cxx::lower::lower_library(units).map_err(|library_error| {
                anyhow::anyhow!(
                    "lower the C++ into the semantic layer: {program_error}; as a library: \
                     {library_error}"
                )
            })?;
            let exported: HashSet<String> = lowered.exported.into_iter().collect();
            Ok((lowered.program, None, exported))
        }
        Err(error) => Err(anyhow::anyhow!(
            "lower the C++ into the semantic layer: {error}"
        )),
    }
}

/// Each class `sema` defines that `program` holds as neither a record nor an
/// interface, and that `declined` does not name already.
fn unkept_classes(sema: &mut Sema, program: &Program, declined: &[String]) -> Vec<Unkept> {
    use uast_cxx::sema::EntityKind;
    let kept: HashSet<&str> = program
        .types
        .iter()
        .filter_map(|definition| match definition {
            TypeDefinition::Record { name, .. } | TypeDefinition::Interface { name, .. } => {
                Some(name.as_str())
            }
            _ => None,
        })
        .collect();
    let named: HashSet<&str> = declined
        .iter()
        .filter_map(|why| why.strip_prefix('`')?.split('`').next())
        .collect();
    let mut lines: Vec<Option<Vec<usize>>> = vec![None; sema.files.len()];
    let mut unkept = vec![];
    for index in 0..sema.entities.len() {
        let entity = &sema.entities[index];
        let EntityKind::Record(record) = &entity.kind else {
            continue;
        };
        if !record.defined || in_template(sema, index) {
            continue;
        }
        let mut facts = vec![];
        if record.kind == uast_cxx::syntax::RecordKind::Union {
            facts.push("it is a union");
        }
        if !record.bases.is_empty() {
            facts.push("it has a base class");
        }
        let mut bit_field = false;
        let mut is_virtual = false;
        for &child in &entity.children {
            match &sema.entity(child).kind {
                EntityKind::Field(field) => bit_field |= field.bit_width.is_some(),
                EntityKind::Function(function) => is_virtual |= function.is_virtual,
                _ => {}
            }
        }
        if bit_field {
            facts.push("it has a bit-field");
        }
        if is_virtual {
            facts.push("it has virtual functions");
        }
        let at = entity.at;
        let id = uast_cxx::sema::EntityId(index as u32);
        let ty = sema.type_of_entity(id);
        let spelling = sema.spelling(ty);
        let mut identifier: String = spelling
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if !identifier.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            identifier.insert(0, '_');
        }
        if kept.contains(identifier.as_str()) || named.contains(spelling.as_str()) {
            continue;
        }
        let at = at.and_then(|at| sema.tokens.get(at)).map(|token| {
            let file = token.file.0 as usize;
            let starts = lines[file].get_or_insert_with(|| {
                std::iter::once(0)
                    .chain(
                        sema.files[file]
                            .bytes
                            .iter()
                            .enumerate()
                            .filter(|(_, b)| **b == b'\n')
                            .map(|(i, _)| i + 1),
                    )
                    .collect()
            });
            let line = starts.partition_point(|&start| start <= token.at as usize);
            (sema.files[file].path.to_string(), line)
        });
        let why = if facts.is_empty() {
            "the lowering holds no record of it, since it is reached, if at all, only as a part \
             of a class left as bytes, or its fields do not lie as a record of them would"
                .to_string()
        } else {
            facts.join(", ")
        };
        unkept.push(Unkept {
            class: spelling,
            at,
            why,
        });
    }
    unkept
}

/// Whether the entity at `index`, or a scope it is in, is a template.
fn in_template(sema: &Sema, index: usize) -> bool {
    let mut current = Some(uast_cxx::sema::EntityId(index as u32));
    while let Some(id) = current {
        let entity = sema.entity(id);
        let template = match &entity.kind {
            uast_cxx::sema::EntityKind::Record(record) => record.parameters.is_some(),
            uast_cxx::sema::EntityKind::Function(function) => function.parameters.is_some(),
            _ => false,
        };
        if template {
            return true;
        }
        current = entity.parent;
    }
    false
}

/// The classes of `program` whose destructor is still a method it calls.
fn destructors(program: &Program) -> Vec<String> {
    program
        .members
        .iter()
        .filter(|member| member.role == MemberRole::Destructor)
        .map(|member| match program.definition(member.of) {
            Some(TypeDefinition::Record { name, .. }) => name.clone(),
            _ => member.function.clone(),
        })
        .collect()
}

/// The one function named `main`, under `name`.
fn rename_entry(program: &mut Program, name: &str) {
    for function in &mut program.functions {
        if function.name == "main" {
            function.name = name.to_string();
        }
    }
}

/// Reads one C++ translation unit from `text`, preprocessed from `path`.
pub(crate) fn read_unit(
    path: &str,
    preprocessed: &uast_preprocessor::Preprocessed,
) -> Result<Sema> {
    let unit = uast_cxx::parse(preprocessed);
    if let Some(error) = unit.errors.first() {
        bail!(
            "{path}: {} parse errors; the first is {error:?}",
            unit.errors.len()
        );
    }
    let _ = path;
    Ok(Sema::new(unit))
}

/// Whether `path` is a C++ source, by its name alone: `.cc`, `.cpp`,
/// `.cxx`, `.c++`, and the case-sensitive `.C` no other language claims.
pub(crate) fn is_cpp_path(path: &str) -> bool {
    let Some(name) = Path::new(path).file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    [".cc", ".cpp", ".cxx", ".c++"]
        .iter()
        .any(|ext| lower.ends_with(ext))
        || matches!(name.rsplit_once('.').map(|(_, ext)| ext), Some("C"))
}
