use crate::library::exceptions::Exceptions;
use crate::library::not_implemented::NotImplemented;
use crate::library::{Environment, builtins, format, frozen, members, modules};
use crate::{ModuleInfo, lower, parse};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use uast_eval::{ErrorKind, Host, Map, ModuleSource, Value};
use uast_semantic::{BinaryOp, UnaryOp};

/// The host that makes the evaluator run Python: its built-in functions,
/// the methods of its values, its exceptions, its standard library (written
/// natively), and modules found as files on `sys.path`.
pub struct PythonHost {
    pub(crate) environment: Box<dyn Environment>,
    pub(crate) exceptions: Rc<Exceptions>,
    pub(crate) builtins: Map,
    /// `sys.path`, shared with the `sys` module.
    pub(crate) path: Rc<RefCell<Vec<Value>>>,
    /// `sys.argv`.
    pub(crate) argv: Vec<String>,
    /// Modules by name, built natively when first imported.
    pub(crate) natives: HashMap<String, Value>,
    /// `os.environ` once `os` is imported: what programs it runs are given.
    pub(crate) environ: Option<Value>,
    /// Tuples whose elements also have names, as Python's named tuples
    /// (`sys.version_info`, `os.stat` results) do.
    pub(crate) named: NamedTuples,
}

impl PythonHost {
    /// A host on `environment`, whose script is `argv[0]`; modules are found
    /// in `path`, searched in order.
    pub fn new(
        environment: impl Environment + 'static,
        argv: Vec<String>,
        path: Vec<String>,
    ) -> Self {
        let exceptions = Rc::new(Exceptions::new());
        let builtins = builtins::builtins(&exceptions);
        Self {
            environment: Box::new(environment),
            exceptions,
            builtins,
            path: Rc::new(RefCell::new(path.into_iter().map(Value::str).collect())),
            argv,
            natives: HashMap::new(),
            environ: None,
            named: NamedTuples::default(),
        }
    }

    /// The file a module of this dotted name is in, on the search path,
    /// and whether it is a package's. A directory on the path with no
    /// `__init__.py` is a namespace package, found only when no module or
    /// package of that name is anywhere on the path: then the file is empty.
    fn find(&mut self, module: &str) -> Option<(String, bool)> {
        let relative = module.replace('.', "/");
        let directories: Vec<String> = self
            .path
            .borrow()
            .iter()
            .filter_map(|v| match v {
                Value::Str(s) => Some(s.to_string()),
                _ => None,
            })
            .collect();
        let mut namespace = false;
        for directory in directories {
            let base = if directory.is_empty() {
                relative.clone()
            } else {
                format!("{}/{relative}", directory.trim_end_matches('/'))
            };
            let package = format!("{base}/__init__.py");
            if self.environment.exists(&package) {
                return Some((package, true));
            }
            let file = format!("{base}.py");
            if self.environment.exists(&file) {
                return Some((file, false));
            }
            namespace |= self.environment.is_dir(&base);
        }
        namespace.then(|| (String::new(), true))
    }

    /// Lowers the Python file at `path` as the module `name`.
    pub fn load(
        &mut self,
        path: &str,
        name: &str,
        package: bool,
    ) -> Result<uast_semantic::Program, String> {
        let bytes = self
            .environment
            .read(path)
            .map_err(|e| format!("{path}: {e}"))?;
        let source = String::from_utf8_lossy(&bytes).into_owned();
        compile(&source, path, name, package)
    }
}

