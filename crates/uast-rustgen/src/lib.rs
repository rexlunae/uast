//! Compiles a UAST into Rust source, or fails with the reason it cannot.
//!
//! The input is a spine tree (spec 0001) whose root body is a code `Module`
//! written in the core code vocabulary of §5.2. The tree is lowered into the
//! checked scalar IR of `uast-semantic`; the program must pass
//! `Program::check` before any Rust is written. A node without an exact
//! translation — a class, an import, a `for` loop, a keyword argument, a
//! hole, an `Error` region, a dialect node, an unknown operator — is an
//! [`Error`], never an approximation.
//!
//! Token text is not stored in a tree (spec 0001 §5.4), so literal values are
//! read from the source text that the tree's spans index. For a tree parsed
//! from UAST notation, that is the notation text itself.

mod c;
mod c_options;
mod crate_lowering;
pub mod dynamic;
mod emitter;
mod error;
mod failure;
mod inference;
mod literal_text;
mod lowering;
mod runtime;
mod rust_crate;
mod rust_program;
mod signature_hints;
mod simd_backend;

pub use c::CConstant;
pub use c::SourceFile as CSource;
pub use c::SourceSet as CSourceSet;
pub use c_options::COptions;
pub use crate_lowering::ExceptionReport;
pub use crate_lowering::ExternalCrates;
pub use error::Error;
pub use rust_crate::{
    CargoFeature, Crate as RustCrate, CrateMerge, FileContent, Syntax as RustSyntax,
    Target as RustTarget, TargetArch, TargetOs, render as render_crate,
};
pub use rust_program::RustProgram;
pub use simd_backend::SimdBackend;
pub use uast_semantic::{TextEncoding, TextEncodings};

use emitter::Emitter;
use inference::Inference;
use lowering::Lowering;
use signature_hints::SignatureHints;
use uast_core::{Tree, Uast};

/// Compiles a `Uast` whose spans index `source`.
pub fn compile(uast: &Uast, source: &str) -> Result<RustProgram, Error> {
    match uast {
        Uast::Tree(tree) => compile_tree(tree, source),
        other => Err(Error::Input(format!(
            "expected a Tree envelope holding code, found {}",
            envelope_name(other)
        ))),
    }
}

/// Compiles a spine tree whose spans index `source`.
pub fn compile_tree(tree: &Tree, source: &str) -> Result<RustProgram, Error> {
    tree.check().map_err(|e| Error::Malformed(e.to_string()))?;
    if !tree.is_finished() {
        return Err(Error::Malformed(
            "the tree still has holes; only a finished tree can be compiled".into(),
        ));
    }
    let (mut program, hints) = Lowering::new(tree, source).program()?;
    Inference::run(&mut program, &hints)?;
    program.check().map_err(Error::Semantic)?;
    Emitter::emit(&program)
}

/// Compiles UAST notation (see `uast_chumsky::ChumskyParser`).
pub fn compile_notation(notation: &str) -> Result<RustProgram, Error> {
    let uast = uast_chumsky::ChumskyParser::parse(notation).map_err(Error::Input)?;
    compile(&uast, notation)
}

/// Compiles a serde-JSON `Uast` whose spans index `source`.
pub fn compile_json(json: &str, source: &str) -> Result<RustProgram, Error> {
    let uast: Uast = serde_json::from_str(json)
        .map_err(|e| Error::Input(format!("not a serialized Uast: {e}")))?;
    compile(&uast, source)
}

fn envelope_name(uast: &Uast) -> &'static str {
    match uast {
        Uast::Empty => "Empty",
        Uast::Document(_) => "Document",
        Uast::Archive(_) => "Archive",
        Uast::NaturalLanguage(_) => "NaturalLanguage",
        Uast::Stream(_) => "Stream",
        Uast::Tree(_) => "Tree",
        Uast::Spoken(_) => "Spoken",
    }
}

