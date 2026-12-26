use super::lowered_program::{lower_bytes, lower_program};
use super::notes::Notes;
use anyhow::{Context, Result};
use std::collections::HashSet;
use uast_core::Tree;
use uast_cxx::sema::Sema;
use uast_semantic::Program;

/// A C++ program that was lowered and raised: its semantic program, the way
/// into it, the Rust crate tree it became, and what was left as it was.
pub(crate) struct Raised {
    /// The checked program the lowering produced.
    pub(crate) program: Program,
    /// The function the binary's `main` runs, as it is named here.
    pub(crate) entry: String,
    /// The functions the crate exports.
    pub(crate) exported: HashSet<String>,
    /// The raised crate tree.
    pub(crate) tree: Tree,
    /// What the lowering and the inference left as it was, each with why.
    pub(crate) notes: Notes,
    /// Whether the classes were kept.
    pub(crate) kept: bool,
}

/// Lowers `units` into a program entered at `entry`, then raises that
/// program to a Rust crate tree named `package`.
pub(crate) fn raise(
    units: &mut [Sema],
    entry: &str,
    package: &str,
    exported: &HashSet<String>,
    bytes_because: Option<&str>,
) -> Result<Raised> {
    if let Some(reason) = bytes_because {
        let notes = Notes {
            unkept: Some(reason.to_string()),
            failed: true,
            ..Notes::default()
        };
        let (program, entry_name, lowered_exported) = lower_bytes(units, entry)?;
        let mut exports = exported.clone();
        exports.extend(lowered_exported);
        let tree =
            uast_rustgen::compile_program(&program, &exports, entry_name.as_deref(), package)
                .with_context(|| {
                    format!(
                        "raise the C++ program as Rust, entered at `{}`",
                        entry_name.as_deref().unwrap_or(entry)
                    )
                })?;
        return Ok(Raised {
            program,
            entry: entry_name.unwrap_or_default(),
            exported: exports,
            tree,
            notes,
            kept: false,
        });
    }
    let lowered = lower_program(units, entry)?;
    if lowered.kept {
        match uast_rustgen::compile_program(
            &lowered.program,
            exported,
            lowered.entry.as_deref(),
            package,
        ) {
            Ok(tree) => {
                return Ok(Raised {
                    program: lowered.program,
                    entry: lowered.entry.clone().unwrap_or_default(),
                    exported: lowered.exported,
                    tree,
                    notes: lowered.notes,
                    kept: true,
                });
            }
            Err(error) => {
                let notes = Notes {
                    unkept: Some(format!(
                        "Lowered with its classes kept, the program is not raised as Rust: \
                         {error}. It is lowered with every class as bytes at its Itanium \
                         offsets instead, and no pointer is made a reference."
                    )),
                    failed: true,
                    ..Notes::default()
                };
                let (program, entry_name, lowered_exported) = lower_bytes(units, entry)?;
                let mut exports = exported.clone();
                exports.extend(lowered_exported);
                let tree = uast_rustgen::compile_program(
                    &program,
                    &exports,
                    entry_name.as_deref(),
                    package,
                )
                .with_context(|| {
                    format!(
                        "raise the C++ program as Rust, entered at `{}`",
                        entry_name.as_deref().unwrap_or(entry)
                    )
                })?;
                return Ok(Raised {
                    program,
                    entry: entry_name.unwrap_or_default(),
                    exported: exports,
                    tree,
                    notes,
                    kept: false,
                });
            }
        }
    }
    let tree = uast_rustgen::compile_program(
        &lowered.program,
        exported,
        lowered.entry.as_deref(),
        package,
    )
    .with_context(|| {
        format!(
            "raise the C++ program as Rust, entered at `{}`",
            lowered.entry.as_deref().unwrap_or(entry)
        )
    })?;
    Ok(Raised {
        program: lowered.program,
        entry: lowered.entry.clone().unwrap_or_default(),
        exported: lowered.exported,
        tree,
        notes: lowered.notes,
        kept: false,
    })
}
