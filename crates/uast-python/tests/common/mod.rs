//! Running Python source on a virtual file system.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::rc::Rc;
use uast_eval::{Interpreter, Value};
use uast_python::{Environment, InputWanted, PythonHost, RunInput, RunRequest, RunResult};

/// Files and output held in memory.
#[derive(Default, Clone)]
pub struct Memory {
    pub files: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    pub output: Rc<RefCell<String>>,
    pub errors: Rc<RefCell<String>>,
    /// What standard input holds, taken when the program reads it.
    pub input: Rc<RefCell<Vec<u8>>>,
    /// Standard output as bytes, as the program wrote it.
    pub raw: Rc<RefCell<Vec<u8>>>,
}

/// The directory the program is in, and stays in.
const DIRECTORY: &str = "/work";

/// `path` as the file map names it: taken from the directory the program
/// is in when it is relative, as a system takes it.
fn at(path: &str) -> String {
    if path.starts_with('/') {
        path.to_string()
    } else {
        format!("{DIRECTORY}/{path}")
    }
}

fn missing(path: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("no such file: {path}"))
}

impl Environment for Memory {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        self.files
            .borrow()
            .get(&at(path))
            .cloned()
            .ok_or_else(|| missing(path))
    }
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()> {
        let mut files = self.files.borrow_mut();
        let file = files.entry(at(path)).or_default();
        if !append {
            file.clear();
        }
        file.extend_from_slice(contents);
        Ok(())
    }
    fn exists(&mut self, path: &str) -> bool {
        self.files.borrow().contains_key(&at(path)) || self.is_dir(path)
    }
    fn is_dir(&mut self, path: &str) -> bool {
        let prefix = format!("{}/", at(path).trim_end_matches('/'));
        self.files.borrow().keys().any(|k| k.starts_with(&prefix))
    }
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>> {
        let prefix = format!("{}/", at(path).trim_end_matches('/'));
        let mut names: Vec<String> = self
            .files
            .borrow()
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .map(|rest| rest.split('/').next().unwrap_or(rest).to_string())
            .collect();
        names.dedup();
        Ok(names)
    }
    fn make_dir(&mut self, _: &str) -> io::Result<()> {
        Ok(())
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        self.files
            .borrow_mut()
            .remove(&at(path))
            .map(|_| ())
            .ok_or_else(|| missing(path))
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        let contents = self
            .files
            .borrow_mut()
            .remove(&at(from))
            .ok_or_else(|| missing(from))?;
        self.files.borrow_mut().insert(at(to), contents);
        Ok(())
    }
    fn modified(&mut self, path: &str) -> io::Result<f64> {
        if self.exists(path) {
            Ok(1_700_000_000.0)
        } else {
            Err(missing(path))
        }
    }
    fn variables(&mut self) -> Vec<(String, String)> {
        vec![("HOME".into(), "/home/test".into())]
    }
    fn current_dir(&mut self) -> String {
        DIRECTORY.into()
    }
    fn set_current_dir(&mut self, _: &str) -> io::Result<()> {
        Ok(())
    }
    fn now(&mut self) -> f64 {
        1_700_000_000.0
    }
    fn cpu_count(&mut self) -> usize {
        8
    }
    /// Echoes its arguments, as `echo` would, gives a variable it was
    /// given, as `printenv` would, the name it was given (`name`) and its
    /// input, as `cat` would; anything else is not found.
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult> {
        match request.file() {
            Some("name") => Ok(RunResult {
                status: 0,
                stdout: format!("{}\n", request.argv[0]).into_bytes(),
                stderr: vec![],
            }),
            Some("cat") => Ok(RunResult {
                status: 0,
                stdout: match &request.input {
                    RunInput::Nothing => vec![],
                    RunInput::Given(input) => input.clone(),
                    RunInput::Inherited => self.input(InputWanted::All),
                },
                stderr: vec![],
            }),
            Some("echo") => Ok(RunResult {
                status: 0,
                stdout: format!("{}\n", request.argv[1..].join(" ")).into_bytes(),
                stderr: vec![],
            }),
            Some("printenv") => {
                let name = request.argv.get(1).cloned().unwrap_or_default();
                let found = request
                    .variables
                    .iter()
                    .flatten()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| format!("{v}\n"));
                Ok(RunResult {
                    status: if found.is_some() { 0 } else { 1 },
                    stdout: found.unwrap_or_default().into_bytes(),
                    stderr: vec![],
                })
            }
            // Output that is not UTF-8: `café` in Latin-1, with a CRLF.
            Some("latin") => Ok(RunResult {
                status: 0,
                stdout: b"caf\xe9\r\n".to_vec(),
                stderr: vec![],
            }),
            Some("false") => Ok(RunResult {
                status: 1,
                ..RunResult::default()
            }),
            _ => Err(missing(&request.argv.join(" "))),
        }
    }
    fn output(&mut self, error: bool, text: &str) {
        if error {
            self.errors.borrow_mut().push_str(text);
        } else {
            self.output.borrow_mut().push_str(text);
            self.raw.borrow_mut().extend_from_slice(text.as_bytes());
        }
    }
    fn output_bytes(&mut self, error: bool, bytes: &[u8]) {
        if error {
            self.errors
                .borrow_mut()
                .push_str(&String::from_utf8_lossy(bytes));
        } else {
            self.output
                .borrow_mut()
                .push_str(&String::from_utf8_lossy(bytes));
            self.raw.borrow_mut().extend_from_slice(bytes);
        }
    }
    fn input(&mut self, wanted: InputWanted) -> Vec<u8> {
        let mut input = self.input.borrow_mut();
        let end = match wanted {
            InputWanted::Line => input
                .iter()
                .position(|&b| b == b'\n')
                .map_or(input.len(), |n| n + 1),
            InputWanted::Bytes(n) => n.min(input.len()),
            InputWanted::All => input.len(),
        };
        input.drain(..end).collect()
    }
}

