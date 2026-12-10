use crate::library::builtin_type::BuiltinType;
use crate::library::exception_family::ExceptionFamily;
use crate::library::exceptions::Exceptions;
use crate::library::found::Found;
use crate::library::hidden_member::HiddenMember;
use crate::library::kind::Kind;
use crate::library::named_tuples::NamedTuples;
use crate::library::not_implemented::NotImplemented;
use crate::library::own_classes::OwnClasses;
use crate::library::path_module::{join, normpath};
use crate::library::plain_class::PlainClass;
use crate::library::standard_finder::StandardFinder;
use crate::library::zip_archive::ZipArchive;
use crate::library::{
    CompiledModules, Environment, EvaluatedModule, builtins, format, frozen, in_place, members,
    modules,
};
use crate::{ModuleInfo, lower, parse};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use uast_eval::{ErrorKind, Host, Map, ModuleSource, Protocol, Value};
use uast_semantic::{BinaryOp, UnaryOp};

/// The host that makes the evaluator run Python: its built-in functions,
/// the methods of its values, its exceptions, its standard library (written
/// natively), and modules found as files on `sys.path`.
pub struct PythonHost {
    pub(crate) ffi_allocations: crate::library::ffi_allocations::FfiAllocations,
    pub(crate) ffi_finalizers: crate::library::ffi_finalizers::FfiFinalizers,
    pub(crate) environment: Box<dyn Environment>,
    /// Which files the program has written, for the handles open on them.
    pub(crate) changes: crate::library::file_changes::FileChanges,
    pub(crate) exceptions: Rc<Exceptions>,
    pub(crate) builtins: Map,
    /// `sys.path`, shared with the `sys` module.
    pub(crate) path: Rc<RefCell<Vec<Value>>>,
    /// `sys.modules`: every module bound so far, by name.
    pub(crate) modules: Rc<RefCell<Map>>,
    /// `sys.meta_path` as it starts, shared with the `sys` module (what
    /// the program has there now is read from that module): the finders asked
    /// for a module, in order. It starts as [`standard_finders`], which
    /// stand for the host's own search ([`Host::import`]); a program adds
    /// its own before or after them.
    ///
    /// [`standard_finders`]: Self::standard_finders
    pub(crate) meta_path: Rc<RefCell<Vec<Value>>>,
    /// CPython's own finders, as classes of their names:
    /// `BuiltinImporter`, `FrozenImporter` and `PathFinder`.
    pub(crate) standard_finders: Vec<Rc<uast_eval::Class>>,
    /// `sys.argv`.
    pub(crate) argv: Vec<String>,
    /// Modules by name, built natively when first imported.
    pub(crate) natives: HashMap<String, Value>,
    /// `os.environ` once `os` is imported: what programs it runs are given.
    pub(crate) environ: Option<Value>,
    /// Tuples whose elements also have names, as Python's named tuples
    /// (`sys.version_info`, `os.stat` results) do.
    pub(crate) named: NamedTuples,
    /// The classes Python's own types are as bases, made when first
    /// derived from.
    pub(crate) type_classes: HashMap<BuiltinType, Value>,
    /// The classes of the host's own that stand for Python's types that
    /// are no class here, made when first asked for.
    pub(crate) plain_classes: HashMap<PlainClass, Value>,
    /// The types of the values that have no class here (a function, a
    /// generator, `None`). A value's type is the one here, whatever a
    /// program has bound the `types` module's name for it to.
    pub(crate) kinds: HashMap<Kind, Value>,
    /// Python's own `object` and `type`, whatever a program has given
    /// those names to.
    pub(crate) own_classes: OwnClasses,
    /// The members read through Python's types (`dict.__repr__`), made
    /// once each so that reading one again gives the same function.
    pub(crate) type_members: HashMap<(String, String), Value>,
    /// Where each line of a source file starts, by file, for line numbers.
    pub(crate) lines: HashMap<String, Rc<Vec<u64>>>,
    /// Zip archives modules are imported from, by path.
    pub(crate) archives: HashMap<String, Rc<ZipArchive>>,
    /// Each namespace package found under a module the program made, by
    /// name: that parent's name and its `__path__` when the namespace's
    /// folders were last found, so that they are found again when it
    /// changes, as CPython's are; and the `__path__` list it was given,
    /// which only is found again, not one the program put in its place.
    pub(crate) namespaces: HashMap<String, (String, Vec<String>, Value)>,
    /// The modules compiled ahead of the run.
    pub(crate) compiled: CompiledModules,
    /// The files read and evaluated as modules, because nothing was
    /// compiled for them or they have changed since, in the order they
    /// were loaded.
    pub(crate) evaluated: Vec<EvaluatedModule>,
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
        let own_classes = OwnClasses::of(&builtins);
        let standard_finders: Vec<Rc<uast_eval::Class>> = StandardFinder::ALL
            .into_iter()
            .map(|finder| {
                Rc::new(uast_eval::Class {
                    name: finder.class_name().into(),
                    bases: vec![],
                    members: RefCell::new(Map::new()),
                    constructor: "__init__".into(),
                    resolution: Default::default(),
                })
            })
            .collect();
        let meta_path = standard_finders.iter().cloned().map(Value::Class).collect();
        Self {
            meta_path: Rc::new(RefCell::new(meta_path)),
            standard_finders,
            ffi_allocations: Default::default(),
            ffi_finalizers: Default::default(),
            environment: Box::new(environment),
            changes: Default::default(),
            exceptions,
            builtins,
            path: Rc::new(RefCell::new(path.into_iter().map(Value::str).collect())),
            // `sys.modules`, a dict: its keys are data, not attributes.
            modules: Rc::new(RefCell::new(Map::data())),
            argv,
            natives: HashMap::new(),
            environ: None,
            named: NamedTuples::default(),
            type_classes: HashMap::new(),
            plain_classes: HashMap::new(),
            kinds: crate::library::small_modules::kinds(),
            own_classes,
            type_members: HashMap::new(),
            lines: HashMap::new(),
            archives: HashMap::new(),
            namespaces: HashMap::new(),
            compiled: CompiledModules::default(),
            evaluated: vec![],
        }
    }

    /// The module `module` found where its package's `__path__` says, when
    /// the package was made by the program (not found on `sys.path`):
    /// in a directory, or in a zip archive.
    fn in_package(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        let Some((parent, leaf)) = module.rsplit_once('.') else {
            return Ok(None);
        };
        self.refresh_namespace(parent);
        let Some(places) = self.search_path(parent) else {
            return Ok(None);
        };
        // Folders of that name with no `__init__.py`, which make it a
        // namespace package when nothing else is found (PEP 420).
        let mut folders = vec![];
        for place in places {
            if self.environment.is_dir(&place) {
                let base = format!("{}/{leaf}", place.trim_end_matches('/'));
                for (path, package) in [
                    (format!("{base}/__init__.py"), true),
                    (format!("{base}.py"), false),
                ] {
                    if self.environment.exists(&path) {
                        return self.module_source(&path, module, package).map(Some);
                    }
                }
                if self.environment.is_dir(&base) {
                    folders.push(base);
                }
                continue;
            }
            let Some((archive, file, inside)) = self.archive_at(&place) else {
                continue;
            };
            for (member, package) in [
                (format!("{inside}{leaf}/__init__.py"), true),
                (format!("{inside}{leaf}.py"), false),
            ] {
                if !archive.has(&member) {
                    continue;
                }
                let path = format!("{file}/{member}");
                let Some(bytes) = archive.contents(&member) else {
                    return Err(format!("cannot read {path}"));
                };
                let source = String::from_utf8_lossy(&bytes);
                return compile(&source, &path, module, package)
                    .map(|p| Some(ModuleSource::Program(p)));
            }
            // A folder in an archive counts where it has its own entry, as
            // CPython's zipimport finds them.
            if archive.has(&format!("{inside}{leaf}/")) {
                folders.push(format!("{file}/{inside}{leaf}"));
            }
        }
        if folders.is_empty() {
            return Ok(None);
        }
        let snapshot = self.search_path(parent).unwrap_or_default();
        let package = namespace_package(module, folders);
        let list = match &package {
            Value::Map(m) => m.borrow().get_str("__path__").unwrap_or(Value::None),
            _ => Value::None,
        };
        let package = self.module_of_map(package);
        self.namespaces
            .insert(module.to_string(), (parent.to_string(), snapshot, list));
        Ok(Some(ModuleSource::Value(package)))
    }

    /// The `__path__` of the module `name`, as text, when it is bound and
    /// has one.
    fn search_path(&self, name: &str) -> Option<Vec<String>> {
        let package = self.modules.borrow().get_str(name)?;
        let search = crate::library::builtins::module_holds(&package, "__path__");
        match search {
            Some(Value::List(l)) => Some(
                l.borrow()
                    .iter()
                    .filter_map(|v| match v {
                        Value::Str(s) => Some(s.to_string()),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        }
    }

    /// Finds the folders of the namespace package `name` again when its
    /// parent's `__path__` has changed since they were found, as CPython's
    /// namespace paths do: when its name there is still only folders, and
    /// its `__path__` is still the list it was given. A module of that
    /// name found there now, or no folders, leaves it as it was.
    fn refresh_namespace(&mut self, name: &str) {
        let Some((parent, before, list)) = self.namespaces.get(name).cloned() else {
            return;
        };
        let Some(now) = self.search_path(&parent) else {
            return;
        };
        if now == before {
            return;
        }
        let package = self.modules.borrow().get_str(name);
        let search = package
            .as_ref()
            .and_then(|package| crate::library::builtins::module_holds(package, "__path__"));
        // Another list in its place: the parent's change is still to be
        // seen when the list it was given is put back.
        let Some(Value::List(current)) = search.filter(|s| s.same(&list)) else {
            return;
        };
        self.namespaces
            .insert(name.to_string(), (parent, now.clone(), list.clone()));
        let leaf = name.rsplit_once('.').map_or(name, |(_, leaf)| leaf);
        let mut folders = vec![];
        for place in &now {
            if self.environment.is_dir(place) {
                let base = format!("{}/{leaf}", place.trim_end_matches('/'));
                if self.environment.exists(&format!("{base}/__init__.py"))
                    || self.environment.exists(&format!("{base}.py"))
                {
                    return;
                }
                if self.environment.is_dir(&base) {
                    folders.push(Value::str(&base));
                }
            } else if let Some((archive, file, inside)) = self.archive_at(place) {
                if archive.has(&format!("{inside}{leaf}/__init__.py"))
                    || archive.has(&format!("{inside}{leaf}.py"))
                {
                    return;
                }
                if archive.has(&format!("{inside}{leaf}/")) {
                    folders.push(Value::str(format!("{file}/{inside}{leaf}")));
                }
            }
        }
        if !folders.is_empty() {
            *current.borrow_mut() = folders;
        }
    }

    /// The zip archive `place` is in, its file, and the folder inside it
    /// (ending in `/`, or empty for its top) that `place` names: `a.zip`
    /// or `a.zip/pkg/sub`.
    fn archive_at(&mut self, place: &str) -> Option<(Rc<ZipArchive>, String, String)> {
        let place = place.trim_end_matches('/');
        if let Some(archive) = self.archive(place) {
            return Some((archive, place.to_string(), String::new()));
        }
        let mut end = place.len();
        while let Some(slash) = place[..end].rfind('/') {
            let file = &place[..slash];
            if let Some(archive) = self.archive(file) {
                return Some((
                    archive,
                    file.to_string(),
                    format!("{}/", &place[slash + 1..]),
                ));
            }
            end = slash;
        }
        None
    }

    /// The zip archive at `path`, read the first time it is asked for.
    fn archive(&mut self, path: &str) -> Option<Rc<ZipArchive>> {
        if let Some(archive) = self.archives.get(path) {
            return Some(archive.clone());
        }
        if !self.environment.exists(path) {
            return None;
        }
        let archive = Rc::new(ZipArchive::read(self.environment.read(path).ok()?)?);
        self.archives.insert(path.to_string(), archive.clone());
        Some(archive)
    }

    /// The finder at place `at` of `sys.meta_path` as the program has it
    /// now: the list it started with, changed in place, or whatever list
    /// or tuple the program bound to the name since.
    fn finder_at(&self, at: usize) -> Option<Value> {
        let bound = match self.natives.get("sys") {
            Some(sys) => crate::library::builtins::module_holds(sys, "meta_path")?,
            None => Value::List(self.meta_path.clone()),
        };
        match bound {
            Value::List(finders) => finders.borrow().get(at).cloned(),
            Value::Tuple(finders) => finders.get(at).cloned(),
            _ => None,
        }
    }

    /// The type values of `kind` have.
    pub(crate) fn kind(&self, kind: Kind) -> Option<Value> {
        self.kinds.get(&kind).cloned()
    }

    /// The module whose namespace is `map`, a module the host made as a
    /// map: an object of `types.ModuleType` over it.
    fn module_of_map(&mut self, map: Value) -> Value {
        match map {
            Value::Map(map) => {
                map.borrow_mut().make_namespace();
                crate::library::builtins::module_object(self, map)
            }
            other => other,
        }
    }

    /// The native module `module`, built the first time it is asked for.
    pub(crate) fn native(&mut self, module: &str) -> Option<Value> {
        if let Some(native) = self.natives.get(module) {
            return Some(native.clone());
        }
        let native = modules::native_module(self, module)?;
        let native = self.module_of_map(native);
        self.natives.insert(module.to_string(), native.clone());
        Some(native)
    }

    /// The file a module of this dotted name is in, on the search path,
    /// and whether it is a package's. A directory on the path with no
    /// `__init__.py` is a namespace package, found only when no module or
    /// package of that name is anywhere on the path: then the file is empty.
    /// The line (from 1) of the byte `offset` in the source file `path`,
    /// or 1 when it cannot be read.
    pub(crate) fn line_of(&mut self, path: &str, offset: u64) -> usize {
        if !self.lines.contains_key(path) {
            let mut starts = vec![0];
            // A frozen module's source is the library's; a module from an
            // archive is read from it.
            let frozen = path
                .strip_prefix("<frozen ")
                .and_then(|p| p.strip_suffix('>'))
                .and_then(frozen::source)
                .map(|s| s.as_bytes().to_vec());
            let bytes = match frozen {
                Some(bytes) => Some(bytes),
                None if self.environment.exists(path) => self.environment.read(path).ok(),
                None => path.rsplit_once('/').and_then(|(folder, name)| {
                    let (archive, _, inside) = self.archive_at(folder)?;
                    archive.contents(&format!("{inside}{name}"))
                }),
            };
            if let Some(bytes) = bytes {
                for (at, b) in bytes.iter().enumerate() {
                    if *b == b'\n' {
                        starts.push(at as u64 + 1);
                    }
                }
            }
            self.lines.insert(path.to_string(), Rc::new(starts));
        }
        let starts = &self.lines[path];
        starts.partition_point(|&s| s <= offset).max(1)
    }

    fn find(&mut self, module: &str) -> Option<Found> {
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
        let mut folders = vec![];
        for directory in directories {
            let base = if directory.is_empty() {
                relative.clone()
            } else {
                format!("{}/{relative}", directory.trim_end_matches('/'))
            };
            let package = format!("{base}/__init__.py");
            if self.environment.exists(&package) {
                return Some(Found::File(package, true));
            }
            let file = format!("{base}.py");
            if self.environment.exists(&file) {
                return Some(Found::File(file, false));
            }
            if self.environment.is_dir(&base) {
                folders.push(base);
            }
        }
        (!folders.is_empty()).then_some(Found::Namespace(folders))
    }

    /// What runs for the Python file at `path` loaded as the module
    /// `name`: what was compiled for it ahead of the run, when the file
    /// still holds what that was compiled from, or the file itself, read
    /// and lowered.
    pub fn module_source(
        &mut self,
        path: &str,
        name: &str,
        package: bool,
    ) -> Result<ModuleSource, String> {
        // The file is read either way: what was compiled stands in for it
        // only while it holds what that was compiled from.
        let bytes = self
            .environment
            .read(path)
            .map_err(|e| format!("{path}: {e}"))?;
        if let Some(code) = self.compiled.code(path, name, &bytes) {
            return Ok(ModuleSource::Compiled(code));
        }
        let source = String::from_utf8_lossy(&bytes).into_owned();
        let program = compile(&source, path, name, package)?;
        let file = if path.starts_with('/') {
            normpath(path)
        } else {
            normpath(&join(&[self.environment.current_dir(), path.to_string()]))
        };
        self.evaluated.push(EvaluatedModule {
            path: path.to_string(),
            name: name.to_string(),
            package,
            file,
        });
        Ok(ModuleSource::Program(program))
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
    /// The host's own values hold cycles the collector does not see: `sys`
    /// is in `sys.modules`, which `sys` holds, and a module's functions
    /// hold the module. They are broken when the program is discarded. A
    /// map borrowed elsewhere at that point is left as it is.
    fn discard(&mut self) {
        fn empty(value: &Value) {
            let map = match value {
                Value::Map(map) => Some(map.clone()),
                module => module.module_namespace(),
            };
            if let Some(map) = map
                && let Ok(mut map) = map.try_borrow_mut()
            {
                map.clear();
            }
        }
        let modules = match self.modules.try_borrow_mut() {
            Ok(mut modules) => std::mem::take(&mut *modules),
            Err(_) => Map::new(),
        };
        for module in modules.values() {
            empty(&module);
        }
        for module in std::mem::take(&mut self.natives).into_values() {
            empty(&module);
        }
        for class in std::mem::take(&mut self.type_classes).into_values() {
            empty(&class);
        }
        for class in std::mem::take(&mut self.plain_classes).into_values() {
            empty(&class);
        }
        self.kinds.clear();
        self.type_members.clear();
        if let Ok(mut path) = self.path.try_borrow_mut() {
            path.clear();
        }
        self.environ = None;
        self.builtins.clear();
    }

    fn global(&mut self, name: &str) -> Option<Value> {
        self.builtins.get_str(name)
    }

    fn class_call(&mut self, class: &Rc<uast_eval::Class>) -> Option<Value> {
        // A metaclass's own __call__ makes the class's objects (Mako's
        // _TagMeta picks the Tag subclass by the keyword it is given).
        let Some(Value::Class(meta)) = class.member(HiddenMember::Metaclass.key()) else {
            return None;
        };
        match meta.member("__call__") {
            Some(call @ Value::Function(_)) => Some(call),
            _ => None,
        }
    }

    /// A class that a call of its metaclass made (`Meta(name, bases,
    /// namespace)`) is an instance of the metaclass, whose `__init__`
    /// runs on it: its own metaclass's, when that derives from the one
    /// called.
    fn made_by(
        &mut self,
        made: &Value,
        class: &Rc<uast_eval::Class>,
    ) -> Option<Rc<uast_eval::Class>> {
        let Value::Class(made) = made else {
            return None;
        };
        match made.member(HiddenMember::Metaclass.key()) {
            Some(Value::Class(own)) if own.derives(class) => Some(own),
            _ => None,
        }
    }

    fn constructed(&mut self, value: &Value) {
        let Value::Object(object) = value else {
            return;
        };
        let fields = object.fields.borrow();
        let is_cdata = fields.get_str("_mem").is_some_and(|v| {
            v.opaque::<crate::library::ffi_memory::FfiMemory>()
                .is_some()
        });
        let is_wrapper = fields.get_str("_as_parameter_").is_some_and(|v| match v {
            Value::Object(o) => o.fields.borrow().get_str("_mem").is_some_and(|v| {
                v.opaque::<crate::library::ffi_memory::FfiMemory>()
                    .is_some()
            }),
            _ => false,
        });
        if is_cdata || is_wrapper {
            self.ffi_finalizers.register(value);
        }
    }

    fn global_module(&mut self, name: &str) -> Option<String> {
        frozen::defines(name).map(str::to_string)
    }

    fn bind_global(&mut self, name: &str, value: Value) {
        self.builtins.insert_str(name, value);
    }

    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        // What the program put in `sys.modules` itself.
        if let Some(bound) = self.modules.borrow().get_str(module) {
            return Ok(Some(ModuleSource::Value(bound)));
        }
        if let Some(native) = self.native(module) {
            return Ok(Some(ModuleSource::Value(native)));
        }
        if let Some(found) = self.in_package(module)? {
            return Ok(Some(found));
        }
        if let Some(source) = frozen::source(module) {
            let path = format!("<frozen {module}>");
            return compile(source, &path, module, frozen::is_package(module))
                .map(|p| Some(ModuleSource::Program(p)));
        }
        match self.find(module) {
            Some(Found::Namespace(folders)) => {
                let package = namespace_package(module, folders);
                Ok(Some(ModuleSource::Value(self.module_of_map(package))))
            }
            Some(Found::File(path, package)) => {
                self.module_source(&path, module, package).map(Some)
            }
            None => Ok(None),
        }
    }

    fn member(&mut self, value: &Value, name: &str) -> Option<Value> {
        members::member(self, value, name)
    }

    fn set_member(&mut self, value: &Value, name: &str, new: &Value) -> Option<Result<(), String>> {
        let subparsers = value.opaque::<crate::library::py_subparsers::PySubparsers>()?;
        crate::library::argparse_module::set_subparsers_member(subparsers, name, new)
    }

    fn member_receiver(&mut self, value: &Value, name: &str) -> Option<Value> {
        // What a class's metaclass defines is read from the class as a
        // class's member is from its object: a property there runs with
        // the class.
        if let Value::Class(class) = value {
            return class
                .member(HiddenMember::Metaclass.key())
                .map(|_| value.clone());
        }
        // A property of a named tuple's type runs with the tuple; one the
        // tuple holds as an element is only a value.
        if let Value::Tuple(tuple) = value {
            return self.named.of_type(tuple, name).then(|| value.clone());
        }
        let proxy = value.opaque::<crate::library::super_proxy::SuperProxy>()?;
        matches!(proxy.object, Value::Object(_)).then(|| proxy.object.clone())
    }

    /// The search for a module walks `sys.meta_path` as it is now. At
    /// one of CPython's own three finders the host looks itself, when
    /// the module is one that finder has in CPython
    /// ([`StandardFinder::of`]); at a finder of the program's, that
    /// finder is asked. So a finder is asked exactly where CPython asks
    /// it, and with none of CPython's in the list the host does not look.
    /// A module in `sys.modules` is not searched for at all, at whatever
    /// place it got there (asking a finder can import it), and a module
    /// of the interpreter's own ([`runtime_own`]) is no finder's.
    ///
    /// [`runtime_own`]: crate::library::runtime_own::runtime_own
    fn search_step(&mut self, name: &str, at: usize) -> Option<uast_eval::SearchStep> {
        const ASKING: &str = "_import_finders";
        if crate::library::runtime_own::runtime_own(name) {
            return (at == 0).then_some(uast_eval::SearchStep::Own);
        }
        if self.modules.borrow().get_str(name).is_some() {
            return Some(uast_eval::SearchStep::Host);
        }
        let finder = self.finder_at(at)?;
        let standard = match &finder {
            Value::Class(class) => self
                .standard_finders
                .iter()
                .position(|s| Rc::ptr_eq(s, class))
                .map(|at| StandardFinder::ALL[at]),
            _ => None,
        };
        Some(match standard {
            Some(finder) if finder == StandardFinder::of(name) => uast_eval::SearchStep::Host,
            Some(_) => uast_eval::SearchStep::Nothing,
            None => uast_eval::SearchStep::Program(uast_eval::ModuleFinder {
                module: ASKING.into(),
                function: "find_with".into(),
                finder,
            }),
        })
    }

    /// A module's own `__getattr__`, asked for what it does not hold
    /// (PEP 562), as CPython's `module.__getattribute__` asks it.
    fn own_protocol(&mut self, value: &Value, protocol: Protocol) -> Option<Value> {
        let Value::Object(object) = value else {
            return None;
        };
        if protocol != Protocol::MissingMember {
            return None;
        }
        let own = object.fields.borrow().get_str("__getattr__")?;
        match crate::library::builtins::plain_class_of(
            self,
            crate::library::plain_class::PlainClass::Module,
        ) {
            Value::Class(module) if object.class.derives(&module) => Some(own),
            _ => None,
        }
    }

    fn module_value(&mut self, namespace: Rc<RefCell<Map>>) -> Value {
        crate::library::builtins::module_object(self, namespace)
    }

    fn bound_module(&mut self, name: &str) -> Option<Option<Value>> {
        Some(self.modules.borrow().get_str(name))
    }

    fn module_bound(&mut self, name: &str, module: Option<&Value>) {
        // `os` puts `os.path` in `sys.modules` as it loads, as CPython's
        // `os.py` does, so that the two are one module however reached.
        let path = match module {
            Some(_) if name == "os" => self.native("os.path"),
            _ => None,
        };
        let mut modules = self.modules.borrow_mut();
        if let Some(path) = path
            && modules.get_str("os.path").is_none()
        {
            modules.insert_str("os.path", path);
        }
        match module {
            Some(m) => modules.insert_str(name, m.clone()),
            None => {
                let _ = modules.remove(&Value::str(name));
            }
        }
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

    fn inherited_operator(
        &mut self,
        op: BinaryOp,
        own: &Value,
        other: &Value,
        right: bool,
    ) -> uast_eval::Inherited {
        crate::library::inherited_operators::inherited(op, own, other, right)
    }

    fn index_method(&mut self) -> Option<&'static str> {
        Some("__index__")
    }

    fn in_place_method(&mut self, op: BinaryOp) -> Option<&'static str> {
        in_place::method(op)
    }

    fn unary_method(&mut self, op: UnaryOp) -> Option<&'static str> {
        match op {
            UnaryOp::Negate => Some("__neg__"),
            UnaryOp::BitNot => Some("__invert__"),
            _ => None,
        }
    }

    fn protocol_method(&mut self, protocol: Protocol) -> Option<&'static str> {
        Some(match protocol {
            Protocol::Index => "__getitem__",
            Protocol::SetIndex => "__setitem__",
            Protocol::RemoveIndex => "__delitem__",
            Protocol::Call => "__call__",
            Protocol::ClassIndex => "__class_getitem__",
            Protocol::MissingMember => "__getattr__",
            Protocol::Member => "__getattribute__",
            Protocol::Hash => "__hash__",
            Protocol::Keys => "keys",
            Protocol::Iterate => "__iter__",
            Protocol::New => "__new__",
            Protocol::Get => "__get__",
            Protocol::Set => "__set__",
            Protocol::Next => "__next__",
        })
    }

    fn unwrap(&mut self, value: &Value) -> Option<Value> {
        match value {
            Value::Object(o) => o.fields.borrow().get_str(HiddenMember::Value.key()),
            _ => None,
        }
    }

    fn steps_itself(&mut self, value: &Value) -> bool {
        // A file on disk gives its next line when asked: what has been
        // added to it since the loop began, or that it cannot be read.
        // The matches of `finditer` are each looked for when asked for,
        // and the records of `struct.iter_unpack` each read when asked
        // for, so that each holds its buffer until it runs out.
        value
            .opaque::<crate::library::py_file::PyFile>()
            .is_some_and(|file| file.place.is_some())
            || value
                .opaque::<crate::library::py_scanner::PyScanner>()
                .is_some()
            || value
                .opaque::<crate::library::struct_iter::StructIter>()
                .is_some()
    }

    fn exhausted(&mut self, exception: &Value) -> bool {
        let stop = self
            .exceptions
            .class(crate::library::exception_class::ExceptionClass::StopIteration);
        match exception {
            Value::Object(o) => o.class.derives(stop),
            _ => false,
        }
    }

    fn unraisable(&mut self, value: &Value) -> Option<(ErrorKind, String)> {
        let class = match value {
            Value::Object(object) => Some(&object.class),
            Value::Class(class) => Some(class),
            _ => None,
        };
        match class {
            Some(class) if ExceptionFamily::of(class).is_some() => None,
            _ => Some((
                ErrorKind::Type,
                "exceptions must derive from BaseException".into(),
            )),
        }
    }

    fn is_kind(&mut self, value: &Value, kind: ErrorKind) -> bool {
        match value {
            Value::Object(o) => o.class.derives(self.exceptions.of(kind)),
            _ => false,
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
        if let Some(file) = value.opaque::<crate::library::py_file::PyFile>() {
            // Iteration cannot raise here, so bytes that are not UTF-8 are
            // replaced rather than refused.
            file.fill_replacing(self.environment.as_mut());
            file.contents.replace(None);
        }
        members::iterate(value)
    }

    fn forget_dead(&mut self) {
        self.named.forget_dead();
    }

    fn emptied(&mut self, functions: &[Rc<uast_eval::Native>]) {
        self.named.forget_types(functions);
    }

    fn constructor_returned(&mut self, returned: &Value) -> Option<String> {
        let kind = match returned {
            Value::None => return None,
            Value::Object(o) => o.class.name.to_string(),
            Value::Tuple(t) => self
                .named
                .kind(t)
                .map_or_else(|| "tuple".to_string(), |kind| kind.name.to_string()),
            Value::Bool(_) => "bool".to_string(),
            Value::Int(_) => "int".to_string(),
            Value::Float(_) => "float".to_string(),
            Value::Str(_) => "str".to_string(),
            Value::Bytes(_) => "bytes".to_string(),
            Value::List(_) => "list".to_string(),
            Value::Map(_) => "dict".to_string(),
            Value::Class(_) => "type".to_string(),
            Value::Function(_) => Kind::Function.name().to_string(),
            Value::Method(_) => Kind::Method.name().to_string(),
            // One of Python's types, or a named tuple type, is a type.
            Value::Native(native) if builtins::is_builtin_type(native) => "type".to_string(),
            Value::Native(_) => Kind::Builtin.name().to_string(),
            Value::Opaque(_) => returned.kind_name().to_string(),
        };
        Some(format!("__init__() should return None, not '{kind}'"))
    }

    fn native_member_set(&mut self, native: &Rc<uast_eval::Native>, name: &str, value: &Value) {
        crate::library::named_tuples::changed(native, name, Some(value));
    }

    fn receiver_type(&mut self, receiver: &Value) -> Option<Value> {
        match receiver {
            Value::Tuple(tuple) => self.named.kind(tuple).map(Value::Native),
            // A class is read through its metaclass, which is what a
            // descriptor the metaclass defines is told owns it.
            Value::Class(class) => match class.member(HiddenMember::Metaclass.key()) {
                Some(meta @ Value::Class(_)) => Some(meta),
                _ => None,
            },
            _ => None,
        }
    }

    fn kept_with(&mut self, tuple: &Rc<[Value]>) -> Option<Value> {
        // A named tuple's type, which the table of named tuples holds
        // for it.
        self.named.kind(tuple).map(Value::Native)
    }

    fn held(&mut self, value: &Value) -> Option<Vec<Value>> {
        if let Some(memory) = value.opaque::<crate::library::ffi_memory::FfiMemory>() {
            return Some(vec![Value::List(memory.keep.clone())]);
        }
        if let Some(callback) = value.opaque::<crate::library::ffi_callback::FfiCallback>() {
            return Some(vec![callback.function.clone()]);
        }
        if let Some(object) = value.opaque::<Value>() {
            return Some(vec![object.clone()]);
        }
        // A match keeps what was searched, which may be an object.
        if let Some(found) = value.opaque::<crate::library::py_match::PyMatch>() {
            return Some(vec![found.subject.clone()]);
        }
        // So do the matches yet to be looked for.
        if let Some(scanner) = value.opaque::<crate::library::py_scanner::PyScanner>() {
            return Some(scanner.subject().into_iter().collect());
        }
        // So do the records yet to be read.
        if let Some(records) = value.opaque::<crate::library::struct_iter::StructIter>() {
            return Some(records.buffer().into_iter().collect());
        }
        if let Some(proxy) = value.opaque::<crate::library::super_proxy::SuperProxy>() {
            return Some(vec![
                proxy.object.clone(),
                Value::Class(proxy.class.clone()),
            ]);
        }
        let set = value.opaque::<crate::library::py_set::PySet>()?;
        Some(if set.view {
            // The dict's map itself.
            vec![Value::Map(set.elements.clone())]
        } else {
            // Elements being changed now are read by the next collection.
            set.elements.try_borrow().ok()?.keys()
        })
    }

    fn holds(&mut self, value: &Value) -> bool {
        value.opaque::<crate::library::py_set::PySet>().is_some()
            || value
                .opaque::<crate::library::ffi_memory::FfiMemory>()
                .is_some()
            || value
                .opaque::<crate::library::ffi_callback::FfiCallback>()
                .is_some()
            || value.opaque::<Value>().is_some()
            || value
                .opaque::<crate::library::py_match::PyMatch>()
                .is_some_and(|found| matches!(found.subject, Value::Object(_)))
            || value
                .opaque::<crate::library::py_scanner::PyScanner>()
                .is_some_and(|scanner| matches!(scanner.subject(), Some(Value::Object(_))))
            || value
                .opaque::<crate::library::struct_iter::StructIter>()
                .is_some_and(|records| matches!(records.buffer(), Some(Value::Object(_))))
            || value
                .opaque::<crate::library::super_proxy::SuperProxy>()
                .is_some()
    }

    fn key_map(&mut self, value: &Value) -> Option<Rc<RefCell<Map>>> {
        value
            .opaque::<crate::library::py_set::PySet>()
            .map(|s| s.elements.clone())
    }

    fn looked_up_as_value(&mut self, container: &Value, element: &Value) -> bool {
        use crate::library::py_set::PySet;
        matches!(
            (container.opaque::<PySet>(), element.opaque::<PySet>()),
            (Some(container), Some(element))
                if !container.view && !element.frozen && !element.view
        )
    }

    fn iterable_operand(&mut self, op: BinaryOp, left: &Value, right: &Value) -> Option<bool> {
        use crate::library::py_set::PySet;
        if !matches!(
            op,
            BinaryOp::BitOr | BinaryOp::BitAnd | BinaryOp::Subtract | BinaryOp::BitXor
        ) {
            return None;
        }
        // A keys view takes any iterable that is not a set (which it
        // combines with as a set) on its other side.
        let view = |v: &Value| v.opaque::<PySet>().is_some_and(|s| s.view);
        let plain = |v: &Value| v.opaque::<PySet>().is_none();
        if view(left) && plain(right) {
            Some(true)
        } else if view(right) && plain(left) {
            Some(false)
        } else {
            None
        }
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

    fn faults(&mut self) -> Option<uast_eval::Wording> {
        Some(crate::library::wording::raised)
    }

    fn missing_key(&mut self, key: &Value) -> Value {
        let class = self.exceptions.of(ErrorKind::Key).clone();
        Exceptions::make(&class, vec![key.clone()])
    }

    fn matches(&mut self, value: &Value, class: &Value) -> bool {
        // `except` names a built-in type of a host value (rare), or the
        // value is not an exception object at all.
        let _ = (value, class);
        false
    }
}

/// A namespace package (PEP 420): a module with no code whose submodules
/// are found in each of `folders`, its `__path__`.
fn namespace_package(name: &str, folders: Vec<String>) -> Value {
    let mut module = Map::namespace();
    module.insert_str("__name__", Value::str(name));
    module.insert_str("__package__", Value::str(name));
    module.insert_str("__file__", Value::None);
    module.insert_str("__doc__", Value::None);
    module.insert_str(
        "__path__",
        Value::list(folders.into_iter().map(Value::str).collect()),
    );
    Value::map(module)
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
        in_place: false,
    };
    lower(&tree, source, &info).map_err(|e| format!("{path}:{e}"))
}

