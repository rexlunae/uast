use crate::library::helpers::{deref, text};
use crate::library::system::{RealSystem, System};
use crate::library::values::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use uast_eval::{Class, ErrorKind, Host, Map, Value};
use uast_semantic::{BinaryOp, UnaryOp};

/// What Rust and the outside world supply to a Rust program the
/// evaluator runs: the standard library (written natively here, but for
/// the parts of `core` written in Rust in `prelude/core.rs`), the
/// program's environment variables, working directory and `cfg`
/// settings, and the [`System`] its files and child programs are on.
pub struct RustHost {
    pub(crate) system: Box<dyn System>,
    /// The environment the program sees (`std::env::var`).
    pub env: Vec<(String, String)>,
    /// The program's working directory.
    pub cwd: PathBuf,
    /// The program's arguments, its own path first.
    pub args: Vec<String>,
    /// The `cfg` settings it was built with: `unix`, `feature = "std"`...
    pub cfg: Vec<(String, Option<String>)>,
    /// What it printed.
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    /// Whether what it prints goes straight out rather than being kept.
    pub passthrough: bool,
    /// Names bound by the prelude, after it runs.
    pub(crate) prelude: Option<Value>,
    /// `None`, made once.
    pub(crate) none: Value,
    /// Built-in names, made when first read.
    pub(crate) globals: HashMap<String, Value>,
    /// Methods the program's impls give the standard library's types, by
    /// type (`str`, `String`, `u32`, `Vec`...); `*` for every type.
    pub(crate) impls: HashMap<String, Map>,
    /// The traits the program declares, by name: their default methods.
    pub(crate) traits: HashMap<String, Value>,
    /// The hook `std::panic::set_hook` set, if any.
    pub(crate) panic_hook: Option<Value>,
}

impl Default for RustHost {
    fn default() -> Self {
        Self::new(Box::new(RealSystem))
    }
}

impl RustHost {
    pub fn new(system: Box<dyn System>) -> Self {
        Self {
            system,
            env: std::env::vars().collect(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            args: vec![],
            cfg: default_cfg(),
            stdout: vec![],
            stderr: vec![],
            passthrough: false,
            prelude: None,
            none: Value::None,
            globals: HashMap::new(),
            impls: HashMap::new(),
            traits: HashMap::new(),
            panic_hook: None,
        }
    }

    /// `path` taken from the program's working directory.
    pub(crate) fn resolve(&self, path: &str) -> PathBuf {
        let p = Path::new(path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.cwd.join(p)
        }
    }

    pub(crate) fn variable(&self, name: &str) -> Option<String> {
        self.env
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }

    pub(crate) fn set_variable(&mut self, name: &str, value: Option<String>) {
        self.env.retain(|(k, _)| k != name);
        if let Some(value) = value {
            self.env.push((name.to_string(), value));
        }
    }

    /// The class of the prelude's variant `name` (`Some`, `Ok`...).
    pub(crate) fn prelude_class(&self, name: &str) -> Option<Rc<Class>> {
        let enum_name = match name {
            "Some" | "None" => "Option",
            "Ok" | "Err" => "Result",
            _ => "Ordering",
        };
        let Some(Value::Map(prelude)) = &self.prelude else {
            return None;
        };
        let Some(Value::Class(e)) = prelude.borrow().get_str(enum_name) else {
            return None;
        };
        match e.members.borrow().get_str(name) {
            Some(Value::Class(c)) => Some(c),
            Some(Value::Object(o)) => Some(o.class.clone()),
            _ => None,
        }
    }

    /// A name the prelude binds, or one of the variants it brings into
    /// scope with `use` (`Some`, `Ok`...).
    pub(crate) fn prelude_value(&self, name: &str) -> Option<Value> {
        let Some(Value::Map(prelude)) = &self.prelude else {
            return None;
        };
        if let Some(found) = prelude.borrow().get_str(name) {
            return Some(found);
        }
        let enum_name = match name {
            "Some" | "None" => "Option",
            "Ok" | "Err" => "Result",
            _ => return None,
        };
        match prelude.borrow().get_str(enum_name) {
            Some(Value::Class(e)) => e.members.borrow().get_str(name),
            _ => None,
        }
    }

    pub(crate) fn out(&mut self, error: bool, bytes: &[u8]) {
        if self.passthrough {
            use std::io::Write;
            if error {
                let _ = std::io::stderr().write_all(bytes);
            } else {
                let _ = std::io::stdout().write_all(bytes);
            }
        } else if error {
            self.stderr.extend_from_slice(bytes);
        } else {
            self.stdout.extend_from_slice(bytes);
        }
    }

    /// Whether the `cfg` predicate `predicate` (as written in `#[cfg(...)]`)
    /// holds.
    pub fn cfg_holds(&self, predicate: &str) -> bool {
        crate::library::cfg::holds(predicate.trim(), &self.cfg)
    }
}

/// The `cfg` of the machine the interpreter runs on.
pub fn default_cfg() -> Vec<(String, Option<String>)> {
    let mut cfg = vec![
        (
            "target_os".to_string(),
            Some(std::env::consts::OS.to_string()),
        ),
        (
            "target_arch".to_string(),
            Some(std::env::consts::ARCH.to_string()),
        ),
        (
            "target_family".to_string(),
            Some(std::env::consts::FAMILY.to_string()),
        ),
        (
            "target_pointer_width".to_string(),
            Some((usize::BITS).to_string()),
        ),
        (
            "target_endian".to_string(),
            Some(
                if cfg!(target_endian = "little") {
                    "little"
                } else {
                    "big"
                }
                .to_string(),
            ),
        ),
        ("panic".to_string(), Some("unwind".to_string())),
        ("debug_assertions".to_string(), None),
    ];
    if cfg!(unix) {
        cfg.push(("unix".to_string(), None));
    }
    if cfg!(windows) {
        cfg.push(("windows".to_string(), None));
    }
    if cfg!(target_env = "gnu") {
        cfg.push(("target_env".to_string(), Some("gnu".to_string())));
    }
    for width in ["8", "16", "32", "64", "ptr"] {
        cfg.push(("target_has_atomic".to_string(), Some(width.to_string())));
    }
    cfg
}

impl Host for RustHost {
    /// `record.level()` is the method `level`, whatever field is named so.
    fn methods_before_fields(&mut self) -> bool {
        true
    }

