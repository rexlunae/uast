//! Named tuples: tuples whose elements also have names, as
//! `sys.version_info`, `os.stat` results and `collections.namedtuple`'s
//! give them.

use crate::library::helpers::{Outcome, fail, method, native, text};
use crate::library::python_host::PythonHost;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Value};

/// The names of a kind of named tuple: one for each element, in order,
/// and members that are not elements.
pub(crate) struct Shape {
    pub(crate) name: Rc<str>,
    pub(crate) fields: Rc<[Rc<str>]>,
    pub(crate) extra: Vec<(Rc<str>, Value)>,
}

impl Shape {
    pub(crate) fn new(name: &str, fields: &[&str]) -> Self {
        Shape {
            name: name.into(),
            fields: fields.iter().map(|f| Rc::from(*f)).collect(),
            extra: vec![],
        }
    }
}

/// Tuples with named members, found by the tuple itself: a tuple of the
/// same elements made elsewhere has none, as in Python, and slicing or
/// adding one gives a plain tuple.
#[derive(Default)]
pub(crate) struct NamedTuples {
    /// By the address of the tuple's elements, which stays the tuple's
    /// while it lives; the tuple itself is held weakly, so a named tuple
    /// lives no longer than it would otherwise.
    tuples: HashMap<usize, (Weak<[Value]>, Rc<Shape>)>,
    /// How many there were when those no longer alive were last let go.
    kept: usize,
}

impl NamedTuples {
    /// A tuple of `items`, named as `shape` says.
    pub(crate) fn make(&mut self, items: Vec<Value>, shape: Rc<Shape>) -> Value {
        let tuple: Rc<[Value]> = items.into();
        if self.tuples.len() >= 2 * self.kept.max(64) {
            self.tuples.retain(|_, (t, _)| t.strong_count() > 0);
            self.kept = self.tuples.len();
        }
        self.tuples
            .insert(address(&tuple), (Rc::downgrade(&tuple), shape));
        Value::Tuple(tuple)
    }

    /// The shape of `tuple`, when it is a named tuple.
    pub(crate) fn shape(&self, tuple: &Rc<[Value]>) -> Option<Rc<Shape>> {
        let (held, shape) = self.tuples.get(&address(tuple))?;
        // The address may be another's, of a tuple since let go.
        let held = held.upgrade()?;
        Rc::ptr_eq(&held, tuple).then(|| shape.clone())
    }

    /// The member `name` of `tuple`, when it is a named tuple with one.
    pub(crate) fn member(&self, tuple: &Rc<[Value]>, name: &str) -> Option<Value> {
        let shape = self.shape(tuple)?;
        if let Some(at) = shape.fields.iter().position(|f| &**f == name) {
            return tuple.get(at).cloned();
        }
        if let Some((_, v)) = shape.extra.iter().find(|(n, _)| &**n == name) {
            return Some(v.clone());
        }
        let receiver = Value::Tuple(tuple.clone());
        match name {
            "_fields" => Some(fields(&shape)),
            "_asdict" => {
                let shape = shape.clone();
                Some(method(name, &receiver, move |_, r, _| {
                    let Value::Tuple(t) = r else { unreachable!() };
                    let mut m = Map::new();
                    for (f, v) in shape.fields.iter().zip(t.iter()) {
                        m.insert_str(f, v.clone());
                    }
                    Ok(Value::map(m))
                }))
            }
            "_replace" => {
                let shape = shape.clone();
                Some(method(name, &receiver, move |i, r, a| {
                    let Value::Tuple(t) = r else { unreachable!() };
                    let mut items = t.to_vec();
                    for (k, v) in a.keywords {
                        let Some(at) = shape.fields.iter().position(|f| *f == k) else {
                            return Err(fail(
                                i,
                                ErrorKind::Value,
                                format!("got unexpected field names: ['{k}']"),
                            ));
                        };
                        items[at] = v;
                    }
                    make(i, items, shape.clone())
                }))
            }
            _ => None,
        }
    }
}

fn fields(shape: &Shape) -> Value {
    Value::tuple(shape.fields.iter().map(|f| Value::Str(f.clone())).collect())
}

fn address(tuple: &Rc<[Value]>) -> usize {
    Rc::as_ptr(tuple).cast::<Value>() as usize
}

/// A named tuple of `items`, made through the running host.
pub(crate) fn make(i: &mut Interpreter, items: Vec<Value>, shape: Rc<Shape>) -> Outcome {
    match i.host_as::<PythonHost>() {
        Some(host) => Ok(host.named.make(items, shape)),
        None => Err(fail(
            i,
            ErrorKind::Type,
            "named tuples need the Python host",
        )),
    }
}

/// `collections.namedtuple(typename, field_names, *, defaults=None)`: the
/// function that makes tuples of that kind from positional or keyword
/// arguments.
pub(crate) fn namedtuple(i: &mut Interpreter, a: Arguments) -> Outcome {
    let Some(typename) = a.get(0, "typename").cloned() else {
        return Err(fail(i, ErrorKind::Type, "missing argument typename"));
    };
    let typename = text(i, &typename)?;
    let Some(names) = a.get(1, "field_names").cloned() else {
        return Err(fail(i, ErrorKind::Type, "missing argument field_names"));
    };
    let fields: Vec<Rc<str>> = match &names {
        Value::Str(s) => s
            .replace(',', " ")
            .split_whitespace()
            .map(Rc::from)
            .collect(),
        other => {
            let mut out = vec![];
            for v in i.elements(other)? {
                out.push(text(i, &v)?);
            }
            out
        }
    };
    let defaults = match a.keyword("defaults") {
        None | Some(Value::None) => vec![],
        Some(d) => i.elements(&d.clone())?,
    };
    if defaults.len() > fields.len() {
        return Err(fail(
            i,
            ErrorKind::Type,
            "got more default values than field names",
        ));
    }
    let shape = Rc::new(Shape {
        name: typename.clone(),
        fields: fields.into(),
        extra: vec![],
    });
    Ok(native(&typename, move |i, a| {
        let count = shape.fields.len();
        if a.positional.len() > count {
            return Err(fail(
                i,
                ErrorKind::Type,
                format!(
                    "{}() takes {count} positional arguments but {} were given",
                    shape.name,
                    a.positional.len()
                ),
            ));
        }
        let mut items: Vec<Option<Value>> = a.positional.iter().cloned().map(Some).collect();
        items.resize(count, None);
        for (k, v) in a.keywords {
            match shape.fields.iter().position(|f| *f == k) {
                Some(at) if items[at].is_none() => items[at] = Some(v),
                Some(_) => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        format!("{}() got multiple values for argument '{k}'", shape.name),
                    ));
                }
                None => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        format!("{}() got an unexpected keyword argument '{k}'", shape.name),
                    ));
                }
            }
        }
        let first_default = count - defaults.len();
        let mut out = Vec::with_capacity(count);
        for (at, item) in items.into_iter().enumerate() {
            match item {
                Some(v) => out.push(v),
                None if at >= first_default => out.push(defaults[at - first_default].clone()),
                None => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        format!(
                            "{}() missing required argument: '{}'",
                            shape.name, shape.fields[at]
                        ),
                    ));
                }
            }
        }
        make(i, out, shape.clone())
    }))
}
