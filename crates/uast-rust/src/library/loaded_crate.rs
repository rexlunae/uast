//! A bridge's crate, loaded the first time a function of it is called.

use crate::Error;
use crate::library::{BridgeCrate, RustHost, RustLibrary};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Exception, Value};

/// A bridge's crate, loaded when its first function is called.
pub(crate) struct LoadedCrate {
    spec: BridgeCrate,
    host: Rc<dyn Fn() -> RustHost>,
    library: RefCell<Option<RustLibrary>>,
}

impl LoadedCrate {
    pub(crate) fn new(spec: BridgeCrate, host: Rc<dyn Fn() -> RustHost>) -> LoadedCrate {
        LoadedCrate {
            spec,
            host,
            library: RefCell::new(None),
        }
    }

    pub(crate) fn call(&self, path: &[String], arguments: Vec<Value>) -> Result<Value, Exception> {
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
