//! Python's built-in functions and types.

use crate::library::exception_family::ExceptionFamily;
use crate::library::exceptions::Exceptions;
use crate::library::file_mode::FileMode;
use crate::library::file_opening::FileOpening;
use crate::library::format::{format_value, interpolate, is_exception, py_ascii, py_repr, py_str};
use crate::library::helpers::{Outcome, arg, fail, float, integer, native, opt, text};
use crate::library::line_endings::LineEndings;
use crate::library::modules::os_error;
use crate::library::py_file::PyFile;
use crate::library::py_iter::PyIter;
use crate::library::py_set::PySet;
use crate::library::python_host::PythonHost;
use crate::library::struct_iter::StructIter;
use crate::library::super_proxy::SuperProxy;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{
    Arguments, Class, ErrorKind, Exception, Fault, Interpreter, Map, Native, Steps, Value,
};
use uast_semantic::BinaryOp;

pub(crate) fn builtins(exceptions: &Exceptions) -> Map {
    let mut m = Map::new();
    for (name, class) in &exceptions.classes {
        m.insert_str(name, Value::Class(class.clone()));
    }
    let mut object_members = Map::new();
    // `object.__new__(cls)`: an object of `cls` whose `__init__` has not run.
    object_members.insert_str(
        "__new__",
        native("__new__", |i, a| match arg(i, &a, 0, "cls")? {
            Value::Class(class) => Ok(i.allocate(&class)),
            other => Err(fail(
                i,
                ErrorKind::Type,
                format!("object.__new__(X): X is not a type ({})", other.kind_name()),
            )),
        }),
    );
    // What every object has unless its class says otherwise, for code
    // that names `object`'s own (`object.__hash__`, `object.__setattr__`).
    object_members.insert_str(
        "__hash__",
        Native::method("__hash__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            Ok(Value::Int(this.identity()))
        }),
    );
    object_members.insert_str(
        "__eq__",
        Native::method("__eq__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            let other = arg(i, &a, 1, "other")?;
            Ok(if this.same(&other) {
                Value::Bool(true)
            } else {
                i.host().global("NotImplemented").unwrap_or(Value::None)
            })
        }),
    );
    object_members.insert_str(
        "__setattr__",
        Native::method("__setattr__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            let name = arg(i, &a, 1, "name")?;
            let name = text(i, &name)?;
            let value = arg(i, &a, 2, "value")?;
            i.set_member(&this, &name, value)?;
            Ok(Value::None)
        }),
    );
    object_members.insert_str(
        "__getattribute__",
        Native::method("__getattribute__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            let name = arg(i, &a, 1, "name")?;
            let name = text(i, &name)?;
            // What the object has, and no more: `__getattr__` is asked by
            // whoever reads the member, after this has failed, and may
            // itself read through here.
            i.own_member(&this, &name)
        }),
    );
    object_members.insert_str(
        "__delattr__",
        Native::method("__delattr__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            let name = arg(i, &a, 1, "name")?;
            if let Value::Object(o) = &this {
                o.fields.borrow_mut().remove(&name).ok();
            }
            Ok(Value::None)
        }),
    );
    object_members.insert_str(
        "__repr__",
        Native::method("__repr__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            let name = match &this {
                Value::Object(o) => o.class.name.to_string(),
                other => other.kind_name().to_string(),
            };
            Ok(Value::str(format!("<{name} object>")))
        }),
    );
    object_members.insert_str(
        "__str__",
        // As Python's: the object's repr.
        Native::method("__str__", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            Ok(Value::str(py_repr(i, &this)?))
        }),
    );
    // `object.__init__(self)`: nothing to set up, for `super().__init__()`
    // reaching the root of a class tree.
    object_members.insert_str(
        "__init__",
        Native::method("__init__", |_, _| Ok(Value::None)),
    );
    object_members.insert_str(
        "__init_subclass__",
        Native::class_method("__init_subclass__", |_, _| Ok(Value::None)),
    );
    m.insert_str(
        "object",
        Value::Class(Rc::new(Class {
            name: "object".into(),
            bases: vec![],
            members: RefCell::new(object_members),
            constructor: "__init__".into(),
            resolution: Default::default(),
        })),
    );
    // `type` as a class, for metaclasses to derive from.
    let mut type_members = Map::new();
    type_members.insert_str("__new__", native("__new__", type_new));
    // type.__init__(cls, name, bases, namespace) does nothing more than
    // __new__ did, for a metaclass's __init__ to call through super().
    type_members.insert_str("__init__", native("__init__", |_, _| Ok(Value::None)));
    // type.__call__(cls, *args, **kwargs): the object of cls, made and
    // constructed whatever cls's metaclass's own __call__ would do.
    type_members.insert_str(
        "__call__",
        native("__call__", |i, a| {
            let mut a = a;
            if a.positional.is_empty() {
                return Err(fail(i, ErrorKind::Type, "type.__call__() needs a class"));
            }
            let Value::Class(class) = a.positional.remove(0) else {
                return Err(fail(i, ErrorKind::Type, "type.__call__() needs a class"));
            };
            i.construct(&class, a)
        }),
    );
    m.insert_str(
        "$type",
        Value::Class(Rc::new(Class {
            name: "type".into(),
            bases: vec![],
            members: RefCell::new(type_members),
            constructor: "__init__".into(),
            resolution: Default::default(),
        })),
    );
    m.insert_str("$bases", native("$bases", bases));
    // What `locals()` gives for a name not bound yet, which it leaves out.
    m.insert_str("$unbound", Value::Opaque(Rc::new(Unbound)));
    m.insert_str(
        "$locals",
        native("$locals", |i, a| {
            let snapshot = arg(i, &a, 0, "names")?;
            Ok(Value::map(bound(&snapshot)))
        }),
    );
    m.insert_str(
        "$class_locals_sync",
        native("$class_locals_sync", |i, a| {
            let held = arg(i, &a, 0, "held")?;
            let snapshot = arg(i, &a, 1, "names")?;
            let (Some(given), Some(seen)) = (held_map(&held, 0), held_map(&held, 1)) else {
                return Err(fail(
                    i,
                    ErrorKind::Runtime,
                    "locals() without its namespace",
                ));
            };
            for (k, v) in bound(&snapshot).iter() {
                given.borrow_mut().insert(k.clone(), v.clone()).ok();
                seen.borrow_mut().insert(k.clone(), v.clone()).ok();
            }
            Ok(Value::Map(given))
        }),
    );
    m.insert_str("$class_locals", native("$class_locals", class_locals));
    m.insert_str("$class_own", native("$class_own", class_own));
    crate::library::match_builtins::insert(&mut m);
    m.insert_str("$made_class", native("$made_class", made_class));
    crate::library::generators::natives(&mut m);
    crate::library::exec_module::natives(&mut m);
    // Complex numbers are not values here: the type exists for tests
    // like isinstance(x, complex), which nothing passes, and making one is
    // an error.
    let mut complex_members = Map::new();
    complex_members.insert_str(
        "__init__",
        Native::method("__init__", |i, _| {
            Err(fail(
                i,
                ErrorKind::Unsupported,
                "complex numbers are not supported",
            ))
        }),
    );
    m.insert_str(
        "complex",
        Value::Class(Rc::new(Class {
            name: "complex".into(),
            bases: vec![],
            members: RefCell::new(complex_members),
            constructor: "__init__".into(),
            resolution: Default::default(),
        })),
    );
    m.insert_str(
        "slice",
        native("slice", |i, a| {
            let given: Vec<Value> = a.positional.clone();
            let (start, stop, step) = match given.as_slice() {
                [stop] => (Value::None, stop.clone(), Value::None),
                [start, stop] => (start.clone(), stop.clone(), Value::None),
                [start, stop, step] => (start.clone(), stop.clone(), step.clone()),
                _ => {
                    return Err(fail(i, ErrorKind::Type, "slice expected 1 to 3 arguments"));
                }
            };
            Ok(Value::Opaque(Rc::new(uast_eval::SliceValue {
                start,
                stop,
                step,
            })))
        }),
    );
    m.insert_str("__debug__", Value::Bool(true));
    m.insert_str("None", Value::None);
    m.insert_str("Ellipsis", Value::str("Ellipsis"));
    m.insert_str(
        "NotImplemented",
        Value::Opaque(Rc::new(crate::library::not_implemented::NotImplemented)),
    );
    m.insert_str(
        "str",
        native("str", |i, a| {
            let Some(v) = a.get(0, "object") else {
                return Ok(Value::str(""));
            };
            // With an encoding or what to do with errors, the object is
            // bytes to decode.
            if a.get(1, "encoding").is_some() || a.get(2, "errors").is_some() {
                return decoded(i, v, &a);
            }
            Ok(Value::str(py_str(i, v)?))
        }),
    );
    m.insert_str(
        "bytes",
        native("bytes", crate::library::bytes_methods::construct),
    );
    m.insert_str(
        "repr",
        native("repr", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            Ok(Value::str(py_repr(i, &v)?))
        }),
    );
    m.insert_str(
        "ascii",
        native("ascii", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            Ok(Value::str(py_ascii(i, &v)?))
        }),
    );
    m.insert_str("int", native("int", int));
    m.insert_str(
        "float",
        native("float", |i, a| {
            let Some(v) = a.positional.first() else {
                return Ok(Value::Float(0.0));
            };
            if let Value::Str(s) = v {
                let t = s.trim().to_ascii_lowercase();
                let parsed = match t.as_str() {
                    "inf" | "+inf" | "infinity" => Some(f64::INFINITY),
                    "-inf" | "-infinity" => Some(f64::NEG_INFINITY),
                    "nan" => Some(f64::NAN),
                    _ => t.replace('_', "").parse().ok(),
                };
                return parsed.map(Value::Float).ok_or_else(|| {
                    fail(
                        i,
                        ErrorKind::Value,
                        format!(
                            "could not convert string to float: {}",
                            crate::library::format::quote(s)
                        ),
                    )
                });
            }
            Ok(Value::Float(float(i, v)?))
        }),
    );
    m.insert_str(
        "bool",
        native("bool", |i, a| {
            Ok(Value::Bool(match a.positional.first() {
                Some(v) => i.truth(v)?,
                None => false,
            }))
        }),
    );
    m.insert_str(
        "list",
        native("list", |i, a| {
            Ok(Value::list(match a.positional.first() {
                Some(v) => i.elements(v)?,
                None => vec![],
            }))
        }),
    );
    m.insert_str(
        "tuple",
        native("tuple", |i, a| {
            Ok(Value::tuple(match a.positional.first() {
                Some(v) => i.elements(v)?,
                None => vec![],
            }))
        }),
    );
    m.insert_str("set", native("set", |i, a| set(i, &a, false)));
    m.insert_str("frozenset", native("frozenset", |i, a| set(i, &a, true)));
    m.insert_str("dict", native("dict", dict));
    m.insert_str(
        "type",
        native("type", |i, a| {
            if a.positional.len() == 3 {
                return type_new(i, a);
            }
            let v = arg(i, &a, 0, "object")?;
            Ok(type_of(i, &v))
        }),
    );
    m.insert_str(
        "len",
        native("len", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            if let Value::Object(o) = &v
                && let Some(f @ Value::Function(_)) = o.class.member("__len__")
            {
                return i.call(&f, Arguments::new(vec![v.clone()]));
            }
            Ok(Value::Int(i.length(&v)? as i128))
        }),
    );
    m.insert_str("print", native("print", print));
    m.insert_str("range", native("range", range));
    m.insert_str(
        "enumerate",
        native("enumerate", |i, a| {
            let it = arg(i, &a, 0, "iterable")?;
            let start = match opt(&a, 1, "start") {
                Some(s) => integer(i, &s)?,
                None => 0,
            };
            let items = i.elements(&it)?;
            Ok(Value::list(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(n, v)| Value::tuple(vec![Value::Int(start + n as i128), v]))
                    .collect(),
            ))
        }),
    );
    m.insert_str(
        "zip",
        native("zip", |i, a| {
            let mut columns = vec![];
            for v in &a.positional {
                columns.push(i.elements(v)?);
            }
            let rows = columns.iter().map(Vec::len).min().unwrap_or(0);
            Ok(Value::list(
                (0..rows)
                    .map(|r| Value::tuple(columns.iter().map(|c| c[r].clone()).collect()))
                    .collect(),
            ))
        }),
    );
    m.insert_str(
        "map",
        native("map", |i, a| {
            if a.positional.len() < 2 {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    "map() must have at least two arguments.",
                ));
            }
            let f = arg(i, &a, 0, "function")?;
            let mut columns = vec![];
            for v in &a.positional[1..] {
                columns.push(i.elements(v)?);
            }
            let rows = columns.iter().map(Vec::len).min().unwrap_or(0);
            let mut out = Vec::with_capacity(rows);
            for r in 0..rows {
                let args = columns.iter().map(|c| c[r].clone()).collect();
                out.push(i.call(&f, Arguments::new(args))?);
            }
            Ok(Value::list(out))
        }),
    );
    m.insert_str(
        "filter",
        native("filter", |i, a| {
            let f = arg(i, &a, 0, "function")?;
            let it = arg(i, &a, 1, "iterable")?;
            let mut out = vec![];
            for v in i.elements(&it)? {
                let tested = match &f {
                    Value::None => v.clone(),
                    f => i.call(f, Arguments::new(vec![v.clone()]))?,
                };
                let keep = i.truth(&tested)?;
                if keep {
                    out.push(v);
                }
            }
            Ok(Value::list(out))
        }),
    );
    m.insert_str(
        "sorted",
        native("sorted", |i, a| {
            let it = arg(i, &a, 0, "iterable")?;
            let items = i.elements(&it)?;
            let sorted = sort(
                i,
                items,
                a.keyword("key").cloned(),
                a.keyword("reverse").is_some_and(Value::truthy),
            )?;
            Ok(Value::list(sorted))
        }),
    );
    m.insert_str(
        "reversed",
        native("reversed", |i, a| {
            let it = arg(i, &a, 0, "sequence")?;
            let mut items = i.elements(&it)?;
            items.reverse();
            Ok(Value::list(items))
        }),
    );
    m.insert_str(
        "sum",
        native("sum", |i, a| {
            let it = arg(i, &a, 0, "iterable")?;
            let mut total = opt(&a, 1, "start").unwrap_or(Value::Int(0));
            for v in i.elements(&it)? {
                total = i.binary(BinaryOp::Add, &total, &v)?;
            }
            Ok(total)
        }),
    );
    m.insert_str("min", native("min", |i, a| extreme(i, a, false)));
    m.insert_str("max", native("max", |i, a| extreme(i, a, true)));
    m.insert_str(
        "any",
        native("any", |i, a| {
            let it = arg(i, &a, 0, "iterable")?;
            for v in i.elements(&it)? {
                if i.truth(&v)? {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }),
    );
    m.insert_str(
        "all",
        native("all", |i, a| {
            let it = arg(i, &a, 0, "iterable")?;
            for v in i.elements(&it)? {
                if !i.truth(&v)? {
                    return Ok(Value::Bool(false));
                }
            }
            Ok(Value::Bool(true))
        }),
    );
    m.insert_str(
        "abs",
        native("abs", |i, a| {
            Ok(match arg(i, &a, 0, "x")? {
                Value::Int(n) => Value::Int(n.abs()),
                Value::Bool(b) => Value::Int(i128::from(b)),
                Value::Float(f) => Value::Float(f.abs()),
                other => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        format!("abs of a {}", other.kind_name()),
                    ));
                }
            })
        }),
    );
    m.insert_str(
        "round",
        native("round", |i, a| {
            let x = arg(i, &a, 0, "number")?;
            let digits = opt(&a, 1, "ndigits");
            if let (Value::Int(_), _) = (&x, &digits) {
                return Ok(x);
            }
            let f = float(i, &x)?;
            match digits {
                None => Ok(Value::Int(round_half_even(f) as i128)),
                Some(d) => {
                    let d = integer(i, &d)? as i32;
                    let scale = 10f64.powi(d);
                    Ok(Value::Float(round_half_even(f * scale) / scale))
                }
            }
        }),
    );
    m.insert_str(
        "divmod",
        native("divmod", |i, a| {
            let x = arg(i, &a, 0, "a")?;
            let y = arg(i, &a, 1, "b")?;
            let q = i.binary(BinaryOp::FloorDivide, &x, &y)?;
            let r = i.binary(BinaryOp::Modulo, &x, &y)?;
            Ok(Value::tuple(vec![q, r]))
        }),
    );
    m.insert_str(
        "pow",
        native("pow", |i, a| {
            let x = arg(i, &a, 0, "base")?;
            let y = arg(i, &a, 1, "exp")?;
            match opt(&a, 2, "mod") {
                Some(m) => modular_power(i, &x, &y, &m),
                None => i.binary(BinaryOp::Power, &x, &y),
            }
        }),
    );
    for (name, radix) in [("hex", 16u32), ("oct", 8), ("bin", 2)] {
        m.insert_str(
            name,
            native(name, move |i, a| {
                let n = arg(i, &a, 0, "number")?;
                let n = integer(i, &n)?;
                let digits = match radix {
                    16 => format!("{:x}", n.unsigned_abs()),
                    8 => format!("{:o}", n.unsigned_abs()),
                    _ => format!("{:b}", n.unsigned_abs()),
                };
                let prefix = match radix {
                    16 => "0x",
                    8 => "0o",
                    _ => "0b",
                };
                Ok(Value::str(format!(
                    "{}{prefix}{digits}",
                    if n < 0 { "-" } else { "" }
                )))
            }),
        );
    }
    m.insert_str(
        "ord",
        native("ord", |i, a| {
            let s = arg(i, &a, 0, "c")?;
            if let Value::Bytes(b) = &s {
                return match **b {
                    [b] => Ok(Value::Int(b.into())),
                    _ => Err(fail(i, ErrorKind::Type, "ord() expected a character")),
                };
            }
            let s = text(i, &s)?;
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Ok(Value::Int(c as i128)),
                _ => Err(fail(i, ErrorKind::Type, "ord() expected a character")),
            }
        }),
    );
    m.insert_str(
        "chr",
        native("chr", |i, a| {
            let n = arg(i, &a, 0, "i")?;
            let n = integer(i, &n)?;
            match u32::try_from(n).ok().and_then(char::from_u32) {
                Some(c) => Ok(Value::str(c.to_string())),
                None => Err(fail(i, ErrorKind::Value, "chr() arg not in range")),
            }
        }),
    );
    m.insert_str(
        "hash",
        native("hash", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            python_hash(i, &v)
        }),
    );
    m.insert_str(
        "id",
        native("id", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            Ok(Value::Int(v.identity()))
        }),
    );
    m.insert_str(
        "iter",
        native("iter", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            // iter(callable, sentinel): calls until the sentinel comes back.
            if let Some(sentinel) = a.positional.get(1).cloned() {
                if !callable(&v) {
                    return Err(raise(
                        i,
                        "TypeError",
                        vec![Value::str("iter(v, w): v must be callable")],
                    ));
                }
                let module = i.import("_sequence_iteration")?;
                let class = i.member(&module, "CallableIterator")?;
                return i.call(&class, Arguments::new(vec![v, sentinel]));
            }
            if v.opaque::<PyIter>().is_some() || v.opaque::<StructIter>().is_some() {
                return Ok(v);
            }
            // An open file is its own iterator, over the lines it has left.
            if v.opaque::<PyFile>().is_some() {
                let own = i.member(&v, "__iter__")?;
                return i.call(&own, Arguments::default());
            }
            if let Some(lazy) = crate::library::generators::lazy_iterator(i, &v)? {
                return Ok(lazy);
            }
            Ok(Value::Opaque(Rc::new(PyIter {
                elements: i.elements(&v)?,
                next: RefCell::new(0),
            })))
        }),
    );
    m.insert_str(
        "next",
        native("next", |i, a| {
            let v = arg(i, &a, 0, "iterator")?;
            if let Some(generator) = crate::library::generators::generator_of(&v) {
                return crate::library::generators::next(
                    i,
                    &generator,
                    a.positional.get(1).cloned(),
                );
            }
            if let Value::Object(_) = &v {
                let mut steps = Steps::Iterator(v.clone());
                return match (i.step(&mut steps)?, a.positional.get(1)) {
                    (Some(value), _) => Ok(value),
                    (None, Some(default)) => Ok(default.clone()),
                    (None, None) => Err(raise(i, "StopIteration", vec![])),
                };
            }
            if let Some(records) = v.opaque::<StructIter>() {
                return match (records.next_record(), a.positional.get(1)) {
                    (Some(value), _) => Ok(value),
                    (None, Some(default)) => Ok(default.clone()),
                    (None, None) => Err(raise(i, "StopIteration", vec![])),
                };
            }
            // A file's next line, as its `__next__` gives it.
            if v.opaque::<PyFile>().is_some() {
                let next = i.member(&v, "__next__")?;
                return match (i.call(&next, Arguments::default()), a.positional.get(1)) {
                    (Err(e), Some(default)) if i.host().exhausted(&e.value) => Ok(default.clone()),
                    (line, _) => line,
                };
            }
            let Some(it) = v.opaque::<PyIter>() else {
                return Err(i.fault(Fault::Next { value: v }));
            };
            let mut at = it.next.borrow_mut();
            if let Some(value) = it.elements.get(*at) {
                *at += 1;
                return Ok(value.clone());
            }
            drop(at);
            match a.positional.get(1) {
                Some(default) => Ok(default.clone()),
                None => Err(raise(i, "StopIteration", vec![])),
            }
        }),
    );
    m.insert_str("open", native("open", open));
    m.insert_str(
        "isinstance",
        native("isinstance", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            let c = arg(i, &a, 1, "classinfo")?;
            Ok(Value::Bool(class_check(i, &v, &c, "__instancecheck__")?))
        }),
    );
    m.insert_str(
        "issubclass",
        native("issubclass", |i, a| {
            let c = arg(i, &a, 0, "class")?;
            let base = arg(i, &a, 1, "classinfo")?;
            Ok(Value::Bool(class_check(i, &c, &base, "__subclasscheck__")?))
        }),
    );
    m.insert_str(
        "callable",
        native("callable", |i, a| {
            let v = arg(i, &a, 0, "object")?;
            Ok(Value::Bool(callable(&v)))
        }),
    );
    m.insert_str(
        "getattr",
        native("getattr", |i, a| {
            let o = arg(i, &a, 0, "object")?;
            let n = arg(i, &a, 1, "name")?;
            let n = text(i, &n)?;
            match i.member(&o, &n) {
                Ok(v) => Ok(v),
                // Missing, by the host's account or the program's own
                // (`__getattr__` raising AttributeError).
                Err(e) if a.positional.len() > 2 && is_attribute_error(i, &e) => {
                    Ok(a.positional[2].clone())
                }
                Err(e) => Err(e),
            }
        }),
    );
    m.insert_str(
        "hasattr",
        native("hasattr", |i, a| {
            let o = arg(i, &a, 0, "object")?;
            let n = arg(i, &a, 1, "name")?;
            let n = text(i, &n)?;
            // Only a missing attribute is `False`: any other failure of
            // reading it is the caller's to see.
            match i.member(&o, &n) {
                Ok(_) => Ok(Value::Bool(true)),
                Err(e) if is_attribute_error(i, &e) => Ok(Value::Bool(false)),
                Err(e) => Err(e),
            }
        }),
    );
    m.insert_str(
        "setattr",
        native("setattr", |i, a| {
            let o = arg(i, &a, 0, "object")?;
            let n = arg(i, &a, 1, "name")?;
            let v = arg(i, &a, 2, "value")?;
            let n = text(i, &n)?;
            i.set_member(&o, &n, v)?;
            Ok(Value::None)
        }),
    );
    m.insert_str(
        "delattr",
        native("delattr", |i, a| {
            let o = arg(i, &a, 0, "object")?;
            let n = arg(i, &a, 1, "name")?;
            let name = text(i, &n)?;
            match &o {
                Value::Object(object) => {
                    // A property's deleter runs; one without says so.
                    if let Some(member) = object.class.member(&name)
                        && let Some(accessor) = member.opaque::<uast_eval::Accessor>()
                    {
                        let Some(delete) = accessor.delete.clone() else {
                            return Err(fail(
                                i,
                                ErrorKind::Attribute,
                                format!("property {name:?} has no deleter"),
                            ));
                        };
                        i.call(&delete, Arguments::new(vec![o.clone()]))?;
                        return Ok(Value::None);
                    }
                    if object
                        .fields
                        .borrow_mut()
                        .remove(&n)
                        .ok()
                        .flatten()
                        .is_none()
                    {
                        return Err(fail(
                            i,
                            ErrorKind::Attribute,
                            format!("'{}' object has no attribute '{name}'", object.class.name),
                        ));
                    }
                }
                Value::Class(class) => {
                    class.members.borrow_mut().remove(&n).ok();
                }
                Value::Map(map) => {
                    map.borrow_mut().remove(&n).ok();
                }
                other => {
                    return Err(fail(
                        i,
                        ErrorKind::Attribute,
                        format!("cannot delete from a {}", other.kind_name()),
                    ));
                }
            }
            Ok(Value::None)
        }),
    );
    m.insert_str(
        "dir",
        native("dir", |i, a| {
            // With nothing given, the names of the module running now (in a
            // function, the lowering gives its own names instead).
            if a.positional.is_empty() && a.keywords.is_empty() {
                let mut names: Vec<String> = i
                    .in_current_scope(|_, scope| scope.locals())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(name, _)| name.to_string())
                    .filter(|name| !name.starts_with('$'))
                    .collect();
                names.sort();
                return Ok(Value::list(names.into_iter().map(Value::str).collect()));
            }
            let o = arg(i, &a, 0, "object")?;
            let mut names: Vec<String> = Vec::new();
            let mut add = |map: &Map| {
                for key in map.keys() {
                    if let Value::Str(key) = key
                        && !key.starts_with('$')
                    {
                        names.push(key.to_string());
                    }
                }
            };
            fn add_class(class: &Class, add: &mut dyn FnMut(&Map)) {
                add(&class.members.borrow());
                for base in &class.bases {
                    add_class(base, add);
                }
            }
            match &o {
                Value::Object(object) => {
                    add(&object.fields.borrow());
                    add_class(&object.class, &mut add);
                }
                Value::Class(class) => add_class(class, &mut add),
                // A dictionary's keys are data, not attributes: what it
                // answers to are its methods.
                Value::Map(map) if map.borrow().is_data() => names.extend(
                    [
                        "clear",
                        "copy",
                        "get",
                        "items",
                        "keys",
                        "pop",
                        "popitem",
                        "setdefault",
                        "update",
                        "values",
                    ]
                    .map(String::from),
                ),
                Value::Map(map) => add(&map.borrow()),
                _ => {}
            }
            names.sort();
            names.dedup();
            Ok(Value::list(
                names.into_iter().map(|n| Value::str(&n)).collect(),
            ))
        }),
    );
    // locals() where the lowering cannot tell the names (source `exec` runs):
    // what the running scope holds.
    m.insert_str(
        "locals",
        native("locals", |i, a| {
            if !a.positional.is_empty() || !a.keywords.is_empty() {
                return Err(fail(i, ErrorKind::Type, "locals() takes no arguments"));
            }
            let mut out = Map::data();
            i.in_current_scope(|_, scope| {
                for (name, value) in scope.locals() {
                    if !name.starts_with('$') {
                        out.insert_str(&name, value);
                    }
                }
                // At module level it is the module's namespace: what is
                // set in it the module binds.
                if let Some(module) = scope.module_level() {
                    out.link(&module);
                }
            });
            Ok(Value::map(out))
        }),
    );
    // globals(): the running module's namespace, wherever in it the call
    // is; what is set in it the module binds, and what the module binds is
    // set in it.
    m.insert_str(
        "globals",
        native("globals", |i, a| {
            if !a.positional.is_empty() || !a.keywords.is_empty() {
                return Err(fail(i, ErrorKind::Type, "globals() takes no arguments"));
            }
            // The same map each time while it is held, kept in step with
            // the module's variables.
            Ok(i.module_namespace()
                .unwrap_or_else(|| Value::map(Map::new())))
        }),
    );
    // The built-in `dir`, which the lowering compares with what `dir` names.
    if let Some(dir) = m.get_str("dir") {
        m.insert_str("$dir", dir);
    }
    m.insert_str(
        "vars",
        native("vars", |i, a| {
            let o = arg(i, &a, 0, "object")?;
            Ok(match &o {
                // The object's own fields, shared, as its `__dict__` is.
                Value::Object(object) => {
                    object.fields.borrow_mut().make_data();
                    Value::Map(object.fields.clone())
                }
                Value::Class(class) => crate::library::members::class_dict(class),
                Value::Map(_) => o.clone(),
                other => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        format!("vars() of a {}", other.kind_name()),
                    ));
                }
            })
        }),
    );
    m.insert_str(
        "super",
        native("super", |i, a| {
            let class = arg(i, &a, 0, "type")?;
            let object = arg(i, &a, 1, "object")?;
            let Value::Class(class) = class else {
                return Err(fail(i, ErrorKind::Type, "super() needs a class"));
            };
            Ok(Value::Opaque(Rc::new(SuperProxy { class, object })))
        }),
    );
    m.insert_str(
        "staticmethod",
        native("staticmethod", |i, a| {
            let f = arg(i, &a, 0, "function")?;
            Ok(descriptor(
                Native::holding("staticmethod", f, |i, f, a| i.call(f, a)),
                "staticmethod",
            ))
        }),
    );
    m.insert_str(
        "classmethod",
        native("classmethod", |i, a| {
            let f = arg(i, &a, 0, "function")?;
            Ok(descriptor(
                Native::class_method_holding("classmethod", f, |i, f, a| i.call(f, a)),
                "classmethod",
            ))
        }),
    );
    m.insert_str(
        "property",
        native("property", |_, a| {
            let given = |at: usize, name: &str| match opt(&a, at, name) {
                Some(Value::None) | None => None,
                Some(v) => Some(v),
            };
            Ok(Value::Opaque(Rc::new(uast_eval::Accessor {
                get: given(0, "fget"),
                set: given(1, "fset"),
                delete: given(2, "fdel"),
                doc: opt(&a, 3, "doc").unwrap_or(Value::None),
            })))
        }),
    );
    m.insert_str(
        "format",
        native("format", |i, a| {
            let v = arg(i, &a, 0, "value")?;
            let spec = match opt(&a, 1, "format_spec") {
                Some(s) => text(i, &s)?.to_string(),
                None => String::new(),
            };
            Ok(Value::str(format_value(i, &v, &spec)?))
        }),
    );
    m.insert_str("exit", native("exit", exit));
    m.insert_str("quit", native("quit", exit));
    m.insert_str(
        "__import__",
        native("__import__", |i, a| {
            let n = arg(i, &a, 0, "name")?;
            let n = text(i, &n)?;
            // Each package on the way is imported and given its child.
            let module = import_dotted(i, &n)?;
            // Without names to take from it, the top package is given.
            let from = opt(&a, 3, "fromlist").unwrap_or(Value::None);
            if !i.truth(&from)?
                && let Some((top, _)) = n.split_once('.')
            {
                return i.import(top);
            }
            Ok(module)
        }),
    );
    // What the lowering calls.
    // Source `exec` runs: the names it assigns become variables of the
    // scope it runs in, without a value, unless they already are.
    m.insert_str(
        "$declare_missing",
        native("$declare_missing", |i, a| {
            i.in_current_scope(|_, scope| {
                for name in &a.positional {
                    if let Value::Str(name) = name
                        && !scope.holds(name)
                    {
                        scope.define(name, Value::None);
                        scope.unbind(name);
                    }
                }
            });
            Ok(Value::None)
        }),
    );
    m.insert_str(
        "$declare_global_missing",
        native("$declare_global_missing", |i, a| {
            if let Some(scope) = i.global_scope() {
                for name in &a.positional {
                    if let Value::Str(name) = name
                        && !scope.holds(name)
                    {
                        scope.define(name, Value::None);
                        scope.unbind(name);
                    }
                }
            }
            Ok(Value::None)
        }),
    );
    m.insert_str(
        "$unbind_outside",
        native("$unbind_outside", |i, a| {
            if let Some(Value::Str(name)) = a.positional.first()
                && i.in_current_scope(|_, scope| scope.unbind_outside_members(name)) == Some(false)
            {
                return Err(fail(i, ErrorKind::Name, format!("{name} is not defined")));
            }
            Ok(Value::None)
        }),
    );
    m.insert_str(
        "$unbind_global",
        native("$unbind_global", |i, a| {
            let name = match a.positional.first() {
                Some(Value::Str(name)) => name.clone(),
                _ => return Ok(Value::None),
            };
            match i.global_scope() {
                Some(scope) if scope.bound_here(&name) => scope.unbind(&name),
                _ => {
                    return Err(fail(i, ErrorKind::Name, format!("{name} is not defined")));
                }
            }
            Ok(Value::None)
        }),
    );
    m.insert_str(
        "$list",
        native("$list", |_, a| Ok(Value::list(a.positional))),
    );
    m.insert_str("$unpack", native("$unpack", unpack));
    m.insert_str(
        "$tuple",
        native("$tuple", |_, a| Ok(Value::tuple(a.positional))),
    );
    m.insert_str(
        "$dict",
        native("$dict", |i, a| {
            let mut out = Map::data();
            for v in &a.positional {
                merge(i, &mut out, v)?;
            }
            Ok(Value::map(out))
        }),
    );
    m.insert_str("$format", native("$format", |i, a| interpolate(i, &a)));
    m.insert_str("$enter", native("$enter", enter));
    m.insert_str(
        "$setslice",
        native("$setslice", |i, a| set_slice(i, &a, true)),
    );
    m.insert_str(
        "$delslice",
        native("$delslice", |i, a| set_slice(i, &a, false)),
    );
    // `%`: formatting with a string on the left, the remainder otherwise.
    m.insert_str(
        "$mod",
        native("$mod", |i, a| {
            let left = arg(i, &a, 0, "left")?;
            let right = arg(i, &a, 1, "right")?;
            match &left {
                Value::Str(template) => crate::library::format::percent(i, template, &right),
                Value::Bytes(template) => {
                    crate::library::format::percent_bytes(i, template, &right)
                }
                _ => i.binary(BinaryOp::Modulo, &left, &right),
            }
        }),
    );
    crate::library::in_place::insert(&mut m);
    m.insert_str(
        "$positive",
        native("$positive", |i, a| {
            let v = arg(i, &a, 0, "x")?;
            Ok(match v {
                Value::Bool(b) => Value::Int(i128::from(b)),
                v => v,
            })
        }),
    );
    m.insert_str(
        "$public",
        native("$public", |i, a| {
            let module = arg(i, &a, 0, "module")?;
            let Value::Map(map) = &module else {
                return Ok(module);
            };
            let map = map.borrow();
            let mut out = Map::new();
            if let Some(all) = map.get_str("__all__") {
                for name in i.elements(&all)? {
                    let n = text(i, &name)?;
                    if let Some(v) = map.get_str(&n) {
                        out.insert_str(&n, v);
                    }
                }
            } else {
                for (k, v) in map.iter() {
                    if let Value::Str(k) = k
                        && !k.starts_with('_')
                    {
                        out.insert_str(k, v.clone());
                    }
                }
            }
            Ok(Value::map(out))
        }),
    );
    m.insert_str(
        "$import_dotted",
        native("$import_dotted", |i, a| {
            let name = arg(i, &a, 0, "name")?;
            let name = text(i, &name)?;
            import_dotted(i, &name)
        }),
    );
    // `raise value from cause`: the exception to raise, recording its
    // cause; a class on either side stands for an instance made bare.
    m.insert_str(
        "$raise_from",
        native("$raise_from", |i, a| {
            let mut exception = arg(i, &a, 0, "value")?;
            let mut cause = arg(i, &a, 1, "cause")?;
            if let Value::Class(_) = exception {
                exception = i.call(&exception, Arguments::new(vec![]))?;
            }
            // The cause is None or an exception (a class of one stands for
            // an instance made bare); anything else is a TypeError.
            let cause_class = match &cause {
                Value::Class(c) => Some(ExceptionFamily::of(c).is_some()),
                _ => None,
            };
            match cause_class {
                Some(true) => cause = i.call(&cause, Arguments::new(vec![]))?,
                Some(false) => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        "exception causes must derive from BaseException",
                    ));
                }
                None if !matches!(cause, Value::None) && !is_exception(&cause) => {
                    return Err(fail(
                        i,
                        ErrorKind::Type,
                        "exception causes must derive from BaseException",
                    ));
                }
                None => {}
            }
            if let Value::Object(o) = &exception {
                let mut fields = o.fields.borrow_mut();
                fields.insert_str("__cause__", cause);
                fields.insert_str("__suppress_context__", Value::Bool(true));
            }
            Ok(exception)
        }),
    );
    m.insert_str(
        "$import_from",
        native("$import_from", |i, a| {
            let module = arg(i, &a, 0, "module")?;
            let name = arg(i, &a, 1, "name")?;
            let member = arg(i, &a, 2, "member")?;
            let member = text(i, &member)?;
            match i.member(&module, &member) {
                Ok(v) => Ok(v),
                Err(e) => {
                    let name = text(i, &name)?;
                    // A submodule not yet imported. When there is no such
                    // submodule the member is what is missing; when there is
                    // one, why it failed to load is what to report.
                    let dotted = format!("{name}.{member}");
                    match import_dotted(i, &dotted) {
                        Ok(v) => Ok(v),
                        // Neither a member nor a submodule: an ImportError,
                        // as Python raises it.
                        Err(failed)
                            if no_module(&failed, &dotted)
                                && e.kind == Some(ErrorKind::Attribute) =>
                        {
                            Err(raise(
                                i,
                                "ImportError",
                                vec![Value::str(format!(
                                    "cannot import name '{member}' from '{name}'"
                                ))],
                            ))
                        }
                        Err(failed) if no_module(&failed, &dotted) => Err(e),
                        Err(failed) => Err(failed),
                    }
                }
            }
        }),
    );
    m
}

