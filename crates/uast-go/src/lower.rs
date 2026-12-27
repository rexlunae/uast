use crate::package_index::{parse_cst, scan_package};
use crate::{Error, Lowerer};
use uast_core::Tree;
use uast_semantic::Program;

/// Lowers one Go file, parsing it into the lossless tree first and
/// checking the lowered program.
pub fn lower(tree: &Tree, source: &str) -> Result<Program, Error> {
    let _ = tree;
    let (program, _) = lower_in_package(source, &[source])?;
    if let Err(errors) = program.check() {
        let messages: Vec<String> = errors
            .into_iter()
            .map(|diagnostic| {
                let line = diagnostic.span.start;
                format!("at byte {line}: {}", diagnostic.message)
            })
            .collect();
        return Err(Error::new(format!(
            "Go program failed semantic checking: {}",
            messages.join("; ")
        )));
    }
    Ok(program)
}

/// Parses and lowers one Go source string.
pub fn lower_source(source: &str) -> Result<Program, Error> {
    let tree = crate::parse(source)?;
    lower(&tree, source)
}

/// Lowers one file of a package whose other files are in `package_sources`
/// (the current file included), returning the program and its entry when
/// the file declares `main`.
pub fn lower_in_package(
    source: &str,
    package_sources: &[&str],
) -> Result<(Program, Option<String>), Error> {
    let package = scan_package(package_sources)?;
    let cst = parse_cst(source)?;
    let root = cst.root_node();
    let lowerer = Lowerer::new(source, root, &package)?;
    lowerer.lower()
}
