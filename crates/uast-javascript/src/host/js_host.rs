use super::builtins;
use super::methods;
use super::values::{awaited, number_of, regex, set_property, to_string, type_of};
use crate::intrinsic::JsIntrinsic;
use std::collections::HashMap;
use uast_eval::{Code, ErrorKind, Host, ModuleSource, Native, Value};

/// The Core ECMAScript runtime host for `uast-eval`: global objects,
/// constructors, members of primitive and host values, and the modules a
/// program imports.
#[derive(Default)]
pub struct JsHost {
    modules: HashMap<String, Option<Code>>,
}

impl JsHost {
    /// A host with the Core ECMAScript environment and no modules yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `code` as the module named `name` (a source path such as
    /// `math.js` or `src/math.js`), which `import` runs once when first
    /// imported.
    pub fn add_module(&mut self, name: &str, code: Code) {
        self.modules.insert(normalize(name), Some(code));
    }

    fn take_module(&mut self, name: &str) -> Option<Code> {
        let candidates = candidates(name);
        for candidate in &candidates {
            if let Some(slot) = self.modules.get_mut(candidate)
                && let Some(code) = slot.take()
            {
                return Some(code);
            }
        }
        None
    }
}

impl Host for JsHost {
    fn global(&mut self, name: &str) -> Option<Value> {
        if let Some(which) = JsIntrinsic::from_name(name) {
            return Some(intrinsic(which, name));
        }
        builtins::global(name)
    }

    fn member(&mut self, value: &Value, name: &str) -> Option<Value> {
        methods::member(value, name)
    }

    fn import(&mut self, module: &str) -> Result<Option<ModuleSource>, String> {
        Ok(self.take_module(module).map(ModuleSource::Compiled))
    }
}

fn normalize(name: &str) -> String {
    let name = name.trim_start_matches("./");
    match name.rsplit('/').next() {
        Some(_) => name.to_string(),
        None => name.to_string(),
    }
}

fn candidates(name: &str) -> Vec<String> {
    let mut out = vec![name.to_string(), normalize(name)];
    let without_extension = |text: &str| -> String {
        for extension in [".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx"] {
            if let Some(stem) = text.strip_suffix(extension) {
                return stem.to_string();
            }
        }
        text.to_string()
    };
    out.push(without_extension(name));
    out.push(without_extension(&normalize(name)));
    if let Some(base) = normalize(name).rsplit('/').next() {
        out.push(base.to_string());
        out.push(without_extension(base));
    }
    out.sort();
    out.dedup();
    out
}

fn intrinsic(which: JsIntrinsic, name: &str) -> Value {
    Native::value(name, move |i, a| match which {
        JsIntrinsic::Await => {
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            awaited(&value).map_err(|message| i.error(ErrorKind::Runtime, &message))
        }
        JsIntrinsic::Set => {
            let target = a.positional.first().cloned().unwrap_or(Value::None);
            let key = a.positional.get(1).cloned().unwrap_or(Value::None);
            let value = a.positional.get(2).cloned().unwrap_or(Value::None);
            set_property(&target, &key, value).map_err(|message| i.error(ErrorKind::Type, &message))
        }
        JsIntrinsic::TypeOf => {
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            Ok(Value::str(type_of(&value)))
        }
        JsIntrinsic::Regex => {
            let pattern = a.positional.first().map(to_string).unwrap_or_default();
            let flags = a.positional.get(1).map(to_string).unwrap_or_default();
            regex(&pattern, &flags).map_err(|message| i.error(ErrorKind::Runtime, &message))
        }
        JsIntrinsic::ToString => {
            let value = a.positional.first().cloned().unwrap_or(Value::None);
            Ok(Value::str(to_string(&value)))
        }
        JsIntrinsic::Concat => {
            let left = a.positional.first().cloned().unwrap_or(Value::None);
            let right = a.positional.get(1).cloned().unwrap_or(Value::None);
            if !matches!(left, Value::Str(_))
                && !matches!(right, Value::Str(_))
                && let (Some(a), Some(b)) = (number_of(&left), number_of(&right))
            {
                return Ok(Value::Float(a + b));
            }
            let mut text = to_string(&left);
            text.push_str(&to_string(&right));
            Ok(Value::str(text))
        }
    })
}