/// Whether `failed` says there is no module `name`: a
/// `ModuleNotFoundError` about that very module, and none that importing
/// it ran into.
fn no_module(failed: &Exception, name: &str) -> bool {
    let Value::Object(object) = &failed.value else {
        return false;
    };
    failed.kind == Some(ErrorKind::Import)
        && matches!(object.fields.borrow().get_str("name"), Some(Value::Str(n)) if &*n == name)
}

/// What `locals()` gives for a name the body has not bound yet.
struct Unbound;

/// The entries of a `locals()` snapshot whose names are bound.
fn bound(snapshot: &Value) -> Map {
    let mut out = Map::data();
    if let Value::Map(m) = snapshot {
        for (k, v) in m.borrow().iter() {
            if v.opaque::<Unbound>().is_none() {
                out.insert(k.clone(), v.clone()).ok();
            }
        }
    }
    out
}

/// The map at `at` of what a class body's `locals()` keeps: what it gave,
/// and what each name was when it last gave it.
fn held_map(held: &Value, at: usize) -> Option<Rc<RefCell<Map>>> {
    match held {
        Value::List(l) => match l.borrow().get(at) {
            Some(Value::Map(m)) => Some(m.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// A class whose body called `locals()`: what the body set through it
/// becomes the class's member, and what it deleted after does not come
/// back.
fn class_locals(i: &mut Interpreter, a: Arguments) -> Outcome {
    let class = arg(i, &a, 0, "class")?;
    let held = arg(i, &a, 1, "held")?;
    let held = text(i, &held)?;
    let Value::Class(c) = &class else {
        return Ok(class);
    };
    let value = c.members.borrow().get_str(&held);
    crate::library::members::drop_held(c);
    let Some(value) = value else {
        return Ok(class);
    };
    let (Some(given), Some(seen)) = (held_map(&value, 0), held_map(&value, 1)) else {
        return Ok(class);
    };
    let entries: Vec<_> = given
        .borrow()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (k, v) in entries {
        let unchanged = seen
            .borrow()
            .get(&k)
            .ok()
            .flatten()
            .is_some_and(|s| s.same(&v));
        if !unchanged {
            c.members.borrow_mut().insert(k, v).ok();
        }
    }
    Ok(class)
}

/// A class as its body's statements leave it: without the variables they
/// were lowered with (`$class_own(class)`).
fn class_own(i: &mut Interpreter, a: Arguments) -> Outcome {
    let class = arg(i, &a, 0, "class")?;
    if let Value::Class(made) = &class {
        crate::library::members::drop_held(made);
    }
    Ok(class)
}

/// The field an object of a class deriving from one of Python's own types
/// keeps the value of that type in.
pub(crate) const WRAPPED: &str = "$value";

/// Python's own types a program's class can derive from, and whether the
/// values of each change (so that `__init__`, not `__new__`, gives them).
pub(crate) const TYPES: [&str; 9] = [
    "str",
    "bytes",
    "int",
    "float",
    "tuple",
    "frozenset",
    "list",
    "dict",
    "set",
];

/// Whether a native is one of Python's own types, which is itself a
/// `type`, rather than a function.
pub(crate) fn is_builtin_type(native: &Native) -> bool {
    TYPES.contains(&&*native.name) || matches!(&*native.name, "bool" | "object" | "type")
}

fn mutable(name: &str) -> bool {
    matches!(name, "list" | "dict" | "set")
}

/// The class Python's type `native` is as a base: its objects keep a value
/// of the type, made by `__new__` (or `__init__` for a type whose values
/// change), which is what they are wherever the class does not say
/// otherwise.
pub(crate) fn type_class(i: &mut Interpreter, builtin: &Rc<Native>) -> Value {
    let name = builtin.name.to_string();
    if let Some(host) = i.host_as::<PythonHost>()
        && let Some(class) = host.type_classes.get(&name)
    {
        return class.clone();
    }
    let mut members = Map::new();
    members.insert_str("$builtin", Value::Native(builtin.clone()));
    let make = Value::Native(builtin.clone());
    let changes = mutable(&name);
    let new_make = make.clone();
    members.insert_str(
        "__new__",
        native("__new__", move |i, a| {
            let mut a = a;
            if a.positional.is_empty() {
                return Err(fail(i, ErrorKind::Type, "__new__ needs a class"));
            }
            let Value::Class(class) = a.positional.remove(0) else {
                return Err(fail(i, ErrorKind::Type, "__new__(X): X is not a type"));
            };
            let given = if changes { Arguments::default() } else { a };
            let value = i.call(&new_make, given)?;
            let object = i.allocate(&class);
            if let Value::Object(o) = &object {
                o.fields.borrow_mut().insert_str(WRAPPED, value);
            }
            Ok(object)
        }),
    );
    members.insert_str(
        "__init__",
        Native::method("__init__", move |i, a| {
            let mut a = a;
            let this = a.positional.remove(0);
            if changes && (!a.positional.is_empty() || !a.keywords.is_empty()) {
                let value = i.call(&make, a)?;
                if let Value::Object(o) = &this {
                    o.fields.borrow_mut().insert_str(WRAPPED, value);
                }
            }
            Ok(Value::None)
        }),
    );
    let class = Value::Class(Rc::new(Class {
        name: name.as_str().into(),
        bases: vec![],
        members: RefCell::new(members),
        constructor: "__init__".into(),
        resolution: Default::default(),
    }));
    if let Some(host) = i.host_as::<PythonHost>() {
        host.type_classes.insert(name, class.clone());
    }
    class
}

/// `str(object, encoding, errors)`: the bytes `object` is, decoded as
/// `bytes.decode` does with the rest of the arguments.
fn decoded(i: &mut Interpreter, object: &Value, a: &Arguments) -> Outcome {
    let bytes = match object {
        Value::Str(_) => return Err(fail(i, ErrorKind::Type, "decoding str is not supported")),
        Value::Bytes(bytes) => bytes.clone(),
        // The library's own buffers of bytes are read; that an object
        // says which bytes it is (`__bytes__`) makes it none.
        other => match crate::library::bytes_methods::buffer_bytes(i, other)? {
            Some(bytes) => bytes,
            None => {
                let class = crate::library::sys_module::class_name(i, other);
                let message = format!("decoding to str: need a bytes-like object, {class} found");
                return Err(fail(i, ErrorKind::Type, message));
            }
        },
    };
    let rest = Arguments {
        positional: a.positional.iter().skip(1).cloned().collect(),
        keywords: a.keywords.clone(),
    };
    crate::library::bytes_methods::decode(i, &bytes, rest)
}

/// Whether `value` is plainly data, which no class test takes as a class:
/// a number, text, bytes, `None`, a list, or a dict that is no namespace.
fn data(value: &Value) -> bool {
    match value {
        Value::None
        | Value::Bool(_)
        | Value::Int(_)
        | Value::Float(_)
        | Value::Str(_)
        | Value::Bytes(_)
        | Value::List(_) => true,
        Value::Map(map) => !map.borrow().is_namespace(),
        _ => false,
    }
}

/// `isinstance(value, class)` (`check` `__instancecheck__`) or
/// `issubclass(value, class)` (`__subclasscheck__`): as the classes say,
/// or as `class`'s metaclass decides with its member `check`.
pub(crate) fn class_check(
    i: &mut Interpreter,
    value: &Value,
    class: &Value,
    check: &str,
) -> Result<bool, Exception> {
    if let Value::Tuple(classes) = class {
        for c in classes.iter() {
            if class_check(i, value, c, check)? {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    let instance = check == "__instancecheck__";
    const NO_CLASS: &str = "issubclass() arg 1 must be a class";
    // What is plainly a value is no class to test against; of the two
    // sides of `issubclass` the first is named first.
    if data(class) {
        let message = match (instance, data(value)) {
            (true, _) => "isinstance() arg 2 must be a type, a tuple of types, or a union",
            (false, true) => NO_CLASS,
            (false, false) => "issubclass() arg 2 must be a class, a tuple of classes, or a union",
        };
        return Err(fail(i, ErrorKind::Type, message));
    }
    // The built-in argparse parser is a function: its parsers are its
    // instances, and so are those of the classes deriving from it, which
    // derive from the class `lib/argparse_class.py` gives for it.
    if let Value::Native(n) = class
        && &*n.name == "ArgumentParser"
    {
        if !instance && data(value) {
            return Err(fail(i, ErrorKind::Type, NO_CLASS));
        }
        if instance
            && value
                .opaque::<crate::library::py_arg_parser::PyArgParser>()
                .is_some()
        {
            return Ok(true);
        }
        if matches!(value, Value::Native(v) if Rc::ptr_eq(v, n)) {
            return Ok(!instance);
        }
        let module = i.import("_argparse_class")?;
        let derived = i.member(&module, "ArgumentParser")?;
        return Ok(if instance {
            is_instance(value, &derived)
        } else {
            subclass(value, &derived)
        });
    }
    let plain = if instance {
        is_instance(value, class) || crate::library::named_tuples::instance_of(i, value, class)
    } else {
        subclass(value, class)
    };
    if plain {
        return Ok(true);
    }
    if let Value::Class(c) = class
        && let Some(Value::Class(meta)) = c.member("__metaclass__")
        && let Some(hook @ Value::Function(_)) = meta.member(check)
    {
        let found = i.call(&hook, Arguments::new(vec![class.clone(), value.clone()]))?;
        return i.truth(&found);
    }
    // No hook of the class's own takes the question, and only a class is
    // a subclass.
    if !instance && data(value) {
        return Err(fail(i, ErrorKind::Type, NO_CLASS));
    }
    // A native abstract base: what is registered with it, and for
    // `os.PathLike` whatever has `__fspath__`, as its `__subclasshook__`.
    if let Value::Class(c) = class
        && let Some(registry) = c.member("_abc_registry")
    {
        let instance = check == "__instancecheck__";
        for registered in i.elements(&registry)? {
            let found = if instance {
                is_instance(value, &registered)
            } else {
                subclass(value, &registered)
            };
            if found {
                return Ok(true);
            }
        }
        if &*c.name == "PathLike" {
            let own = match value {
                Value::Object(o) if instance => Some(o.class.clone()),
                Value::Class(k) if !instance => Some(k.clone()),
                _ => None,
            };
            return Ok(own.is_some_and(|k| k.member("__fspath__").is_some()));
        }
    }
    Ok(false)
}

/// The class a base written in a class definition stands for: a class
/// itself, or `type` as the class metaclasses derive from.
fn base(i: &mut Interpreter, a: Arguments) -> Outcome {
    match arg(i, &a, 0, "base")? {
        class @ Value::Class(_) => Ok(class),
        Value::Native(n) if &*n.name == "type" => {
            Ok(i.host().global("$type").unwrap_or(Value::None))
        }
        Value::Native(n) if TYPES.contains(&&*n.name) => Ok(type_class(i, &n)),
        // A module's type as a base: objects of the class keep their
        // attributes as a module's are kept.
        Value::Native(n) if &*n.name == "module" => Ok(plain_class(i, "module")),
        // The built-in argparse parser, as a class that holds one.
        Value::Native(n) if &*n.name == "ArgumentParser" => {
            let module = i.import("_argparse_class")?;
            i.member(&module, "ArgumentParser")
        }
        other => Err(fail(
            i,
            ErrorKind::Type,
            format!("a class cannot derive from {other:?}"),
        )),
    }
}

/// The classes the bases written in a class definition stand for, as a
/// tuple: each as `base` gives it, and an object that is not a class by
/// what its `__mro_entries__` gives for all the bases written (PEP 560),
/// as typing's `Mapping[str, int]` does: none, one or several.
fn bases(i: &mut Interpreter, a: Arguments) -> Outcome {
    let written = a.positional.clone();
    let all = Value::tuple(written.clone());
    let mut classes = vec![];
    for given in written {
        // An object, or a native type that is not a class (a named tuple
        // type), may stand for other bases.
        let stands_for = match &given {
            Value::Object(_) => true,
            Value::Native(n) => n.fields.borrow().get_str("__mro_entries__").is_some(),
            _ => false,
        };
        if stands_for {
            match i.member(&given, "__mro_entries__") {
                Ok(hook) => {
                    let entries = i.call(&hook, Arguments::new(vec![all.clone()]))?;
                    let Value::Tuple(entries) = entries else {
                        return Err(fail(
                            i,
                            ErrorKind::Type,
                            "__mro_entries__ must return a tuple",
                        ));
                    };
                    for entry in entries.iter().cloned() {
                        classes.push(base(i, Arguments::new(vec![entry]))?);
                    }
                    continue;
                }
                Err(e) if is_attribute_error(i, &e) => {}
                Err(e) => return Err(e),
            }
        }
        classes.push(base(i, Arguments::new(vec![given]))?);
    }
    Ok(Value::tuple(classes))
}

/// Whether `e` is an AttributeError, raised by the program or the host.
fn is_attribute_error(i: &mut Interpreter, e: &Exception) -> bool {
    if e.kind == Some(ErrorKind::Attribute) {
        return true;
    }
    match (&e.value, i.host().global("AttributeError")) {
        (Value::Object(o), Some(Value::Class(c))) => o.class.derives(&c),
        _ => false,
    }
}

/// A class of the host's own with no members, made once, standing for one
/// of Python's types that is not a class here.
pub(crate) fn plain_class(i: &mut Interpreter, name: &str) -> Value {
    match i.host_as::<PythonHost>() {
        Some(host) => plain_class_of(host, name),
        None => Value::None,
    }
}

/// [`plain_class`] from the host itself.
pub(crate) fn plain_class_of(host: &mut PythonHost, name: &str) -> Value {
    host.type_classes
        .entry(format!("${name}"))
        .or_insert_with(|| {
            let mut members = Map::new();
            // A module made by a class deriving from ModuleType knows its
            // name.
            if name == "module" {
                members.insert_str(
                    "__init__",
                    Native::method("__init__", |i, a| {
                        let this = arg(i, &a, 0, "self")?;
                        let name = arg(i, &a, 1, "name")?;
                        let doc = opt(&a, 2, "doc").unwrap_or(Value::None);
                        i.set_member(&this, "__name__", name)?;
                        i.set_member(&this, "__doc__", doc)?;
                        Ok(Value::None)
                    }),
                );
            }
            // An abstract base (`os.PathLike`): classes registered with it
            // count as its subclasses, as `abc.ABCMeta.register` makes them.
            if name == "PathLike" {
                let registry = Value::list(vec![]);
                members.insert_str("_abc_registry", registry.clone());
                members.insert_str(
                    "register",
                    crate::library::helpers::native("register", move |i, a| {
                        let subclass = arg(i, &a, 0, "subclass")?;
                        if let Value::List(list) = &registry {
                            list.borrow_mut().push(subclass.clone());
                        }
                        Ok(subclass)
                    }),
                );
            }
            Value::Class(Rc::new(Class {
                name: Rc::from(name),
                bases: vec![],
                members: RefCell::new(members),
                constructor: Rc::from("__init__"),
                resolution: Default::default(),
            }))
        })
        .clone()
}

/// The class a class definition makes: `class` as its body defined it,
/// or what its metaclass (given, or its bases') makes of it.
fn made_class(i: &mut Interpreter, a: Arguments) -> Outcome {
    let class = arg(i, &a, 0, "class")?;
    let Value::Class(made) = &class else {
        return Ok(class);
    };
    // Names private to the class (`__x`, not `__x__`) are its own:
    // `_Class__x`, as what its code reads them as.
    let owner = made.name.trim_start_matches('_');
    if !owner.is_empty() {
        let private: Vec<Rc<str>> = made
            .members
            .borrow()
            .keys()
            .into_iter()
            .filter_map(|k| match k {
                Value::Str(k) if k.starts_with("__") && !k.ends_with("__") => Some(k),
                _ => None,
            })
            .collect();
        let mut members = made.members.borrow_mut();
        for key in private {
            if let Ok(Some(value)) = members.remove(&Value::Str(key.clone())) {
                members.insert_str(&format!("_{owner}{key}"), value);
            }
        }
    }
    let metaclass = match a.positional.get(1) {
        Some(Value::Native(n)) if &*n.name == "type" => None,
        Some(given) => Some(given.clone()),
        None => made.member("__metaclass__"),
    };
    let Some(Value::Class(meta)) = metaclass else {
        init_subclass(i, &class, &a.keywords)?;
        return Ok(class);
    };
    let bases = Value::tuple(made.bases.iter().cloned().map(Value::Class).collect());
    // The body's namespace as a dict, whose `items` is the dict's own.
    let namespace = Value::map(made.members.borrow().entries_copy());
    let name = Value::str(&*made.name);
    let arguments = || vec![name.clone(), bases.clone(), namespace.clone()];
    let result = if let Some(new @ Value::Function(_)) = meta.member("__new__") {
        let mut given = vec![Value::Class(meta.clone())];
        given.extend(arguments());
        let mut given = Arguments::new(given);
        given.keywords = a.keywords.clone();
        i.call(&new, given)?
    } else {
        let result = class_of(&made.name, &made.bases, made.members.borrow().clone());
        init_subclass(i, &result, &a.keywords)?;
        result
    };
    if let Value::Class(c) = &result {
        c.members
            .borrow_mut()
            .insert_str("__metaclass__", Value::Class(meta.clone()));
        if let Some(init @ Value::Function(_)) = meta.member("__init__") {
            let mut given = vec![result.clone()];
            given.extend(arguments());
            i.call(&init, Arguments::new(given))?;
        }
    }
    Ok(result)
}

fn class_of(name: &str, bases: &[Rc<Class>], members: Map) -> Value {
    Value::Class(Rc::new(Class {
        name: name.into(),
        bases: bases.to_vec(),
        members: RefCell::new(members),
        constructor: "__init__".into(),
        resolution: Default::default(),
    }))
}

/// `type.__new__(metaclass, name, bases, namespace)` and `type(name,
/// bases, namespace)`: a new class.
pub(crate) fn type_new(i: &mut Interpreter, a: Arguments) -> Outcome {
    let skip = usize::from(a.positional.len() == 4);
    let name = arg(i, &a, skip, "name")?;
    let name = text(i, &name)?;
    let bases = arg(i, &a, skip + 1, "bases")?;
    let mut classes = vec![];
    for b in i.elements(&bases)? {
        if let Value::Class(c) = base(i, Arguments::new(vec![b]))? {
            classes.push(c);
        }
    }
    let namespace = arg(i, &a, skip + 2, "dict")?;
    let Value::Map(namespace) = namespace else {
        return Err(fail(i, ErrorKind::Type, "type() needs a dict"));
    };
    let mut members = namespace.borrow().clone();
    if skip == 1 {
        members.insert_str("__metaclass__", a.positional[0].clone());
    }
    let class = class_of(&name, &classes, members);
    init_subclass(i, &class, &a.keywords)?;
    Ok(class)
}

/// What Python does once a class is made: its bases' `__init_subclass__`
/// runs with the class and the keywords its definition gave.
fn init_subclass(
    i: &mut Interpreter,
    class: &Value,
    keywords: &[(Rc<str>, Value)],
) -> Result<(), uast_eval::Exception> {
    let Value::Class(made) = class else {
        return Ok(());
    };
    // Only a base of the program's own says what to do; object's does
    // nothing.
    let defined = made.bases.iter().any(|b| {
        b.member("__init_subclass__")
            .is_some_and(|m| !matches!(&m, Value::Native(n) if &*n.name == "__init_subclass__"))
    });
    if !defined {
        return Ok(());
    }
    let proxy = Value::Opaque(Rc::new(SuperProxy {
        class: made.clone(),
        object: class.clone(),
    }));
    let hook = i.member(&proxy, "__init_subclass__")?;
    let mut given = Arguments::new(vec![]);
    given.keywords = keywords.to_vec();
    i.call(&hook, given)?;
    Ok(())
}

/// Imports the module `dotted` and every package above it, making each a
/// member of the package it is in, as Python does; gives the module.
pub(crate) fn import_dotted(i: &mut Interpreter, dotted: &str) -> Outcome {
    let parts: Vec<&str> = dotted.split('.').collect();
    let mut module = i.import(parts[0])?;
    for at in 1..parts.len() {
        let child = i.import(&parts[..=at].join("."))?;
        i.set_member(&module, parts[at], child.clone())?;
        module = child;
    }
    Ok(module)
}

/// `$unpack(value, count, starred)`: the elements of `value` as a list, for
/// an assignment to take apart: as many as its `count` targets, or at
/// least as many as those when another, `starred`, takes the rest.
fn unpack(i: &mut Interpreter, a: Arguments) -> Outcome {
    let value = arg(i, &a, 0, "value")?;
    let count = arg(i, &a, 1, "count")?;
    let count = integer(i, &count)?;
    let starred = arg(i, &a, 2, "starred")?;
    let starred = i.truth(&starred)?;
    let elements = i.elements(&value)?;
    let given = elements.len() as i128;
    let wrong = if given < count {
        let least = if starred { "at least " } else { "" };
        Some(format!(
            "not enough values to unpack (expected {least}{count}, got {given})"
        ))
    } else if given > count && !starred {
        Some(format!("too many values to unpack (expected {count})"))
    } else {
        None
    };
    match wrong {
        Some(message) => Err(fail(i, ErrorKind::Value, message)),
        None => Ok(Value::list(elements)),
    }
}

fn int(i: &mut Interpreter, a: Arguments) -> Outcome {
    let Some(v) = a.positional.first().cloned() else {
        return Ok(Value::Int(0));
    };
    let base = match opt(&a, 1, "base") {
        Some(b) => Some(integer(i, &b)?),
        None => None,
    };
    match (&v, base) {
        (Value::Str(s), base) => {
            let t = s.trim().replace('_', "");
            let (negative, digits) = match t.strip_prefix('-') {
                Some(d) => (true, d.to_string()),
                None => (false, t.strip_prefix('+').unwrap_or(&t).to_string()),
            };
            let lower = digits.to_ascii_lowercase();
            let (radix, digits) = match base.unwrap_or(10) {
                0 => {
                    if let Some(h) = lower.strip_prefix("0x") {
                        (16, h.to_string())
                    } else if let Some(o) = lower.strip_prefix("0o") {
                        (8, o.to_string())
                    } else if let Some(b) = lower.strip_prefix("0b") {
                        (2, b.to_string())
                    } else {
                        (10, lower.clone())
                    }
                }
                16 => (16, lower.strip_prefix("0x").unwrap_or(&lower).to_string()),
                8 => (8, lower.strip_prefix("0o").unwrap_or(&lower).to_string()),
                2 => (2, lower.strip_prefix("0b").unwrap_or(&lower).to_string()),
                b @ 2..=36 => (b as u32, lower.clone()),
                _ => {
                    return Err(fail(
                        i,
                        ErrorKind::Value,
                        "int() base must be >= 2 and <= 36, or 0",
                    ));
                }
            };
            let sign = if negative { "-" } else { "" };
            match i128::from_str_radix(&format!("{sign}{digits}"), radix) {
                Ok(n) if !digits.is_empty() => Ok(Value::Int(n)),
                _ => Err(fail(
                    i,
                    ErrorKind::Value,
                    format!(
                        "invalid literal for int() with base {radix}: {}",
                        crate::library::format::quote(s)
                    ),
                )),
            }
        }
        (Value::Object(_), None) => {
            // The class's `__int__`; then the number an object of a class
            // deriving from a number keeps; then `__index__`; then the
            // text one deriving from `str` or `bytes` keeps. What either
            // member gives must be an int.
            use crate::library::sys_module::{class_name, whole};
            if let Some(method) = i.special_member(&v, "__int__")? {
                let got = i.call(&method, Arguments::default())?;
                return Ok(Value::Int(whole(i, &got, "__int__")?));
            }
            let kept = i.host().unwrap(&v);
            if let Some(number @ (Value::Int(_) | Value::Bool(_) | Value::Float(_))) = &kept {
                return i.convert(uast_semantic::ValueType::Integer, number.clone());
            }
            if let Some(method) = i.special_member(&v, "__index__")? {
                let got = i.call(&method, Arguments::default())?;
                return Ok(Value::Int(whole(i, &got, "__index__")?));
            }
            match kept {
                Some(text @ (Value::Str(_) | Value::Bytes(_))) => {
                    int(i, Arguments::new(vec![text]))
                }
                _ => {
                    let name = class_name(i, &v);
                    Err(raise(
                        i,
                        "TypeError",
                        vec![Value::str(format!(
                            "int() argument must be a string, a bytes-like object or a real \
                             number, not '{name}'"
                        ))],
                    ))
                }
            }
        }
        (v, None) => i.convert(uast_semantic::ValueType::Integer, v.clone()),
        _ => Err(fail(
            i,
            ErrorKind::Type,
            "int() can't convert a non-string with an explicit base",
        )),
    }
}

fn set(i: &mut Interpreter, a: &Arguments, frozen: bool) -> Outcome {
    // Made from another set, it keeps that set's elements in the order
    // they were added, as `copy` does, so that both iterate alike (CPython
    // copies the table).
    if let Some(source) = a.positional.first().and_then(|v| v.opaque::<PySet>())
        && !source.view
    {
        return Ok(crate::library::set_methods::make(
            source.elements.borrow().clone(),
            frozen,
        ));
    }
    let mut elements = Map::new();
    if let Some(v) = a.positional.first() {
        for e in i.elements(v)? {
            let e = i.key_for(&e, &elements)?;
            if elements.insert(e.clone(), Value::None).is_err() {
                return Err(i.fault(Fault::NoKey { key: e }));
            }
        }
    }
    Ok(Value::Opaque(Rc::new(PySet {
        elements: Rc::new(RefCell::new(elements)),
        frozen,
        view: false,
    })))
}

/// Adds `source`'s entries (a map, or pairs) to `out`.
pub(crate) fn merge(i: &mut Interpreter, out: &mut Map, source: &Value) -> Result<(), Exception> {
    match source {
        Value::Map(m) => {
            let from = m.borrow().clone();
            out.extend_keyed(&from);
        }
        // A mapping: anything with keys, read by key.
        Value::Object(_) if i.member(source, "keys").is_ok() => {
            let keys = i.member(source, "keys")?;
            let keys = i.call(&keys, Arguments::default())?;
            for key in i.elements(&keys)? {
                let value = i.index(source, &key)?;
                let key = i.key_for(&key, out)?;
                if let Err(kind) = out.insert(key.clone(), value) {
                    return Err(fail(
                        i,
                        kind,
                        format!("a {} cannot be a key", key.kind_name()),
                    ));
                }
            }
        }
        other => {
            for pair in i.elements(other)? {
                let parts = i.elements(&pair)?;
                if parts.len() != 2 {
                    return Err(fail(
                        i,
                        ErrorKind::Value,
                        "dictionary update sequence element has the wrong length",
                    ));
                }
                let key = i.key_for(&parts[0], out)?;
                if out.insert(key.clone(), parts[1].clone()).is_err() {
                    return Err(i.fault(Fault::NoKey { key }));
                }
            }
        }
    }
    Ok(())
}

fn dict(i: &mut Interpreter, a: Arguments) -> Outcome {
    let mut out = Map::data();
    if let Some(v) = a.positional.first() {
        merge(i, &mut out, v)?;
    }
    for (k, v) in a.keywords {
        out.insert_str(&k, v);
    }
    Ok(Value::map(out))
}

/// The built-in type of a value, or an object's class.
pub(crate) fn type_of(i: &mut Interpreter, v: &Value) -> Value {
    if let Some(factory) = crate::library::named_tuples::factory_of(i, v) {
        return Value::Native(factory);
    }
    let name = match v {
        Value::Object(o) => return Value::Class(o.class.clone()),
        Value::Str(_) => "str",
        Value::Bytes(_) => "bytes",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Bool(_) => "bool",
        Value::List(_) => "list",
        Value::Tuple(_) => "tuple",
        Value::Map(_) => "dict",
        Value::Opaque(_) if v.opaque::<PySet>().is_some_and(|s| s.view) => {
            return plain_class(i, "dict_keys");
        }
        Value::Opaque(_) if v.opaque::<PySet>().is_some_and(|s| s.frozen) => "frozenset",
        Value::Opaque(_) if v.opaque::<PySet>().is_some() => "set",
        Value::None => return value_type(i, "NoneType"),
        Value::Class(c) => match c.member("__metaclass__") {
            Some(meta) => return meta,
            None => "type",
        },
        // The types the `types` module names.
        Value::Function(_) => return value_type(i, "FunctionType"),
        // A built-in bound to an object is a built-in, as CPython's
        // `obj.__format__` is, not a method with a `__func__` of code.
        Value::Method(m) if matches!(m.function, Value::Native(_)) => {
            return value_type(i, "BuiltinFunctionType");
        }
        Value::Method(_) => return value_type(i, "MethodType"),
        Value::Native(n) if is_builtin_type(n) => "type",
        Value::Native(_) => return value_type(i, "BuiltinFunctionType"),
        Value::Opaque(_) if v.opaque::<uast_eval::SliceValue>().is_some() => "slice",
        Value::Opaque(_) if v.opaque::<uast_eval::Accessor>().is_some() => "property",
        Value::Opaque(_) if v.opaque::<PyFile>().is_some() => {
            let class = file_classes(v)[0];
            return match i.import("io") {
                Ok(io) => i.member(&io, class).unwrap_or(Value::None),
                Err(_) => Value::None,
            };
        }
        Value::Opaque(_) if v.opaque::<uast_eval::Generator>().is_some() => {
            return value_type(i, "GeneratorType");
        }
        _ => "object",
    };
    i.host().global(name).unwrap_or(Value::None)
}

/// The type `name` of the `types` module.
fn value_type(i: &mut Interpreter, name: &str) -> Value {
    let types = i.host_as::<PythonHost>().and_then(|h| h.native("types"));
    match types {
        Some(Value::Map(types)) => types.borrow().get_str(name).unwrap_or(Value::None),
        _ => Value::None,
    }
}

/// `isinstance(value, class)`.
/// The io classes a file is an instance of, its own first, as its mode
/// gives them.
pub(crate) fn file_classes(v: &Value) -> &'static [&'static str] {
    match v.opaque::<PyFile>() {
        Some(f) => f.mode.classes(),
        None => &[],
    }
}

pub(crate) fn is_instance(v: &Value, class: &Value) -> bool {
    match class {
        Value::Tuple(classes) => classes.iter().any(|c| is_instance(v, c)),
        Value::Class(c) => match v {
            Value::Object(o) => o.class.derives(c) || &*c.name == "object",
            Value::Class(k) => match k.member("__metaclass__") {
                Some(Value::Class(meta)) => meta.derives(c),
                _ => &*c.name == "object" || &*c.name == "type",
            },
            Value::Opaque(_) if v.opaque::<PyFile>().is_some() => {
                // A file open() made is an instance of io's classes for it.
                let from_io = matches!(
                    c.members.borrow().get_str("__module__"),
                    Some(Value::Str(m)) if &*m == "io"
                );
                &*c.name == "object" || (from_io && file_classes(v).contains(&&*c.name))
            }
            _ => &*c.name == "object",
        },
        Value::Native(n) => match (&*n.name, v) {
            (name, Value::Object(o)) if !matches!(name, "function" | "method") => {
                matches!(o.class.member("$builtin"), Some(Value::Native(b)) if b.name == n.name)
            }
            ("str", Value::Str(_)) => true,
            ("bytes", Value::Bytes(_)) => true,
            ("int", Value::Int(_) | Value::Bool(_)) => true,
            ("float", Value::Float(_)) => true,
            ("bool", Value::Bool(_)) => true,
            ("list", Value::List(_)) => true,
            ("tuple", Value::Tuple(_)) => true,
            ("dict", Value::Map(_)) => true,
            ("set" | "frozenset", Value::Opaque(_)) => v.opaque::<PySet>().is_some_and(|s| !s.view),
            ("type", Value::Class(_)) => true,
            ("type", Value::Native(k)) => is_builtin_type(k),
            ("function", Value::Function(_)) => true,
            // A built-in bound to an object is a built-in, not a method.
            ("method", Value::Method(m)) => !matches!(m.function, Value::Native(_)),
            ("builtin_function_or_method", Value::Native(_)) => true,
            ("builtin_function_or_method", Value::Method(m)) => {
                matches!(m.function, Value::Native(_))
            }
            ("NoneType", Value::None) => true,
            ("slice", Value::Opaque(_)) => v.opaque::<uast_eval::SliceValue>().is_some(),
            ("property", Value::Opaque(_)) => v.opaque::<uast_eval::Accessor>().is_some(),
            ("generator", Value::Opaque(_)) => v.opaque::<uast_eval::Generator>().is_some(),
            // What `staticmethod(f)` and `classmethod(f)` made.
            ("staticmethod" | "classmethod", Value::Native(made)) => {
                matches!(made.fields.borrow().get_str(DESCRIPTOR), Some(Value::Str(k)) if *k == *n.name)
            }
            // A module is a map that knows its name.
            ("module", Value::Map(m)) => {
                matches!(m.borrow().get_str("__name__"), Some(Value::Str(_)))
            }
            _ => false,
        },
        _ => false,
    }
}

fn subclass(c: &Value, base: &Value) -> bool {
    match (c, base) {
        (_, Value::Tuple(bases)) => bases.iter().any(|b| subclass(c, b)),
        (Value::Class(c), Value::Class(b)) => c.derives(b) || &*b.name == "object",
        (Value::Native(c), Value::Native(b)) => {
            Rc::ptr_eq(c, b) || (&*c.name == "bool" && &*b.name == "int")
        }
        // A class deriving from a named tuple type.
        (Value::Class(_), Value::Native(b)) => {
            crate::library::named_tuples::derives_from_type(c, b)
        }
        _ => false,
    }
}

/// Where what `staticmethod(f)` or `classmethod(f)` made keeps which it is,
/// so that a native function that merely has that name is neither.
const DESCRIPTOR: &str = "$descriptor";

fn descriptor(made: Value, kind: &str) -> Value {
    if let Value::Native(n) = &made {
        n.fields
            .borrow_mut()
            .insert_str(DESCRIPTOR, Value::str(kind));
    }
    made
}

/// Raises a built-in exception by name.
pub(crate) fn raise(i: &mut Interpreter, class: &str, args: Vec<Value>) -> Exception {
    let class = i.host().global(class);
    match class {
        Some(Value::Class(c)) => Exception::raised(Exceptions::make(&c, args)),
        _ => fail(
            i,
            ErrorKind::Runtime,
            class.map(|_| "").unwrap_or("no such exception"),
        ),
    }
}

pub(crate) fn exit(i: &mut Interpreter, a: Arguments) -> Outcome {
    let code = a.positional.first().cloned().unwrap_or(Value::None);
    Err(raise(i, "SystemExit", vec![code]))
}

fn print(i: &mut Interpreter, a: Arguments) -> Outcome {
    let sep = match a.keyword("sep") {
        Some(Value::None) | None => " ".to_string(),
        Some(s) => text(i, s)?.to_string(),
    };
    let end = match a.keyword("end") {
        Some(Value::None) | None => "\n".to_string(),
        Some(s) => text(i, s)?.to_string(),
    };
    let mut parts = vec![];
    for v in &a.positional {
        parts.push(py_str(i, v)?);
    }
    let line = format!("{}{end}", parts.join(&sep));
    match a.keyword("file") {
        None | Some(Value::None) => {
            write_standard(i, false, &line)?;
            Ok(Value::None)
        }
        Some(file) => {
            let write = i.member(file, "write")?;
            i.call(&write, Arguments::new(vec![Value::str(line)]))?;
            Ok(Value::None)
        }
    }
}

/// Whether `v` can be called, as `callable()` says.
fn callable(v: &Value) -> bool {
    match v {
        Value::Function(_) | Value::Native(_) | Value::Method(_) | Value::Class(_) => true,
        Value::Object(o) => o.class.member("__call__").is_some(),
        _ => false,
    }
}

/// Writes `text` to `sys.stdout`, or `sys.stderr` when `error`: straight
/// out when it is the stream it starts as (UTF-8 text, written with the
/// line endings it has), through its `write` otherwise (an encoding or
/// line ending reconfigure gave it, or a stream was put in its place, as
/// `contextlib.redirect_stderr` puts one), and nowhere when it is None,
/// as CPython's `print` does.
pub(crate) fn write_standard(
    i: &mut Interpreter,
    error: bool,
    text: &str,
) -> Result<(), Exception> {
    let (name, number) = if error { ("stderr", 2) } else { ("stdout", 1) };
    let stream = i
        .host_as::<PythonHost>()
        .and_then(|h| h.modules.borrow().get_str("sys"))
        .and_then(|sys| match sys {
            Value::Map(sys) => sys.borrow().get_str(name),
            _ => None,
        });
    let direct = stream.as_ref().is_none_or(|out| {
        out.opaque::<PyFile>().is_some_and(|f| {
            f.stream == Some(number)
                && !f.mode.binary()
                && f.encoding.get() == crate::library::encoding::Encoding::Utf8
                && !f.endings.get().changes(text)
        })
    });
    match stream {
        Some(Value::None) => {}
        Some(out) if !direct => {
            let write = i.member(&out, "write")?;
            i.call(&write, Arguments::new(vec![Value::str(text)]))?;
        }
        _ => {
            if let Some(host) = i.host_as::<PythonHost>() {
                host.environment.output(error, text);
            }
        }
    }
    Ok(())
}

fn range(i: &mut Interpreter, a: Arguments) -> Outcome {
    let mut n = vec![];
    for v in &a.positional {
        n.push(integer(i, v)?);
    }
    let (start, stop, step) = match n.as_slice() {
        [stop] => (0, *stop, 1),
        [start, stop] => (*start, *stop, 1),
        [start, stop, step] => (*start, *stop, *step),
        _ => return Err(fail(i, ErrorKind::Type, "range() takes 1 to 3 arguments")),
    };
    if step == 0 {
        return Err(fail(i, ErrorKind::Value, "range() arg 3 must not be zero"));
    }
    let mut out = vec![];
    let mut at = start;
    while (step > 0 && at < stop) || (step < 0 && at > stop) {
        out.push(Value::Int(at));
        at += step;
    }
    Ok(Value::list(out))
}

/// Sorts stably by `key`, comparing with `<`.
pub(crate) fn sort(
    i: &mut Interpreter,
    items: Vec<Value>,
    key: Option<Value>,
    reverse: bool,
) -> Result<Vec<Value>, Exception> {
    let mut keyed = Vec::with_capacity(items.len());
    for v in items {
        let k = match &key {
            Some(Value::None) | None => v.clone(),
            Some(f) => i.call(f, Arguments::new(vec![v.clone()]))?,
        };
        keyed.push((k, v));
    }
    // A merge sort, since comparing can fail.
    let sorted = merge_sort(i, keyed, reverse)?;
    Ok(sorted.into_iter().map(|(_, v)| v).collect())
}

pub(crate) fn merge_sort(
    i: &mut Interpreter,
    mut items: Vec<(Value, Value)>,
    reverse: bool,
) -> Result<Vec<(Value, Value)>, Exception> {
    if items.len() <= 1 {
        return Ok(items);
    }
    let right = items.split_off(items.len() / 2);
    let left = merge_sort(i, items, reverse)?;
    let right = merge_sort(i, right, reverse)?;
    let mut out = Vec::with_capacity(left.len() + right.len());
    let (mut l, mut r) = (left.into_iter().peekable(), right.into_iter().peekable());
    while let (Some(a), Some(b)) = (l.peek(), r.peek()) {
        // Take the right one first only when it is strictly before.
        let (x, y) = if reverse { (&a.0, &b.0) } else { (&b.0, &a.0) };
        let less = i.binary(BinaryOp::Less, x, y)?;
        let right_first = i.truth(&less)?;
        if right_first {
            out.extend(r.next());
        } else {
            out.extend(l.next());
        }
    }
    out.extend(l);
    out.extend(r);
    Ok(out)
}

/// The `$enter` the lowering calls for a `with` item: what the manager's
/// `__enter__` gives. A value with no `__enter__` or no `__exit__` is not
/// one, which is a `TypeError`.
fn enter(i: &mut Interpreter, a: Arguments) -> Outcome {
    let manager = arg(i, &a, 0, "manager")?;
    let Some(enter) = manager_method(i, &manager, "__enter__")? else {
        return Err(no_manager(i, &manager, ""));
    };
    if manager_method(i, &manager, "__exit__")?.is_none() {
        return Err(no_manager(i, &manager, " (missed __exit__ method)"));
    }
    i.call(&enter, Arguments::default())
}

/// `pow` of three arguments: a power in the residues of a modulus, which
/// only whole numbers have.
fn modular_power(i: &mut Interpreter, base: &Value, exponent: &Value, modulus: &Value) -> Outcome {
    let whole = |value: &Value| match value {
        Value::Int(n) => Some(*n),
        Value::Bool(b) => Some(i128::from(*b)),
        _ => None,
    };
    if let (Some(base), Some(exponent), Some(modulus)) =
        (whole(base), whole(exponent), whole(modulus))
    {
        return crate::library::modular::power(base, exponent, modulus)
            .map(Value::Int)
            .map_err(|message| fail(i, ErrorKind::Value, message));
    }
    let number = |value: &Value| matches!(value, Value::Int(_) | Value::Bool(_) | Value::Float(_));
    if number(base) && number(exponent) && number(modulus) {
        let message = "pow() 3rd argument not allowed unless all arguments are integers";
        return Err(fail(i, ErrorKind::Type, message));
    }
    let [base, exponent, modulus] =
        [base, exponent, modulus].map(|value| crate::library::sys_module::class_name(i, value));
    let message =
        format!("unsupported operand type(s) for ** or pow(): '{base}', '{exponent}', '{modulus}'");
    Err(fail(i, ErrorKind::Type, message))
}

/// The `TypeError` for a `with` item that is no context manager, with
/// what CPython adds when only `__exit__` is `missed`.
fn no_manager(i: &mut Interpreter, manager: &Value, missed: &str) -> Exception {
    let class = crate::library::sys_module::class_name(i, manager);
    let message = format!("'{class}' object does not support the context manager protocol{missed}");
    fail(i, ErrorKind::Type, message)
}

/// The method `name` a `with` statement asks its manager for, `None` when
/// it has none. An object's is its class's, as every special method is,
/// and what goes wrong reading one that is there is raised as it is; any
/// other value has the method or has not.
fn manager_method(
    i: &mut Interpreter,
    manager: &Value,
    name: &str,
) -> Result<Option<Value>, Exception> {
    match manager {
        Value::Object(_) => i.special_member(manager, name),
        other => Ok(i.member(other, name).ok()),
    }
}

fn extreme(i: &mut Interpreter, a: Arguments, largest: bool) -> Outcome {
    let name = if largest { "max" } else { "min" };
    if a.positional.is_empty() {
        return Err(fail(
            i,
            ErrorKind::Type,
            format!("{name} expected at least 1 argument, got 0"),
        ));
    }
    let items = if a.positional.len() == 1 {
        i.elements(&a.positional[0])?
    } else {
        a.positional.clone()
    };
    let key = a.keyword("key").cloned();
    let mut best: Option<(Value, Value)> = None;
    for v in items {
        let k = match &key {
            Some(Value::None) | None => v.clone(),
            Some(f) => i.call(f, Arguments::new(vec![v.clone()]))?,
        };
        let better = match &best {
            None => true,
            Some((bk, _)) => {
                let op = if largest {
                    BinaryOp::Greater
                } else {
                    BinaryOp::Less
                };
                let compared = i.binary(op, &k, bk)?;
                i.truth(&compared)?
            }
        };
        if better {
            best = Some((k, v));
        }
    }
    match best {
        Some((_, v)) => Ok(v),
        None => match a.keyword("default") {
            Some(d) => Ok(d.clone()),
            None => Err(fail(
                i,
                ErrorKind::Value,
                format!("{name}() iterable argument is empty"),
            )),
        },
    }
}

fn round_half_even(f: f64) -> f64 {
    let r = f.round();
    if (f - f.trunc()).abs() == 0.5 && r % 2.0 != 0.0 {
        r - f.signum()
    } else {
        r
    }
}

fn open(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = arg(i, &a, 0, "file")?;
    let path = crate::library::helpers::path_text(i, &path)?.to_string();
    let spelled = match opt(&a, 1, "mode") {
        Some(m) => text(i, &m)?.to_string(),
        None => "r".into(),
    };
    let mode = FileMode::parse(&spelled).map_err(|message| fail(i, ErrorKind::Value, message))?;
    let writing = mode.writing();
    let append = mode.opening == FileOpening::Append;
    let binary = mode.binary();
    // A text file's encoding and error handling, refused as Python does
    // before the file is touched.
    let (encoding, encoding_name) = match opt(&a, 3, "encoding") {
        Some(Value::None) | None => (crate::library::encoding::Encoding::Utf8, "utf-8".into()),
        Some(_) if binary => {
            return Err(fail(
                i,
                ErrorKind::Value,
                "binary mode doesn't take an encoding argument",
            ));
        }
        Some(name) => {
            let name = text(i, &name)?;
            let encoding = crate::library::bytes_methods::encoding_named(i, &name)?;
            (encoding, name)
        }
    };
    let errors: Option<Rc<str>> = match opt(&a, 4, "errors") {
        Some(Value::None) | None => None,
        Some(_) if binary => {
            return Err(fail(
                i,
                ErrorKind::Value,
                "binary mode doesn't take an errors argument",
            ));
        }
        Some(name) => Some(text(i, &name)?),
    };
    // How a text file's lines end.
    let endings = match opt(&a, 5, "newline") {
        None => LineEndings::Universal,
        Some(newline) => {
            let named = crate::library::file_methods::newline_named(i, &newline, "open")?;
            if binary {
                return Err(fail(
                    i,
                    ErrorKind::Value,
                    "binary mode doesn't take a newline argument",
                ));
            }
            crate::library::file_methods::endings_named(i, named.as_deref())?
        }
    };
    // A binary file's lines end at `\n`, and nothing in them is changed.
    let endings = if binary { LineEndings::Feed } else { endings };
    // No file has an empty name. The system says it is not there; taken
    // from the directory the program is in, it would be that directory.
    if path.is_empty() {
        let none = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(os_error(i, &none, &path));
    }
    // Where the file is, for the handle to go on reaching it wherever the
    // program goes, and for the handles on it to tell when it is written.
    let directory = crate::library::modules::with_environment(i, |e| e.current_dir())?;
    let place = crate::library::file_place::FilePlace::opened(&directory, &path);
    // Opening to write creates the file now: `w` empties it, `a` keeps what
    // is there, and `x` only creates it when nothing is there.
    let mut made = None;
    // Where a file open only to write starts.
    let mut written = 0;
    if writing {
        let Some(host) = i.host_as::<PythonHost>() else {
            return Err(fail(i, ErrorKind::Os, "no file system"));
        };
        let created = if mode.opening == FileOpening::Create {
            host.environment.create_new(place.reach())
        } else {
            host.environment
                .write(place.reach(), b"", append)
                .map(|()| None)
        };
        match created {
            Ok(identity) => made = identity,
            Err(e) => return Err(os_error(i, &e, &path)),
        }
        host.changes.wrote(place.known());
        // A file opened only to append starts at its end.
        if append && !mode.update {
            written = host
                .environment
                .status(place.reach())
                .map_or(0, |status| status.size);
        }
    }
    let mut buffer = String::new();
    let mut contents = None;
    let mut whole = None;
    // How many bytes a binary file held when it was opened.
    let mut end = None;
    let mut seen = 0;
    if let Some(host) = i.host_as::<PythonHost>() {
        seen = host.changes.of(place.known());
    }
    if mode.readable() {
        let Some(host) = i.host_as::<PythonHost>() else {
            return Err(fail(i, ErrorKind::Os, "no file system"));
        };
        match host.environment.read(place.reach()) {
            Ok(bytes) if binary => {
                end = Some(bytes.len() as u64);
                buffer = bytes.iter().map(|&b| char::from(b)).collect();
                whole = Some(Rc::new(buffer.clone()));
            }
            Ok(bytes) => contents = Some(Rc::<[u8]>::from(bytes)),
            Err(e) => return Err(os_error(i, &e, &path)),
        }
    }
    let file = Value::Opaque(Rc::new(PyFile {
        mode,
        path,
        buffer: RefCell::new(crate::library::unread::Unread::new(buffer)),
        closed: RefCell::new(false),
        endings: std::cell::Cell::new(endings),
        stream: None,
        made,
        errors: RefCell::new(errors),
        under: RefCell::new(None),
        encoding: std::cell::Cell::new(encoding),
        encoding_name: RefCell::new(encoding_name),
        undecodable: RefCell::new(None),
        contents: RefCell::new(contents),
        whole: RefCell::new(whole),
        beyond: std::cell::Cell::new(0),
        marked: std::cell::Cell::new(false),
        past_mark: std::cell::Cell::new(false),
        end: std::cell::Cell::new(end),
        written: std::cell::Cell::new(written),
        met: std::cell::Cell::default(),
        exact: std::cell::Cell::new(true),
        origin: std::cell::Cell::new(0),
        place: Some(place),
        seen: std::cell::Cell::new(seen),
    }));
    if let Some(file) = file.opaque::<PyFile>() {
        crate::library::file_methods::decode_contents(i, file);
        // `a+` starts at the end.
        if file.mode.update && append {
            crate::library::file_methods::to_end(i, file);
        }
    }
    Ok(file)
}

/// `x[a:b:c] = values` and `del x[a:b:c]` on a list.
fn set_slice(i: &mut Interpreter, a: &Arguments, setting: bool) -> Outcome {
    let target = arg(i, a, 0, "target")?;
    // A program's own object is given the bounds as one slice value, as
    // its `__setitem__` or `__delitem__` takes them.
    if let Value::Object(_) = &target {
        if let Some(inner) = i.host().unwrap(&target) {
            let mut inner_args = a.clone();
            inner_args.positional[0] = inner;
            return set_slice(i, &inner_args, setting);
        }
        let bounds = Value::Opaque(Rc::new(uast_eval::SliceValue {
            start: a.positional[1].clone(),
            stop: a.positional[2].clone(),
            step: a.positional[3].clone(),
        }));
        if setting {
            i.set_index(&target, &bounds, a.positional[4].clone())?;
        } else {
            i.remove(&target, &bounds)?;
        }
        return Ok(Value::None);
    }
    let Value::List(list) = &target else {
        return Err(fail(
            i,
            ErrorKind::Type,
            format!("a {} does not support slice assignment", target.kind_name()),
        ));
    };
    let values = if setting {
        Some(i.elements(&a.positional[4])?)
    } else {
        None
    };
    let bounds: Vec<Value> = a.positional[1..4]
        .iter()
        .map(|v| match v {
            Value::None => Ok(Value::None),
            v => integer(i, v).map(Value::Int),
        })
        .collect::<Result<_, _>>()?;
    i.store_slice(list, &bounds[0], &bounds[1], &bounds[2], values)?;
    Ok(Value::None)
}

/// `hash(v)`: what its class's `__hash__` gives for an object of a
/// program class; for a tuple or frozen set holding such objects, a hash
/// made from its elements' hashes, so that equal containers of equal
/// objects hash alike (Blink's web_idl hashes `(self.__class__,
/// self.element_type)`), the tuple's in order and the set's in none; and
/// otherwise the hash a key by value is found under in a map.
fn python_hash(i: &mut Interpreter, v: &Value) -> Result<Value, uast_eval::Exception> {
    if let Value::Object(o) = v
        && let Some(f @ Value::Function(_)) = o.class.member("__hash__")
    {
        return i.call(&f, Arguments::new(vec![v.clone()]));
    }
    let v = i.host().unwrap(v).unwrap_or_else(|| v.clone());
    // Calls each object's `__hash__` once, however deep it is held, and
    // keeps what it gave on the object: the hashes below are made from
    // those, so that no `__hash__` is called again for every level of
    // nesting above it.
    i.prepare_key(&v)?;
    if v.key().is_none() {
        return Err(i.fault(Fault::NoKey { key: v }));
    }
    Ok(Value::Int(i128::from(prepared_hash(i, &v)?)))
}

/// The hash of a value readied as a key, from the hashes its objects were
/// given when readied: a key by value by its digest, an object hashed by
/// its class by that hash, an object extending a host value as that value,
/// and a tuple or frozen set holding such objects from its elements'
/// hashes.
fn prepared_hash(i: &mut Interpreter, v: &Value) -> Result<i64, uast_eval::Exception> {
    if let Value::Object(o) = v {
        if let Some((hash, _)) = o.hash.get() {
            return Ok(hash as i64);
        }
        // An object of a class extending a host value (a `frozenset` or
        // `tuple` subclass) that does not hash itself hashes as that value.
        // Readying the object did not ready what it holds, so that is
        // readied here.
        if let Some(inner) = i.host().unwrap(v) {
            i.prepare_key(&inner)?;
            return prepared_hash(i, &inner);
        }
    }
    let Some(key) = v.key() else {
        return Ok(0);
    };
    if key.is_plain() {
        // The same hash a key by value is found under in a map.
        return Ok(key.digest() as i64);
    }
    Ok(match v {
        Value::Tuple(elements) => {
            let mut acc: i64 = 0x345678;
            for e in elements.iter() {
                acc = (acc ^ prepared_hash(i, e)?).wrapping_mul(1_000_003);
            }
            acc ^ elements.len() as i64
        }
        Value::Opaque(_) if v.opaque::<PySet>().is_some_and(|s| s.frozen && !s.view) => {
            let elements = crate::library::set_order::ordered(v.opaque::<PySet>().expect("a set"));
            let mut acc: i64 = 0;
            for e in &elements {
                let h = prepared_hash(i, e)?;
                // Mixed, then summed: the order elements are kept in
                // does not change it.
                acc = acc.wrapping_add((h ^ (h << 16) ^ 89_869_747).wrapping_mul(3_644_798_167));
            }
            acc ^ elements.len() as i64
        }
        // An object without a hash of its own, by identity.
        _ => key.digest() as i64,
    })
}
