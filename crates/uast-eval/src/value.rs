use crate::{BoundMethod, Class, Closure, Key, Map, Native, Object};
use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// A value a running program holds.
///
/// Lists and maps are shared and mutable: copying the value copies the
/// reference, so a change made through one copy shows through every copy.
/// Tuples, strings and byte strings are immutable.
#[derive(Clone)]
pub enum Value {
    /// The absent value: a unit literal, Python's `None`.
    None,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(Rc<str>),
    /// A string of bytes, not of text: Python's `bytes`.
    Bytes(Rc<[u8]>),
    List(Rc<RefCell<Vec<Value>>>),
    Tuple(Rc<[Value]>),
    Map(Rc<RefCell<Map>>),
    /// A function of the program, closed over the scope it was made in.
    Function(Rc<Closure>),
    /// A function the host supplies.
    Native(Rc<Native>),
    Class(Rc<Class>),
    Object(Rc<Object>),
    /// A member function read through an object, bound to it.
    Method(Rc<BoundMethod>),
    /// A value only the host understands (an open file, a compiled pattern),
    /// which reaches the program through the host's members and operators.
    Opaque(Rc<dyn Any>),
}

impl Value {
    pub fn str(text: impl AsRef<str>) -> Self {
        Value::Str(Rc::from(text.as_ref()))
    }

    pub fn bytes(bytes: impl AsRef<[u8]>) -> Self {
        Value::Bytes(Rc::from(bytes.as_ref()))
    }

    pub fn list(elements: Vec<Value>) -> Self {
        Value::List(Rc::new(RefCell::new(elements)))
    }

    pub fn tuple(elements: Vec<Value>) -> Self {
        Value::Tuple(Rc::from(elements))
    }

    pub fn map(map: Map) -> Self {
        Value::Map(Rc::new(RefCell::new(map)))
    }

    /// The namespace of the module this value is: the map itself, or the
    /// fields of an object a host makes a module of
    /// ([`Host::module_value`](crate::Host::module_value)), which are its
    /// namespace. `None` for any other value.
    pub fn module_namespace(&self) -> Option<Rc<RefCell<Map>>> {
        let namespace = |map: &Rc<RefCell<Map>>| map.try_borrow().is_ok_and(|m| m.is_namespace());
        match self {
            Value::Map(map) if namespace(map) => Some(map.clone()),
            Value::Object(object) if namespace(&object.fields) => Some(object.fields.clone()),
            _ => None,
        }
    }

    /// Whether a condition holding this value takes its branch: false,
    /// none, zero and empty containers do not; everything else does.
    pub fn truthy(&self) -> bool {
        match self {
            Value::None => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Bytes(b) => !b.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Tuple(t) => !t.is_empty(),
            Value::Map(m) => !m.borrow().is_empty(),
            _ => true,
        }
    }

    /// A short name of the value's kind, for messages.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::None => "none",
            Value::Bool(_) => "bool",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
            Value::Bytes(_) => "bytes",
            Value::List(_) => "list",
            Value::Tuple(_) => "tuple",
            Value::Map(_) => "map",
            Value::Function(_) | Value::Native(_) | Value::Method(_) => "function",
            Value::Class(_) => "class",
            Value::Object(_) => "object",
            Value::Opaque(_) => "opaque value",
        }
    }

    /// Whether both are the same object (for shared values) or the same
    /// scalar.
    pub fn same(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b),
            (Value::Map(a), Value::Map(b)) => Rc::ptr_eq(a, b),
            (Value::Tuple(a), Value::Tuple(b)) => Rc::ptr_eq(a, b),
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
            (Value::Class(a), Value::Class(b)) => Rc::ptr_eq(a, b),
            (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
            (Value::Method(a), Value::Method(b)) => Rc::ptr_eq(a, b),
            (Value::Opaque(a), Value::Opaque(b)) => Rc::ptr_eq(a, b),
            (Value::None, Value::None) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Bytes(a), Value::Bytes(b)) => a == b,
            _ => false,
        }
    }

    /// The key this value is as a map key, or `None` when it cannot be one
    /// (a list or a map, which can change).
    pub fn key(&self) -> Option<Key> {
        Key::of(self)
    }

    /// What Python's `id()` gives: the address a value lives at, the same
    /// for as long as it lives and different from every other live value's.
    /// Plain values (numbers, `None`) are their own: their bits, kept apart
    /// by kind.
    pub fn identity(&self) -> i128 {
        fn at<T: ?Sized>(rc: &Rc<T>) -> i128 {
            Rc::as_ptr(rc).cast::<u8>() as usize as i128
        }
        // Addresses are multiples of eight; each kind of plain value gets
        // its own other remainder, so no two distinct values share one.
        match self {
            Value::None => 1,
            Value::Bool(b) => i128::from(*b) * 8 + 2,
            Value::Int(n) => n.wrapping_mul(8).wrapping_add(3),
            Value::Float(f) => i128::from(f.to_bits()) * 8 + 5,
            Value::Str(s) => at(s),
            Value::Bytes(b) => at(b),
            Value::List(l) => at(l),
            Value::Tuple(t) => at(t),
            Value::Map(m) => at(m),
            Value::Function(f) => at(f),
            Value::Native(n) => at(n),
            Value::Class(c) => at(c),
            Value::Object(o) => at(o),
            Value::Method(m) => at(m),
            Value::Opaque(o) => at(o),
        }
    }

    /// The host value inside, when it is one of type `T`.
    pub fn opaque<T: 'static>(&self) -> Option<&T> {
        match self {
            Value::Opaque(any) => any.downcast_ref(),
            _ => None,
        }
    }
}