/// Runs `source` as `/work/main.py` with `files` beside it; what it printed,
/// or the error it raised.
pub fn run_with(source: &str, files: &[(&str, &str)], argv: &[&str]) -> Result<String, String> {
    run_in(Memory::default(), source, files, argv)
}

/// Runs `source` as `run_with` does, in `memory` (which may hold input).
pub fn run_in(
    memory: Memory,
    source: &str,
    files: &[(&str, &str)],
    argv: &[&str],
) -> Result<String, String> {
    memory
        .files
        .borrow_mut()
        .insert("/work/main.py".into(), source.as_bytes().to_vec());
    for (path, contents) in files {
        memory
            .files
            .borrow_mut()
            .insert(at(path), contents.as_bytes().to_vec());
    }
    let mut argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    argv.insert(0, "/work/main.py".into());
    let mut host = PythonHost::new(memory.clone(), argv, vec!["/work".into()]);
    let program = host.load("/work/main.py", "__main__", false)?;
    let mut interpreter = Interpreter::new(host);
    let result = interpreter.run(program);
    let printed = memory.output.borrow().clone();
    match result {
        Ok(_) => Ok(printed),
        Err(e) => {
            let class = match &e.value {
                Value::Object(o) => o.class.name.to_string(),
                _ => String::new(),
            };
            Err(format!("{printed}{class}: {}", e.message))
        }
    }
}

/// Runs `source`, then collects cycles: how many allocations the collector
/// still watches.
#[allow(dead_code)]
pub fn watched_after(source: &str) -> usize {
    let memory = Memory::default();
    memory
        .files
        .borrow_mut()
        .insert("/work/main.py".into(), source.as_bytes().to_vec());
    let mut host = PythonHost::new(memory, vec!["/work/main.py".into()], vec!["/work".into()]);
    let program = host.load("/work/main.py", "__main__", false).unwrap();
    let mut interpreter = Interpreter::new(host);
    interpreter.run(program).unwrap();
    interpreter.collect();
    interpreter.watched()
}

pub fn run(source: &str) -> String {
    match run_with(source, &[], &[]) {
        Ok(out) => out,
        Err(e) => panic!("raised: {e}"),
    }
}

