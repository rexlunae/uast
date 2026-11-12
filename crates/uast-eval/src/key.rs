use crate::Value;
use std::rc::Rc;

/// A value as a map key: hashable, and equal exactly when the values are.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    None,
    Bool(bool),
    /// An integer, or a float with an integral value in range (`1.0` is the
    /// key `1`), so that keys are equal exactly when the numbers are.
    Int(i128),
    /// A float that is not integral, by its bits.
    Float(u64),
    Str(Rc<str>),
    Bytes(Rc<[u8]>),
    Tuple(Vec<Key>),
    /// A function, class or object, by identity.
    Identity(usize),
    /// An object whose class says how it hashes, by that hash and which of
    /// the objects with that hash it equals: objects that hash alike and
    /// are equal are the same key.
    Hashed(i128, usize),
}

impl Key {
    /// The key of `value`, or `None` for a list or a map.
    pub fn of(value: &Value) -> Option<Key> {
        Some(match value {
            Value::None => Key::None,
            Value::Bool(b) => Key::Bool(*b),
            Value::Int(i) => Key::Int(*i),
            Value::Float(f) => match integral(*f) {
                Some(i) => Key::Int(i),
                None => Key::Float(f.to_bits()),
            },
            Value::Str(s) => Key::Str(s.clone()),
            Value::Bytes(b) => Key::Bytes(b.clone()),
            Value::Tuple(t) => Key::Tuple(t.iter().map(Key::of).collect::<Option<_>>()?),
            // A namespace is a key by identity; it can change, but it
            // stays the same namespace.
            Value::Map(m) if m.try_borrow().is_ok_and(|m| m.is_namespace()) => {
                Key::Identity(Rc::as_ptr(m) as *const () as usize)
            }
            Value::List(_) | Value::Map(_) => return None,
            Value::Function(c) => Key::Identity(Rc::as_ptr(c) as *const () as usize),
            Value::Native(n) => Key::Identity(Rc::as_ptr(n) as *const () as usize),
            Value::Class(c) => Key::Identity(Rc::as_ptr(c) as *const () as usize),
            Value::Object(o) => match o.hash.get() {
                Some((hash, equals)) => Key::Hashed(hash, equals),
                None => Key::Identity(Rc::as_ptr(o) as *const () as usize),
            },
            Value::Method(m) => Key::Identity(Rc::as_ptr(m) as *const () as usize),
            Value::Opaque(o) => Key::Identity(Rc::as_ptr(o) as *const () as usize),
        })
    }
}

impl Key {
    /// Whether it is a key by value alone (no object, function or class in
    /// it), so that it has a [`digest`](Self::digest).
    pub fn is_plain(&self) -> bool {
        match self {
            Key::Hashed(..) | Key::Identity(_) => false,
            Key::Tuple(keys) => keys.iter().all(Key::is_plain),
            _ => true,
        }
    }

    /// The hash of a key by value, as the language's `hash()` gives it: an
    /// object whose class hashes it by such a value (`hash(self.name)`) is
    /// found under the value's key, and the value under its.
    pub fn digest(&self) -> i128 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut h);
        i128::from(h.finish() as i64)
    }

    /// The value a key by value stands for (an integral float as the
    /// integer it equals); none for a key by identity or hash.
    pub fn value(&self) -> Option<Value> {
        Some(match self {
            Key::None => Value::None,
            Key::Bool(b) => Value::Bool(*b),
            Key::Int(i) => Value::Int(*i),
            Key::Float(bits) => Value::Float(f64::from_bits(*bits)),
            Key::Str(s) => Value::Str(s.clone()),
            Key::Bytes(b) => Value::Bytes(b.clone()),
            Key::Tuple(keys) => Value::tuple(keys.iter().map(Key::value).collect::<Option<_>>()?),
            Key::Identity(_) | Key::Hashed(..) => return None,
        })
    }

    /// Whether it holds an object hashed by its class.
    pub fn has_hashed(&self) -> bool {
        match self {
            Key::Hashed(..) => true,
            Key::Tuple(keys) => keys.iter().any(Key::has_hashed),
            _ => false,
        }
    }
}

/// The integer a float is exactly, when it is integral and within `i128`.
pub(crate) fn integral(f: f64) -> Option<i128> {
    // 2^127 is exact as an f64; i128 holds -2^127 up to 2^127 - 1.
    const LIMIT: f64 = 170_141_183_460_469_231_731_687_303_715_884_105_728.0;
    (f.fract() == 0.0 && (-LIMIT..LIMIT).contains(&f)).then_some(f as i128)
}
