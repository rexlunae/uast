//! Named tuples: tuples whose elements also have names, as
//! `sys.version_info`, `os.stat` results and `collections.namedtuple`'s
//! give them. Only `namedtuple`'s kinds have `_fields`, `_asdict` and
//! `_replace`, and a type of their own.

use crate::library::helpers::{Outcome, fail, method, native, text};
pub(crate) use crate::library::named_tuple_shape::Shape;
use crate::library::python_host::PythonHost;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use uast_eval::{Arguments, ErrorKind, Interpreter, Map, Native, Value};

/// The function that made a named tuple's kind, for `namedtuple`'s.
type Factory = Option<Rc<Native>>;

/// A named tuple, held weakly, with its shape and the function that made
/// its kind.
type Entry = (Weak<[Value]>, Rc<Shape>, Factory);

/// Tuples with named members, found by the tuple itself: a tuple of the
/// same elements made elsewhere has none, as in Python, and slicing or
/// adding one gives a plain tuple.
#[derive(Default)]
pub(crate) struct NamedTuples {
    /// By the address of the tuple's elements, which stays the tuple's
    /// while it lives; the tuple itself is held weakly, so a named tuple
    /// lives no longer than it would otherwise.
    /// With each, the function that made its kind, for `namedtuple`'s:
    /// held as long as one of its tuples lives, as Python's type is.
    tuples: HashMap<usize, Entry>,
    /// How many there were when those no longer alive were last let go.
    kept: usize,
}

impl NamedTuples {
    /// A tuple of `items`, named as `shape` says; `factory` is the function
    /// that made it, for `namedtuple`'s kinds.
    pub(crate) fn make(
        &mut self,
        items: Vec<Value>,
        shape: Rc<Shape>,
        factory: Option<Rc<Native>>,
    ) -> Value {
        let tuple: Rc<[Value]> = items.into();
        if self.tuples.len() >= 2 * self.kept.max(64) {
            self.tuples.retain(|_, (t, _, _)| t.strong_count() > 0);
            self.kept = self.tuples.len();
        }
        self.tuples
            .insert(address(&tuple), (Rc::downgrade(&tuple), shape, factory));
        Value::Tuple(tuple)
    }

    /// The shape of `tuple` and the function that made its kind, when it is
    /// a named tuple.
    pub(crate) fn entry(&self, tuple: &Rc<[Value]>) -> Option<(Rc<Shape>, Factory)> {
        let (held, shape, factory) = self.tuples.get(&address(tuple))?;
        // The address may be another's, of a tuple since let go.
        let held = held.upgrade()?;
        Rc::ptr_eq(&held, tuple).then(|| (shape.clone(), factory.clone()))
    }

    /// The shape of `tuple`, when it is a named tuple.
    pub(crate) fn shape(&self, tuple: &Rc<[Value]>) -> Option<Rc<Shape>> {
        self.entry(tuple).map(|(shape, _)| shape)
    }