/// Whether the list the program binds to `x` is freed once the program is
/// discarded, with its module still held by the caller.
#[allow(dead_code)]
pub fn freed_after_discard(source: &str) -> bool {
    module_value_freed_after_discard(source, "x")
}

/// Whether the module value `name` that `source` binds is freed once its
/// program is discarded, though the caller keeps the module.
#[allow(dead_code)]
pub fn module_value_freed_after_discard(source: &str, name: &str) -> bool {
    let memory = Memory::default();
    memory
        .files
        .borrow_mut()
        .insert("/work/main.py".into(), source.as_bytes().to_vec());
    let mut host = PythonHost::new(memory, vec!["/work/main.py".into()], vec!["/work".into()]);
    let program = host.load("/work/main.py", "__main__", false).unwrap();
    let mut interpreter = Interpreter::new(host);
    let module = interpreter.run(program).unwrap();
    let Some(map) = module.module_namespace() else {
        panic!("a module has a namespace")
    };
    let freed: Box<dyn Fn() -> bool> = match map.borrow().get_str(name) {
        Some(Value::List(x)) => {
            let x = Rc::downgrade(&x);
            Box::new(move || x.upgrade().is_none())
        }
        Some(Value::Map(x)) => {
            let x = Rc::downgrade(&x);
            Box::new(move || x.upgrade().is_none())
        }
        // A module, and the namespace it holds.
        Some(Value::Object(x)) => {
            let fields = Rc::downgrade(&x.fields);
            let x = Rc::downgrade(&x);
            Box::new(move || x.upgrade().is_none() && fields.upgrade().is_none())
        }
        _ => panic!("{name} is a list, a map or a module"),
    };
    drop(map);
    interpreter.discard();
    drop(module);
    freed()
}

/// Whether Python's builtin `name` (a class or a type) is freed once the
/// interpreter that ran `source` is discarded.
#[allow(dead_code)]
pub fn builtin_freed_after_discard(source: &str, name: &str) -> bool {
    let memory = Memory::default();
    memory
        .files
        .borrow_mut()
        .insert("/work/main.py".into(), source.as_bytes().to_vec());
    let mut host = PythonHost::new(memory, vec!["/work/main.py".into()], vec!["/work".into()]);
    let program = host.load("/work/main.py", "__main__", false).unwrap();
    let mut interpreter = Interpreter::new(host);
    let module = interpreter.run(program).unwrap();
    let freed: Box<dyn Fn() -> bool> = match interpreter.host().global(name) {
        Some(Value::Class(class)) => {
            let class = Rc::downgrade(&class);
            Box::new(move || class.upgrade().is_none())
        }
        Some(Value::Native(native)) => {
            let native = Rc::downgrade(&native);
            Box::new(move || native.upgrade().is_none())
        }
        _ => panic!("{name} is a class or a type"),
    };
    interpreter.discard();
    drop(module);
    freed()
}

/// What a caller that keeps `sys` past a dropped (not discarded)
/// interpreter reads from it: `sys.version`'s presence, and whether the
/// drop went through while the caller borrowed `sys.modules`.
#[allow(dead_code)]
pub fn sys_kept_after_drop() -> (bool, bool) {
    let memory = Memory::default();
    memory
        .files
        .borrow_mut()
        .insert("/work/main.py".into(), b"import sys\n".to_vec());
    let mut host = PythonHost::new(memory, vec!["/work/main.py".into()], vec!["/work".into()]);
    let program = host.load("/work/main.py", "__main__", false).unwrap();
    let mut interpreter = Interpreter::new(host);
    let module = interpreter.run(program).unwrap();
    let Some(main) = module.module_namespace() else {
        panic!("a module has a namespace")
    };
    let Some(sys) = main
        .borrow()
        .get_str("sys")
        .and_then(|sys| sys.module_namespace())
    else {
        panic!("sys is a module")
    };
    let Some(Value::Map(modules)) = sys.borrow().get_str("modules") else {
        panic!("sys.modules is a map")
    };
    let borrowed = modules.borrow();
    drop(interpreter);
    drop(borrowed);
    let has_version = sys.borrow().get_str("version").is_some();
    (has_version, true)
}