/// Whether two values are equal: numbers by value across int and float,
/// strings by contents, lists, tuples and maps element by element, and
/// everything else by identity.
pub fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::None, Value::None) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x), Value::Float(y)) | (Value::Float(y), Value::Int(x)) => {
            crate::key::integral(*y) == Some(*x)
        }
        // A boolean is the number it is in arithmetic and in order: 1 or 0.
        (Value::Bool(x), Value::Int(y)) | (Value::Int(y), Value::Bool(x)) => i128::from(*x) == *y,
        (Value::Bool(x), Value::Float(y)) | (Value::Float(y), Value::Bool(x)) => {
            crate::key::integral(*y) == Some(i128::from(*x))
        }
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Bytes(x), Value::Bytes(y)) => x == y,
        (Value::List(x), Value::List(y)) => {
            Rc::ptr_eq(x, y) || elements_equal(&x.borrow(), &y.borrow())
        }
        (Value::Tuple(x), Value::Tuple(y)) => elements_equal(x, y),
        (Value::Map(x), Value::Map(y)) => {
            Rc::ptr_eq(x, y)
                || (!x.borrow().is_module()
                    && !y.borrow().is_module()
                    && x.borrow().equal(&y.borrow()))
        }
        (Value::Opaque(x), Value::Opaque(y)) => {
            if let (Some(dx), Some(dy)) = (
                x.downcast_ref::<crate::decimal_value::DecimalValue>(),
                y.downcast_ref::<crate::decimal_value::DecimalValue>(),
            ) {
                dx.cmp_exact(*dy) == Some(std::cmp::Ordering::Equal)
            } else {
                Rc::ptr_eq(x, y)
            }
        }
        _ => a.same(b),
    }
}

fn elements_equal(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| equal(x, y))
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::None => write!(f, "None"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => write!(f, "{x:?}"),
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Bytes(b) => f.write_str(&bytes_repr(b)),
            Value::List(l) => f.debug_list().entries(l.borrow().iter()).finish(),
            Value::Tuple(t) => {
                let mut tuple = f.debug_tuple("");
                for element in t.iter() {
                    tuple.field(element);
                }
                tuple.finish()
            }
            Value::Map(m) => f
                .debug_map()
                .entries(m.borrow().iter().map(|(k, v)| (k.clone(), v.clone())))
                .finish(),
            Value::Function(c) => write!(f, "<function {}>", c.name()),
            Value::Native(n) => write!(f, "<native {}>", n.name),
            Value::Class(c) => write!(f, "<class {}>", c.name),
            Value::Object(o) => write!(f, "<{} object>", o.class.name),
            Value::Method(m) => write!(f, "<bound {:?}>", m.function),
            Value::Opaque(_) => write!(f, "<opaque>"),
        }
    }
}

/// Bytes as Python writes them: `b'...'`, printable ASCII as it is and
/// every other byte escaped.
pub fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut out = format!("b{quote}");
    for &b in bytes {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            _ if char::from(b) == quote => {
                out.push('\\');
                out.push(quote);
            }
            0x20..0x7f => out.push(char::from(b)),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out.push(quote);
    out
}