/// Compiles C translation units (syntax trees from the tree-sitter C grammar,
/// with their source) into a Rust crate held as a UAST: a `crate` node whose
/// `file` children hold Rust syntax trees, token text on their leaves.
///
/// The C trees are lowered to one checked `uast-semantic` program and that
/// program to the crate. A file with `main` makes a binary; otherwise a
/// library. Any construct without an exact translation is an
/// [`Error::Located`] naming the file, line and column.
pub fn compile_c(files: &[CSource<'_>], package: &str) -> Result<Tree, Error> {
    // The files are held already; the set only borrows them.
    let mut held: Vec<CSource<'_>> = files
        .iter()
        .map(|f| CSource {
            path: f.path,
            source: f.source,
            tree: f.tree,
            constants: f.constants,
        })
        .collect();
    compile_c_set(held.as_mut_slice(), package)
}

/// Like [`compile_c`], with the files handed over one at a time by a
/// [`CSourceSet`] that may parse each when it is asked for and drop it
/// after. Peak memory is then one syntax tree and the program being built,
/// not every syntax tree of the input.
pub fn compile_c_set<S: CSourceSet + ?Sized>(files: &mut S, package: &str) -> Result<Tree, Error> {
    compile_c_set_crate(files, package)?.tree()
}

/// [`compile_c_set`], with the crate given before it becomes a tree, so
/// that the crates of one program's translations for several platforms can
/// be merged into one with [`CrateMerge`].
pub fn compile_c_set_crate<S: CSourceSet + ?Sized>(
    files: &mut S,
    package: &str,
) -> Result<RustCrate, Error> {
    compile_c_set_crate_with(files, package, &COptions::default())
}

/// [`compile_c_set_crate`], compiled as `options` say.
pub fn compile_c_set_crate_with<S: CSourceSet + ?Sized>(
    files: &mut S,
    package: &str,
    options: &COptions,
) -> Result<RustCrate, Error> {
    compile_c_set_crate_encoded(files, package, options, &TextEncodings::default())
}

/// [`compile_c_set_crate_with`], with the program's text taken as `text`
/// says: UTF-8 (`&str`) unless it says bytes (`&CStr`), for the whole
/// program or for a function or one of its parameters by name. Text is
/// UTF-8 only where every text that reaches it is seen and well-formed.
pub fn compile_c_set_crate_encoded<S: CSourceSet + ?Sized>(
    files: &mut S,
    package: &str,
    options: &COptions,
    text: &TextEncodings,
) -> Result<RustCrate, Error> {
    let mut lowered = c::lower_with(files, options.externs_from_use, options.separate_units)?;
    lowered.program.claims.text = text.clone();
    // The pointers the program uses as references to one value become
    // references; the rest stay addresses.
    lowered.program.infer_references();
    let mut krate = crate_lowering::lower(
        &lowered.program,
        &crate_lowering::Shape {
            exported: &lowered.exported,
            entry: lowered.entry.as_deref(),
            simd: SimdBackend::default(),
            positions: Some(&lowered.positions),
            externals: None,
        },
        package,
    )?;
    krate
        .files
        .push(("MIGRATION.md".into(), FileContent::Text(c::NOTES.into())));
    Ok(krate)
}

/// Lowers a `uast-semantic` program from any frontend to a Rust crate tree.
/// The program is checked first. `entry` names the function a binary's
/// `main` runs (it returns a 32-bit int, the exit status); with no entry the
/// crate is a library exposing `exported`.
pub fn compile_program(
    program: &uast_semantic::Program,
    exported: &std::collections::HashSet<String>,
    entry: Option<&str>,
    package: &str,
) -> Result<Tree, Error> {
    compile_program_with(program, exported, entry, package, SimdBackend::default())
}

/// [`compile_program`], with vector operations carried out by `simd`.
pub fn compile_program_with(
    program: &uast_semantic::Program,
    exported: &std::collections::HashSet<String>,
    entry: Option<&str>,
    package: &str,
    simd: SimdBackend,
) -> Result<Tree, Error> {
    if let Err(errors) = program.check() {
        let messages: Vec<String> = errors.iter().map(|e| e.message.clone()).collect();
        return Err(Error::Lowering(messages.join("; ")));
    }
    crate_lowering::lower(
        program,
        &crate_lowering::Shape {
            exported,
            entry,
            simd,
            positions: None,
            externals: None,
        },
        package,
    )?
    .tree()
}

/// Lowers one member crate of a multi-crate workspace, referring to the items
/// of `externals` as `crate_name::item`.
///
/// Like [`compile_program`] the program is checked first; with `entry` set the
/// crate is a binary, otherwise a library exposing `exported`.
pub fn compile_program_crate(
    program: &uast_semantic::Program,
    exported: &std::collections::HashSet<String>,
    entry: Option<&str>,
    package: &str,
    externals: &ExternalCrates,
) -> Result<RustCrate, Error> {
    Ok(compile_program_crate_report(program, exported, entry, package, externals)?.0)
}

/// [`compile_program_crate`] that also reports the crate's implicit exception
/// payload types and nested foreign exceptions, so the workspace linker can
/// lower the other member crates with a matching description.
pub fn compile_program_crate_report(
    program: &uast_semantic::Program,
    exported: &std::collections::HashSet<String>,
    entry: Option<&str>,
    package: &str,
    externals: &ExternalCrates,
) -> Result<(RustCrate, ExceptionReport), Error> {
    if let Err(errors) = program.check() {
        let messages: Vec<String> = errors.iter().map(|e| e.message.clone()).collect();
        return Err(Error::Lowering(messages.join("; ")));
    }
    crate_lowering::lower_report(
        program,
        &crate_lowering::Shape {
            exported,
            entry,
            simd: SimdBackend::default(),
            positions: None,
            externals: Some(externals),
        },
        package,
    )
}

/// Compiles C translation units and renders the crate: (path, contents) for
/// each file. Each rendered Rust file is parsed again and must give back the
/// syntax tree it was rendered from.
pub fn compile_c_files(
    files: &[CSource<'_>],
    package: &str,
) -> Result<Vec<(String, String)>, Error> {
    render_crate(&compile_c(files, package)?)
}

/// Compiles C translation units handed over by a [`CSourceSet`] and renders
/// the crate, as [`compile_c_files`] does.
pub fn compile_c_set_files<S: CSourceSet + ?Sized>(
    files: &mut S,
    package: &str,
) -> Result<Vec<(String, String)>, Error> {
    render_crate(&compile_c_set(files, package)?)
}

/// The semantic program C translation units lower to, and the name their
/// `main` was given when they define one: what [`compile_c_set`] compiles
/// to Rust, and what an evaluator runs.
pub fn lower_c_set<S: CSourceSet + ?Sized>(
    files: &mut S,
) -> Result<(uast_semantic::Program, Option<String>), Error> {
    let mut lowered = c::lower(files)?;
    lowered.program.infer_references();
    Ok((lowered.program, lowered.entry))
}

/// [`lower_c_set`], lowered as `options` say.
pub fn lower_c_set_with<S: CSourceSet + ?Sized>(
    files: &mut S,
    options: &COptions,
) -> Result<(uast_semantic::Program, Option<String>), Error> {
    lower_c_set_encoded(files, options, &TextEncodings::default())
}

/// [`lower_c_set_with`], with the functions C gives external linkage as
/// well: what the crate it makes exports.
pub fn lower_c_set_with_exports<S: CSourceSet + ?Sized>(
    files: &mut S,
    options: &COptions,
) -> Result<
    (
        uast_semantic::Program,
        std::collections::HashSet<String>,
        Option<String>,
    ),
    Error,
> {
    lower_c_set_parts(files, options, &TextEncodings::default())
}

/// [`lower_c_set_with`], with the program's text taken as `text` says,
/// as [`compile_c_set_crate_encoded`] takes it.
pub fn lower_c_set_encoded<S: CSourceSet + ?Sized>(
    files: &mut S,
    options: &COptions,
    text: &TextEncodings,
) -> Result<(uast_semantic::Program, Option<String>), Error> {
    let (program, _exported, entry) = lower_c_set_parts(files, options, text)?;
    Ok((program, entry))
}

fn lower_c_set_parts<S: CSourceSet + ?Sized>(
    files: &mut S,
    options: &COptions,
    text: &TextEncodings,
) -> Result<
    (
        uast_semantic::Program,
        std::collections::HashSet<String>,
        Option<String>,
    ),
    Error,
> {
    let mut lowered = c::lower_with(files, options.externs_from_use, options.separate_units)?;
    lowered.program.claims.text = text.clone();
    lowered.program.infer_references();
    Ok((lowered.program, lowered.exported, lowered.entry))
}

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