/// Lowers Python `source` that `exec` or `eval` runs in a namespace that
/// already holds names (see [`ModuleInfo::in_place`]).
pub(crate) fn compile_in_place(
    source: &str,
    path: &str,
    name: &str,
) -> Result<uast_semantic::Program, String> {
    let tree = parse(source).map_err(|e| format!("{path}:{e}"))?;
    let info = ModuleInfo {
        name: name.to_string(),
        file: path.to_string(),
        package: name
            .rsplit_once('.')
            .map(|(p, _)| p.to_string())
            .unwrap_or_default(),
        in_place: true,
    };
    lower(&tree, source, &info).map_err(|e| format!("{path}:{e}"))
}

/// The names `source` declares `global`: those its own top level
/// declares, and those only its functions and classes declare. Code run
/// with locals apart from its globals sets them in the globals.
pub(crate) fn declared_global(source: &str) -> (Vec<String>, Vec<String>) {
    let Ok(tree) = parse(source) else {
        return (vec![], vec![]);
    };
    let t = crate::source_tree::SourceTree {
        tree: &tree,
        source,
    };
    let module = tree.body().unwrap_or(tree.root());
    let statements = t.children(module);
    let mut top: Vec<String> = vec![];
    let mut pending = statements.clone();
    while let Some(n) = pending.pop() {
        match t.kind(n) {
            "global_statement" => {
                for name in t.children(n) {
                    let name = t.text(name).to_string();
                    if !top.contains(&name) {
                        top.push(name);
                    }
                }
            }
            "function_definition" | "class_definition" | "lambda" | "decorated_definition" => {}
            _ => pending.extend(t.children(n)),
        }
    }
    let nested = crate::locals::Locals::globals(t, &statements)
        .into_iter()
        .filter(|n| !top.contains(n))
        .collect();
    (top, nested)
}