    /// The member `name` of `tuple`, when it is a named tuple with one.
    pub(crate) fn member(&self, tuple: &Rc<[Value]>, name: &str) -> Option<Value> {
        let (shape, factory) = self.entry(tuple)?;
        if let Some((_, v)) = shape.extra.iter().find(|(n, _)| &**n == name) {
            return Some(v.clone());
        }
        if let Some(at) = shape.fields.iter().position(|f| &**f == name) {
            return tuple.get(at).cloned();
        }
        // The library's own (a version, a stat result) have no more.
        let factory = factory?;
        let receiver = Value::Tuple(tuple.clone());
        match name {
            "_fields" => Some(fields(&shape)),
            "_asdict" => {
                let shape = shape.clone();
                Some(method(name, &receiver, move |_, r, _| {
                    let Value::Tuple(t) = r else { unreachable!() };
                    let mut m = Map::data();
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
                    if !a.positional.is_empty() {
                        return Err(fail(
                            i,
                            ErrorKind::Type,
                            "_replace() takes only keyword arguments",
                        ));
                    }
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
                    make(i, items, shape.clone(), Some(factory.clone()))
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
pub(crate) fn make(
    i: &mut Interpreter,
    items: Vec<Value>,
    shape: Rc<Shape>,
    factory: Option<Rc<Native>>,
) -> Outcome {
    match i.host_as::<PythonHost>() {
        Some(host) => Ok(host.named.make(items, shape, factory)),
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
    let fields = checked_fields(
        i,
        &typename,
        fields,
        a.keyword("rename").is_some_and(Value::truthy),
    )?;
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
    let field_values = Value::tuple(fields.iter().map(|f| Value::Str(f.clone())).collect());
    // The defaults as `_field_defaults` shows them (a map a program may
    // change), and as the type's own constructor keeps them, for the class
    // the type stands for as a base.
    let mut field_defaults = Map::data();
    let mut kept_defaults = Map::data();
    for (f, d) in fields[fields.len() - defaults.len()..]
        .iter()
        .zip(&defaults)
    {
        field_defaults.insert_str(f, d.clone());
        kept_defaults.insert_str(f, d.clone());
    }
    let kept_defaults = Value::map(kept_defaults);
    let shape = Rc::new(Shape {
        name: typename.clone(),
        fields: fields.into(),
        extra: vec![],
    });
    // The function knows itself weakly, to give its tuples (which hold it).
    let itself: Rc<RefCell<Option<Weak<Native>>>> = Rc::default();
    let known = itself.clone();
    let factory = native(&typename, move |i, a| {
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
        let factory = known.borrow().as_ref().and_then(Weak::upgrade);
        make(i, out, shape.clone(), factory)
    });
    if let Value::Native(n) = &factory {
        itself.replace(Some(Rc::downgrade(n)));
        let made = Rc::downgrade(n);
        let mut members = n.fields.borrow_mut();
        members.insert_str(MADE, Value::Bool(true));
        members.insert_str("_fields", field_values.clone());
        let field_defaults = Value::map(field_defaults);
        members.insert_str("_field_defaults", field_defaults.clone());
        // As a base (`class P(namedtuple("P", "x y")):`), the type stands
        // for a class deriving from tuple with the same fields, which the
        // class can add to and whose `__new__` it can call through super.
        // It is made once, and kept as the type's `$base`, so that every
        // class deriving from the type shares it, and isinstance and
        // issubclass count them as the type's.
        let name = Value::Str(typename.clone());
        let base_of = Rc::downgrade(n);
        members.insert_str(
            "__mro_entries__",
            native("__mro_entries__", move |i, _| {
                let factory = base_of.upgrade();
                if let Some(base) = factory
                    .as_ref()
                    .and_then(|f| f.fields.borrow().get_str(BASE))
                {
                    return Ok(Value::tuple(vec![base]));
                }
                let collections = i.import("collections")?;
                let make = i.member(&collections, "_namedtuple_base")?;
                let class = i.call(
                    &make,
                    Arguments::new(vec![
                        name.clone(),
                        field_values.clone(),
                        kept_defaults.clone(),
                    ]),
                )?;
                if let Some(factory) = factory {
                    factory.fields.borrow_mut().insert_str(BASE, class.clone());
                }
                Ok(Value::tuple(vec![class]))
            }),
        );
        // `_make(iterable)`: a tuple of the kind from the iterable's values.
        members.insert_str(
            "_make",
            native("_make", move |i, a| {
                let source = crate::library::helpers::arg(i, &a, 0, "iterable")?;
                let items = i.elements(&source)?;
                let Some(factory) = made.upgrade() else {
                    return Err(fail(i, ErrorKind::Type, "the named tuple type is gone"));
                };
                i.call(&Value::Native(factory), Arguments::new(items))
            }),
        );
    }
    Ok(factory)
}

/// Python's keywords, which no field may be named.
const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

fn identifier(name: &str) -> bool {
    crate::library::helpers::identifier(name) && !KEYWORDS.contains(&name)
}

/// `fields` as `namedtuple` takes them: each an identifier, not a keyword,
/// not starting with `_`, and not given twice. With `rename`, a field that
/// is not is named `_` and its position instead, as Python does.
fn checked_fields(
    i: &mut Interpreter,
    typename: &str,
    fields: Vec<Rc<str>>,
    rename: bool,
) -> Result<Vec<Rc<str>>, uast_eval::Exception> {
    if !identifier(typename) {
        return Err(fail(
            i,
            ErrorKind::Value,
            format!("Type names and field names must be valid identifiers: '{typename}'"),
        ));
    }
    let mut out: Vec<Rc<str>> = Vec::with_capacity(fields.len());
    for (at, field) in fields.into_iter().enumerate() {
        let bad = !identifier(&field) || field.starts_with('_') || out.contains(&field);
        if bad && rename {
            out.push(format!("_{at}").into());
            continue;
        }
        if !identifier(&field) {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Type names and field names must be valid identifiers: '{field}'"),
            ));
        }
        if field.starts_with('_') {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Field names cannot start with an underscore: '{field}'"),
            ));
        }
        if out.contains(&field) {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Encountered duplicate field name: '{field}'"),
            ));
        }
        out.push(field);
    }
    Ok(out)
}

/// The function that made `v`, when `v` is a named tuple of a kind
/// `collections.namedtuple` made: its type.
pub(crate) fn factory_of(i: &mut Interpreter, v: &Value) -> Option<Rc<Native>> {
    let Value::Tuple(t) = v else { return None };
    i.host_as::<PythonHost>()?.named.entry(t)?.1
}

/// Whether `v` is a named tuple of the kind `class` makes (or one of the
/// kinds, for a tuple of classes).
pub(crate) fn instance_of(i: &mut Interpreter, v: &Value, class: &Value) -> bool {
    match class {
        Value::Tuple(classes) => classes.iter().any(|c| instance_of(i, v, c)),
        Value::Native(n) => {
            factory_of(i, v).is_some_and(|f| Rc::ptr_eq(&f, n))
                || matches!(v, Value::Object(o) if derives_from_type(&Value::Class(o.class.clone()), n))
        }
        _ => false,
    }
}

/// Where a named tuple type keeps the class it stands for as a base.
const BASE: &str = "$base";

/// Where a named tuple type says that it is one.
const MADE: &str = "$namedtuple";

/// Whether the function `n` is a named tuple type, which has the name the
/// program gave it: one called `type` or `int` is not Python's own.
pub(crate) fn is_type(n: &Native) -> bool {
    n.fields
        .try_borrow()
        .is_ok_and(|fields| fields.has_str(MADE))
}

/// Whether `class` derives from the named tuple type `n`, through the class
/// the type stood for as a base.
pub(crate) fn derives_from_type(class: &Value, n: &Native) -> bool {
    match (class, n.fields.borrow().get_str(BASE)) {
        (Value::Class(c), Some(Value::Class(base))) => c.derives(&base),
        _ => false,
    }
}
