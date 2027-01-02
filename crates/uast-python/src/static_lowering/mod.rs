//! Static lowering of Python's typed subset to checked Spec 0005/0007 IR.
//!
//! The dynamically typed constructs stay in `uast_python::lower`. Here only
//! what can be shown typed is lowered: annotated functions and classes,
//! scalars (`int` as unbounded mathematical integers, `float`, `bool`, `str`,
//! `None`), lists, dictionaries, sets and tuples, typed methods, local module
//! imports, and `try`/`except` through `TypedTry`/`TypedRaise`.

mod binding;
mod class;
mod imported;
mod lowerer;
mod names;
mod scope_entry;

use crate::source_tree::SourceTree;
use crate::{Error, ModuleInfo};
use lowerer::StaticLowerer;
use std::collections::HashSet;
use std::path::PathBuf;
use uast_core::{NodeId, Tree};
use uast_semantic::Program;

/// Lowers one parsed file to a checked static program when its constructs are
/// in the typed subset.
pub fn lower_static(tree: &Tree, source: &str, info: &ModuleInfo) -> Result<Program, Error> {
    Ok(lower_static_with_entry(tree, source, info, false)?.0)
}

/// [`lower_static`], treating the file as the program's entry point when
/// `force_entry` is set. Returns the program and, for a module lowered for
/// import, the name of its top-level initializer.
pub fn lower_static_with_entry(
    tree: &Tree,
    source: &str,
    info: &ModuleInfo,
    force_entry: bool,
) -> Result<(Program, Option<String>), Error> {
    let module = names::module_key(&info.file, &info.package, &info.name);
    let path = if info.file.is_empty() {
        PathBuf::new()
    } else {
        PathBuf::from(&info.file)
    };
    let is_entry = force_entry
        || matches!(info.name.as_str(), "main" | "__main__")
        || matches!(module.rsplit('.').next(), Some("main" | "__main__"))
        || (info.file.is_empty() && info.name.is_empty());
    let mut seen = HashSet::new();
    if !path.as_os_str().is_empty() {
        seen.insert(path.clone());
    }
    let lowerer = StaticLowerer::new(tree, source, info, module, is_entry, path);
    let (program, _exports, init) = lowerer.program(&mut seen)?;
    Ok((program, init))
}

/// The module names imported anywhere in `source`, in source spelling.
pub fn imported_module_names(tree: &Tree, source: &str) -> Vec<String> {
    fn collect(tree: &SourceTree<'_>, node: NodeId, names: &mut Vec<String>) {
        match tree.kind(node) {
            "import_statement" => {
                for item in tree.fields(node, "name") {
                    let name = if tree.kind(item) == "aliased_import" {
                        tree.field(item, "name")
                    } else {
                        Some(item)
                    };
                    if let Some(name) = name {
                        names.push(
                            tree.text(name)
                                .chars()
                                .filter(|character| !character.is_whitespace())
                                .collect(),
                        );
                    }
                }
                return;
            }
            "import_from_statement" => {
                if let Some(name) = tree.field(node, "module_name") {
                    names.push(
                        tree.text(name)
                            .chars()
                            .filter(|character| !character.is_whitespace())
                            .collect(),
                    );
                }
                return;
            }
            _ => {}
        }
        for child in tree.children(node) {
            collect(tree, child, names);
        }
    }
    let source_tree = SourceTree { tree, source };
    let module = tree.body().unwrap_or_else(|| tree.root());
    let mut names = vec![];
    collect(&source_tree, module, &mut names);
    names
}
