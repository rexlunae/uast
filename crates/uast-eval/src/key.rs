use crate::Value;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// A value as a map key: hashable, and equal exactly when the values are.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    None,
    /// An integer, a float with an integral value in range (`1.0` is the
    /// key `1`) or a boolean (the key `1` or `0`), so that keys are equal
    /// exactly when the numbers are.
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
    /// A frozen set, by its elements' keys in order.
    Set(Vec<Key>),
}

impl Key {
    /// The key of `value`, or `None` for a list or a map.
    pub fn of(value: &Value) -> Option<Key> {
        Some(match value {
            Value::None => Key::None,
            Value::Bool(b) => Key::Int(i128::from(*b)),
            Value::Int(i) => Key::Int(*i),
            Value::Float(f) => match integral(*f) {
                Some(i) => Key::Int(i),
                None => Key::Float(f.to_bits()),
            },
            Value::Str(s) => Key::Str(s.clone()),
            Value::Bytes(b) => Key::Bytes(b.clone()),
            Value::Tuple(t) => Key::Tuple(t.iter().map(Key::of).collect::<Option<_>>()?),
            // A module kept as its map is a key by identity; it can change,
            // but it stays the same module.
            Value::Map(m) if m.try_borrow().is_ok_and(|m| m.is_module()) => {
                Key::Identity(Rc::as_ptr(m) as *const () as usize)
            }
            Value::List(_) | Value::Map(_) => return None,
            Value::Function(c) => Key::Identity(Rc::as_ptr(c) as *const () as usize),
            Value::Native(n) => Key::Identity(Rc::as_ptr(n) as *const () as usize),
            Value::Class(c) => Key::Identity(Rc::as_ptr(c) as *const () as usize),
            Value::Object(o) if o.keyed_as.get().is_some() => o.keyed_as.get()?.clone(),
            Value::Object(o) => match o.hash.get() {
                Some((hash, equals)) => Key::Hashed(hash, equals),
                None => Key::Identity(Rc::as_ptr(o) as *const () as usize),
            },
            Value::Method(m) => Key::Identity(Rc::as_ptr(m) as *const () as usize),
            // A frozen set is a key by its elements. A set that can change
            // is no key at all, as a list and a map are not, and neither is
            // a keys view, which follows its map's changes. A
            // frozen set holding an object hashed by its class stays a key
            // by identity: that object's key is numbered within the set's
            // own map, and may be renumbered.
            Value::Opaque(o) => {
                let identity = Key::Identity(Rc::as_ptr(o) as *const () as usize);
                match o.downcast_ref::<crate::Set>() {
                    Some(set) if set.view || !set.frozen => return None,
                    Some(set) if set.frozen => {
                        let elements = set.elements.try_borrow().ok()?;
                        // By the elements themselves, not their keys: a
                        // class-hashed element's key may be renumbered (to
                        // that of an equal plain value), the element not.
                        if elements.iter_keyed().any(|(_, v, _)| class_hashed(v)) {
                            identity
                        } else {
                            let mut keys: Vec<Key> =
                                elements.iter_keyed().map(|(k, _, _)| k.clone()).collect();
                            keys.sort();
                            Key::Set(keys)
                        }
                    }
                    _ => identity,
                }
            }
        })
    }
}

/// A string key hashes as its text alone (as [`KeyRef`] hashes it), so
/// that a map is searched by a name without a string made for it.
///
/// [`KeyRef`]: crate::key_ref::KeyRef
impl Hash for Key {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if let Key::Str(s) = self {
            return s.hash(h);
        }
        std::mem::discriminant(self).hash(h);
        match self {
            Key::None | Key::Str(_) => {}
            Key::Int(i) => i.hash(h),
            Key::Float(bits) => bits.hash(h),
            Key::Bytes(b) => b.hash(h),
            Key::Tuple(keys) | Key::Set(keys) => keys.hash(h),
            Key::Identity(at) => at.hash(h),
            Key::Hashed(hash, equals) => (hash, equals).hash(h),
        }
    }
}

impl Key {
    /// Whether it is a key by value alone (no object, function or class in
    /// it), so that it has a [`digest`](Self::digest).
    pub fn is_plain(&self) -> bool {
        match self {
            Key::Hashed(..) | Key::Identity(_) | Key::Set(_) => false,
            Key::Tuple(keys) => keys.iter().all(Key::is_plain),
            _ => true,
        }
    }

    /// The hash of a key by value, as the language's `hash()` gives it: an
    /// object whose class hashes it by such a value (`hash(self.name)`) is
    /// found under the value's key, and the value under its.
    pub fn digest(&self) -> i128 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut h);
        i128::from(h.finish() as i64)
    }

    /// The value a key by value stands for (an integral float as the
    /// integer it equals); none for a key by identity or hash.
    pub fn value(&self) -> Option<Value> {
        Some(match self {
            Key::None => Value::None,
            Key::Int(i) => Value::Int(*i),
            Key::Float(bits) => Value::Float(f64::from_bits(*bits)),
            Key::Str(s) => Value::Str(s.clone()),
            Key::Bytes(b) => Value::Bytes(b.clone()),
            Key::Tuple(keys) => Value::tuple(keys.iter().map(Key::value).collect::<Option<_>>()?),
            Key::Identity(_) | Key::Hashed(..) | Key::Set(_) => return None,
        })
    }

    /// Whether it holds an object hashed by its class.
    pub fn has_hashed(&self) -> bool {
        match self {
            Key::Hashed(..) => true,
            Key::Tuple(keys) | Key::Set(keys) => keys.iter().any(Key::has_hashed),
            _ => false,
        }
    }
}

/// Whether `value` is, or (in a tuple) holds, an object hashed by its class.
fn class_hashed(value: &Value) -> bool {
    match value {
        Value::Object(o) => o.hash.get().is_some(),
        Value::Tuple(t) => t.iter().any(class_hashed),
        _ => false,
    }
}

/// The integer a float is exactly, when it is integral and within `i128`.
pub(crate) fn integral(f: f64) -> Option<i128> {
    // 2^127 is exact as an f64; i128 holds -2^127 up to 2^127 - 1.
    const LIMIT: f64 = 170_141_183_460_469_231_731_687_303_715_884_105_728.0;
    (f.fract() == 0.0 && (-LIMIT..LIMIT).contains(&f)).then_some(f as i128)
}
