//! Where a cxx bridge's file is in its crate, and the functions a C++
//! program calls across such bridges, made from the crates.

use crate::library::RustHost;
use crate::library::loaded_crate::LoadedCrate;
use crate::{Dependency, Error, SourceFile};
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{Native, Value};
use uast_semantic::Program;
use uast_semantic::bridge::BridgeTarget;

/// Where a bridge's file is in its crate: the crate's root, the modules
/// from the root to the file, and the crates the crate depends on.
#[derive(Debug, Clone)]
pub struct BridgeCrate {
    pub root: SourceFile,
    pub module: Vec<String>,
    pub dependencies: Vec<Dependency>,
}

/// The functions `program` calls across cxx bridges into Rust
/// ([`BridgeTarget`]s, by the names it declares them under), each a host
/// function that calls the one its crate defines. `crate_of` gives the
/// crate a bridge's file is in; each crate is loaded once, with a host
/// `host` makes, when the first call into it runs. What the crate prints
/// goes where that host sends it: a host made with `passthrough` writes
/// it to the process's own standard output and error.
pub fn bridged_functions(
    program: &Program,
    crate_of: &mut dyn FnMut(&str) -> Option<BridgeCrate>,
    host: Rc<dyn Fn() -> RustHost>,
) -> Result<HashMap<String, Value>, Error> {
    // By the crate's root: bridges in two files of one crate call into
    // one loaded crate, whose statics they share.
    let mut crates: HashMap<String, Rc<LoadedCrate>> = HashMap::new();
    let mut out = HashMap::new();
    for declaration in &program.declarations {
        let Some(target) = BridgeTarget::from_symbol(&declaration.name) else {
            continue;
        };
        let Some(spec) = crate_of(&target.file) else {
            return Err(Error::new(format!(
                "{}: the program calls {} across a cxx bridge, and no crate holds the file",
                target.file,
                target.path.join("::")
            )));
        };
        let loaded = crates
            .entry(spec.root.path.clone())
            .or_insert_with(|| Rc::new(LoadedCrate::new(spec.clone(), host.clone())))
            .clone();
        let mut path = spec.module.clone();
        path.extend(target.path.iter().cloned());
        let name = declaration.name.clone();
        out.insert(
            name.clone(),
            Native::value(&name, move |_, a| loaded.call(&path, a.positional)),
        );
    }
    Ok(out)
}
