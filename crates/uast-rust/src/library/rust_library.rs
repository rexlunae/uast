//! A crate run as a library: its items made once, its functions called by
//! another language's program, as a cxx bridge's C++ calls the functions
//! Rust defines for it.

use crate::library::RustHost;
use crate::library::helpers::deref;
use crate::library::run::{lowered, panicked, shown, with_prelude};
use crate::library::values::Panic;
use crate::{Dependency, Error, SourceFile};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Native, Value};
use uast_semantic::Program;
use uast_semantic::bridge::BridgeTarget;

/// A crate whose items are made, ready for its functions to be called.
pub struct RustLibrary {
    interpreter: Interpreter,
    root: SourceFile,
    items: Value,
}

impl RustLibrary {
    /// The crate whose root is `root`, lowered with its dependencies and
    /// its items made (what `main` would find made, without `main` run).
    pub fn load(
        root: SourceFile,
        dependencies: &[Dependency],
        host: RustHost,
    ) -> Result<RustLibrary, Error> {
        let mut interpreter = with_prelude(host)?;
        let program = lowered(&mut interpreter, &root, dependencies)?;
        let items = interpreter.run(program).map_err(|e| {
            let shown = shown(&mut interpreter, &e.value);
            Error::new(format!("{}: making its items: {shown}", root.path))
        })?;
        Ok(RustLibrary {
            interpreter,
            root,
            items,
        })
    }

    /// Calls the function at `path` (the modules it is in from the crate's
    /// root, then its name) with `arguments`. A panic leaving it is a
    /// panic in a function that cannot unwind: the program's hook runs, or
    /// the standard error is told, and the call is an error.
    pub fn call(&mut self, path: &[String], arguments: Vec<Value>) -> Result<Value, Error> {
        let i = &mut self.interpreter;
        let mut function = self.items.clone();
        for segment in path {
            function = i.member(&function, segment).map_err(|_| {
                Error::new(format!(
                    "{}: no function {} in the crate",
                    self.root.path,
                    path.join("::")
                ))
            })?;
        }
        match i.call(&function, Arguments::new(arguments)) {
            Ok(value) => Ok(value),
            Err(e) => {
                let value = deref(&e.value);
                if let Some(p) = value.opaque::<Panic>() {
                    panicked(i, p, &e.trace, &self.root)?;
                    return Err(Error::new(format!(
                        "{}: {} panicked (`{}`), and a panic cannot unwind out of a function a cxx bridge calls: the program aborts",
                        self.root.path,
                        path.join("::"),
                        p.0
                    )));
                }
                let shown = shown(i, &e.value);
                Err(Error::new(format!(
                    "{}: {}: {shown}",
                    self.root.path,
                    path.join("::")
                )))
            }
        }
    }

    /// What the crate printed to its standard output and standard error
    /// since this was last asked, when its host keeps what it prints.
    pub fn take_printed(&mut self) -> (Vec<u8>, Vec<u8>) {
        let host = self
            .interpreter
            .host_as::<RustHost>()
            .expect("a Rust library runs with the Rust host");
        (
            std::mem::take(&mut host.stdout),
            std::mem::take(&mut host.stderr),
        )
    }
}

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
/// `host` makes, when the first call into it runs.
pub fn bridged_functions(
    program: &Program,
    crate_of: &mut dyn FnMut(&str) -> Option<BridgeCrate>,
    host: Rc<dyn Fn() -> RustHost>,
) -> Result<HashMap<String, Value>, Error> {
    let mut crates: HashMap<String, Rc<Loaded>> = HashMap::new();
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
            .entry(target.file.clone())
            .or_insert_with(|| {
                Rc::new(Loaded {
                    spec: spec.clone(),
                    host: host.clone(),
                    library: RefCell::new(None),
                })
            })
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

/// A bridge's crate, loaded when its first function is called.
struct Loaded {
    spec: BridgeCrate,
    host: Rc<dyn Fn() -> RustHost>,
    library: RefCell<Option<RustLibrary>>,
}

impl Loaded {
    fn call(&self, path: &[String], arguments: Vec<Value>) -> Result<Value, Exception> {
        let failed = |e: Error| Exception::raised(Value::str(&e.message));
        let Ok(mut library) = self.library.try_borrow_mut() else {
            return Err(failed(Error::new(format!(
                "{}: a call into the crate while another is under way",
                self.spec.root.path
            ))));
        };
        if library.is_none() {
            let made = RustLibrary::load(
                self.spec.root.clone(),
                &self.spec.dependencies,
                (self.host)(),
            )
            .map_err(failed)?;
            *library = Some(made);
        }
        let library = library.as_mut().expect("loaded above");
        library.call(path, arguments).map_err(failed)
    }
}
