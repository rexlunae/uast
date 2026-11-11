use crate::Value;
use std::rc::Rc;

/// A value as a map key: hashable, and equal exactly when the values are.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    None,
    Bool(bool),
    /// An integer, or a float with an integral value (`1.0` is the key `1`).
    Int(i128),
    /// A float that is not integral, by its bits.
    Float(u64),
    Str(Rc<str>),
    Tuple(Vec<Key>),
    /// A function, class or object, by identity.
    Identity(usize),
}

impl Key {
    /// The key of `value`, or `None` for a list or a map.
    pub fn of(value: &Value) -> Option<Key> {
        Some(match value {
            Value::None => Key::None,
            Value::Bool(b) => Key::Bool(*b),
            Value::Int(i) => Key::Int(*i),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.abs() < 1e38 {
                    Key::Int(*f as i128)
                } else {
                    Key::Float(f.to_bits())
                }
            }
            Value::Str(s) => Key::Str(s.clone()),
            Value::Tuple(t) => Key::Tuple(t.iter().map(Key::of).collect::<Option<_>>()?),
            Value::List(_) | Value::Map(_) => return None,
            Value::Function(c) => Key::Identity(Rc::as_ptr(c) as *const () as usize),
            Value::Native(n) => Key::Identity(Rc::as_ptr(n) as *const () as usize),
            Value::Class(c) => Key::Identity(Rc::as_ptr(c) as *const () as usize),
            Value::Object(o) => Key::Identity(Rc::as_ptr(o) as *const () as usize),
            Value::Method(m) => Key::Identity(Rc::as_ptr(m) as *const () as usize),
            Value::Opaque(o) => Key::Identity(Rc::as_ptr(o) as *const () as usize),
        })
    }
}