    fn global(&mut self, name: &str) -> Option<Value> {
        crate::library::globals::global(self, name)
    }

    fn member(&mut self, value: &Value, name: &str) -> Option<Value> {
        crate::library::methods::member(self, value, name)
    }

    fn operator_method(&mut self, op: BinaryOp, reflected: bool) -> Option<&'static str> {
        if reflected {
            return None;
        }
        Some(match op {
            BinaryOp::Add => "add",
            BinaryOp::Subtract => "sub",
            BinaryOp::Multiply => "mul",
            BinaryOp::Divide => "div",
            BinaryOp::Remainder => "rem",
            BinaryOp::BitAnd => "bitand",
            BinaryOp::BitOr => "bitor",
            BinaryOp::BitXor => "bitxor",
            BinaryOp::ShiftLeft => "shl",
            BinaryOp::ShiftRight => "shr",
            BinaryOp::Equal => "eq",
            BinaryOp::NotEqual => "ne",
            BinaryOp::Less => "lt",
            BinaryOp::LessEqual => "le",
            BinaryOp::Greater => "gt",
            BinaryOp::GreaterEqual => "ge",
            _ => return None,
        })
    }

    fn unary_method(&mut self, op: UnaryOp) -> Option<&'static str> {
        match op {
            UnaryOp::Negate => Some("neg"),
            UnaryOp::BitNot => Some("not"),
            UnaryOp::Not => None,
        }
    }

    fn unwrap(&mut self, value: &Value) -> Option<Value> {
        match value {
            Value::Opaque(o) if o.is::<RustString>() || o.is::<Reference>() => {
                let inner = deref(value);
                Some(match text(&inner) {
                    Some(t) if !matches!(inner, Value::Str(_)) && is_string(&inner) => {
                        Value::str(t)
                    }
                    _ => inner,
                })
            }
            _ => None,
        }
    }

    fn display(&mut self, value: &Value) -> Option<String> {
        Some(crate::library::format::plain(value))
    }

    fn print(&mut self, line: &str) {
        let mut bytes = line.as_bytes().to_vec();
        bytes.push(b'\n');
        self.out(false, &bytes);
    }

    fn exception(&mut self, kind: ErrorKind, message: &str) -> Value {
        Value::str(format!("{kind}: {message}"))
    }
}

fn is_string(v: &Value) -> bool {
    matches!(v, Value::Opaque(o) if o.is::<RustString>())
}
