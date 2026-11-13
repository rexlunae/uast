//! Release native resources on the interpreter's thread before unloading
//! the libraries their ctypes wrappers use.
use uast_eval::Value;

#[derive(Default)]
pub(crate) struct FfiFinalizers {
    objects: Vec<Value>,
    pub running: bool,
}

impl FfiFinalizers {
    pub fn register(&mut self, value: &Value) {
        if self.running {
            return;
        }
        if let Value::Object(object) = value
            && object.class.member("__del__").is_some()
            && !self.objects.iter().any(|old| old.same(value))
        {
            self.objects.push(value.clone());
        }
    }

    pub fn ready(&mut self, all: bool) -> Vec<Value> {
        let mut ready = Vec::new();
        let mut pending = Vec::new();
        for value in std::mem::take(&mut self.objects) {
            let alone = matches!(&value, Value::Object(o) if std::rc::Rc::strong_count(o) == 1);
            if all || alone {
                ready.push(value);
            } else {
                pending.push(value);
            }
        }
        self.objects = pending;
        ready.reverse();
        ready
    }
}
