//! Static lowering of Python's typed subset to checked Spec 0005/0007 IR.
//!
//! The dynamically typed constructs stay in `uast_python::lower`. Here only
//! what can be shown typed is lowered: annotated functions and classes,
//! scalars (`int` as unbounded mathematical integers, `float`, `bool`, `str`,
//! `None`), lists, dictionaries, sets and tuples, typed methods, local module
//! imports, and `try`/`except` through `TypedTry`/`TypedRaise`.

mod class;
mod imported;
mod lowerer;
mod names;

use crate::{Error, ModuleInfo};
use lowerer::StaticLowerer;
use std::collections::HashSet;
use std::path::PathBuf;
use uast_core::Tree;
use uast_semantic::Program;

/// Lowers one parsed file to a checked static program when its constructs are
/// in the typed subset.
pub fn lower_static(tree: &Tree, source: &str, info: &ModuleInfo) -> Result<Program, Error> {
    let module = names::module_key(&info.file, &info.package, &info.name);
    let path = if info.file.is_empty() {
        PathBuf::new()
    } else {
        PathBuf::from(&info.file)
    };
    let is_entry = matches!(info.name.as_str(), "main" | "__main__")
        || matches!(module.rsplit('.').next(), Some("main" | "__main__"))
        || (info.file.is_empty() && info.name.is_empty());
    let mut seen = HashSet::new();
    if !path.as_os_str().is_empty() {
        seen.insert(path.clone());
    }
    let lowerer = StaticLowerer::new(tree, source, info, module, is_entry, path);
    let (program, _exports, _init) = lowerer.program(&mut seen)?;
    Ok(program)
}
