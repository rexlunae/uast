//! A crate run as a library: its items made once, its functions called by
//! another language's program, as a cxx bridge's C++ calls the functions
//! Rust defines for it.

use crate::library::RustHost;
use crate::library::helpers::deref;
use crate::library::run::{lowered, panicked, shown, with_prelude};
use crate::library::values::Panic;
use crate::{Dependency, Error, SourceFile};
use uast_eval::{Arguments, Interpreter, Value};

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