impl Host for PythonHost {
    fn global(&mut self, name: &str) -> Option<Value> {
        self.builtins.get_str(name)
    }

    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        if let Some(native) = self.natives.get(module) {
            return Ok(Some(ModuleSource::Value(native.clone())));
        }
        if let Some(native) = modules::native_module(self, module) {
            self.natives.insert(module.to_string(), native.clone());
            return Ok(Some(ModuleSource::Value(native)));
        }
        if let Some(source) = frozen::source(module) {
            let path = format!("<frozen {module}>");
            return compile(source, &path, module, false).map(|p| Some(ModuleSource::Program(p)));
        }
        match self.find(module) {
            Some((path, _)) if path.is_empty() => {
                compile("", "", module, true).map(|p| Some(ModuleSource::Program(p)))
            }
            Some((path, package)) => self
                .load(&path, module, package)
                .map(|p| Some(ModuleSource::Program(p))),
            None => Ok(None),
        }
    }

    fn member(&mut self, value: &Value, name: &str) -> Option<Value> {
        members::member(self, value, name)
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Option<Result<Value, (ErrorKind, String)>> {
        members::binary(op, left, right)
    }

    fn operator_method(&mut self, op: BinaryOp, reflected: bool) -> Option<&'static str> {
        members::operator_method(op, reflected)
    }

    fn unary_method(&mut self, op: UnaryOp) -> Option<&'static str> {
        match op {
            UnaryOp::Negate => Some("__neg__"),
            UnaryOp::BitNot => Some("__invert__"),
            _ => None,
        }
    }

    fn truth_method(&mut self) -> Option<&'static str> {
        Some("__bool__")
    }

    fn length_method(&mut self) -> Option<&'static str> {
        Some("__len__")
    }

    fn declined(&mut self, result: &Value) -> bool {
        result.opaque::<NotImplemented>().is_some()
    }

    fn iterate(&mut self, value: &Value) -> Option<Vec<Value>> {
        members::iterate(value)
    }

    fn display(&mut self, value: &Value) -> Option<String> {
        match value {
            Value::Float(f) => Some(format::float_repr(*f)),
            Value::Bool(b) => Some(if *b { "True".into() } else { "False".into() }),
            Value::None => Some("None".into()),
            _ => None,
        }
    }

    fn print(&mut self, line: &str) {
        self.environment.output(false, &format!("{line}\n"));
    }

    fn exception(&mut self, kind: ErrorKind, message: &str) -> Value {
        let class = self.exceptions.of(kind).clone();
        Exceptions::make(&class, vec![Value::str(message)])
    }

    fn matches(&mut self, value: &Value, class: &Value) -> bool {
        // `except` names a built-in type of a host value (rare), or the
        // value is not an exception object at all.
        let _ = (value, class);
        false
    }
}

/// Lowers Python `source`, read from `path`, as the module `name`.
pub fn compile(
    source: &str,
    path: &str,
    name: &str,
    package: bool,
) -> Result<uast_semantic::Program, String> {
    let tree = parse(source).map_err(|e| format!("{path}:{e}"))?;
    let package_name = if package {
        name.to_string()
    } else {
        name.rsplit_once('.')
            .map(|(p, _)| p.to_string())
            .unwrap_or_default()
    };
    let info = ModuleInfo {
        name: name.to_string(),
        file: path.to_string(),
        package: package_name,
    };
    lower(&tree, source, &info).map_err(|e| format!("{path}:{e}"))
}

/// The named members of a tuple, with their values.
type Members = Rc<[(&'static str, Value)]>;

/// Tuples with named members, found by the tuple itself: a tuple of the
/// same elements made elsewhere has none, as in Python, and slicing or
/// adding one gives a plain tuple.
#[derive(Default)]
pub(crate) struct NamedTuples {
    /// By the address of the tuple's elements, which stays the tuple's
    /// while it lives; the tuple itself is held weakly, so a named tuple
    /// lives no longer than it would otherwise.
    tuples: HashMap<usize, (Weak<[Value]>, Members)>,
    /// How many there were when those no longer alive were last let go.
    kept: usize,
}

impl NamedTuples {
    /// A tuple of `items`, the first of them named by `names` in order,
    /// with `extra` members that are not elements.
    pub(crate) fn make(
        &mut self,
        items: Vec<Value>,
        names: &[&'static str],
        extra: Vec<(&'static str, Value)>,
    ) -> Value {
        let tuple: Rc<[Value]> = items.into();
        let mut members: Vec<(&'static str, Value)> = names
            .iter()
            .zip(tuple.iter())
            .map(|(name, value)| (*name, value.clone()))
            .collect();
        members.extend(extra);
        members.push((
            "_fields",
            Value::tuple(names.iter().map(|n| Value::str(*n)).collect()),
        ));
        if self.tuples.len() >= 2 * self.kept.max(64) {
            self.tuples.retain(|_, (t, _)| t.strong_count() > 0);
            self.kept = self.tuples.len();
        }
        self.tuples
            .insert(address(&tuple), (Rc::downgrade(&tuple), members.into()));
        Value::Tuple(tuple)
    }

    /// The member `name` of `tuple`, when it is a named tuple with one.
    pub(crate) fn member(&self, tuple: &Rc<[Value]>, name: &str) -> Option<Value> {
        let (held, members) = self.tuples.get(&address(tuple))?;
        // The address may be another's, of a tuple since let go.
        let held = held.upgrade()?;
        if !Rc::ptr_eq(&held, tuple) {
            return None;
        }
        members
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    }
}

fn address(tuple: &Rc<[Value]>) -> usize {
    Rc::as_ptr(tuple).cast::<Value>() as usize
}
