//! Python's built-in functions and types.

use crate::intrinsic::Intrinsic;
use crate::library::builtin_type::BuiltinType;
use crate::library::descriptor_kind::DescriptorKind;
use crate::library::exception_class::ExceptionClass;
use crate::library::exception_family::ExceptionFamily;
use crate::library::exceptions::Exceptions;
use crate::library::file_mode::FileMode;
use crate::library::file_opening::FileOpening;
use crate::library::format::{format_value, interpolate, is_exception, py_ascii, py_repr, py_str};
use crate::library::helpers::{Outcome, arg, fail, float, integer, intrinsic, native, opt, text};
use crate::library::hidden_member::HiddenMember;
use crate::library::kind::Kind;
use crate::library::line_endings::LineEndings;
use crate::library::modules::os_error;
use crate::library::own_classes::OwnClasses;
use crate::library::plain_class::PlainClass;
use crate::library::py_file::PyFile;
use crate::library::py_set::PySet;
use crate::library::python_host::PythonHost;
use crate::library::struct_iter::StructIter;
use crate::library::super_proxy::SuperProxy;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{
    Arguments, Class, Cursor, ErrorKind, Exception, Fault, Interpreter, Lazy, Map, Native, Steps,
    Value,
};
use uast_semantic::BinaryOp;

pub(crate) fn builtins(exceptions: &Exceptions) -> Map {
    let mut m = Map::new();
    for (name, class) in exceptions.named() {
        m.insert_str(name, Value::Class(class.clone()));
    }
    let mut object_members = Map::new();
    // `object.__new__(cls)`: an object of `cls` whose `__init__` has not run.
    let object_new = native("__new__", |i, a| match arg(i, &a, 0, "cls")? {
        Value::Class(class) => Ok(i.allocate(&class)),
        other => {
            let kind = crate::library::sys_module::class_name(i, &other);
            let message = format!("object.__new__(X): X is not a type object ({kind})");
            Err(fail(i, ErrorKind::Type, message))
        }
    });
    object_members.insert_str("__new__", object_new.clone());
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
    let object = Value::Class(Rc::new(Class {
        name: "object".into(),
        bases: vec![],
        members: RefCell::new(object_members),
        constructor: "__init__".into(),
        resolution: Default::default(),
    }));
    // Its `__new__` is bound to it, as CPython's is.
    crate::library::helpers::owned_by(object_new, &object);
    m.insert_str("object", object);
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
        Intrinsic::Type.symbol(),
        Value::Class(Rc::new(Class {
            name: "type".into(),
            bases: vec![],
            members: RefCell::new(type_members),
            constructor: "__init__".into(),
            resolution: Default::default(),
        })),
    );
    intrinsic(&mut m, Intrinsic::Bases, bases);
    // What `locals()` gives for a name not bound yet, which it leaves out.
    m.insert_str(Intrinsic::Unbound.symbol(), Value::Opaque(Rc::new(Unbound)));
    intrinsic(&mut m, Intrinsic::Locals, |i, a| {
        let snapshot = arg(i, &a, 0, "names")?;
        Ok(Value::map(bound(&snapshot)))
    });
    intrinsic(&mut m, Intrinsic::ClassLocalsSync, |i, a| {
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
    });
    intrinsic(&mut m, Intrinsic::ClassLocals, class_locals);
    intrinsic(&mut m, Intrinsic::ClassOwn, class_own);
    crate::library::match_builtins::insert(&mut m);
    intrinsic(&mut m, Intrinsic::MadeClass, made_class);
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
    m.insert_str(
        "int",
        native("int", crate::library::number_constructors::int),
    );
    m.insert_str(
        "float",
        native("float", crate::library::number_constructors::float),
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
                let said = i.call(&f, Arguments::new(vec![v.clone()]))?;
                return Ok(Value::Int(said_length(i, &said)?));
            }
            // An object of the program's has a length only when its class
            // gives it one, or the value it extends has one: being
            // iterable gives none.
            if let Value::Object(o) = &v
                && o.class.member("__len__").is_none()
                && i.host().unwrap(&v).is_none()
            {
                let class = crate::library::sys_module::class_name(i, &v);
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("object of type '{class}' has no len()"),
                ));
            }
            // An iterator has no length: counting would use it up.
            if v.opaque::<Lazy>().is_some()
                || v.opaque::<Cursor>().is_some()
                || v.opaque::<uast_eval::Generator>().is_some()
                || v.opaque::<StructIter>().is_some()
                || i.host().steps_itself(&v)
            {
                let class = crate::library::sys_module::class_name(i, &v);
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("object of type '{class}' has no len()"),
                ));
            }
            Ok(Value::Int(i.length(&v)? as i128))
        }),
    );
    m.insert_str("print", native("print", print));
    m.insert_str("range", native("range", range));
    m.insert_str(
        "enumerate",
        native("enumerate", |i, a| {
            let (it, start) = enumerated(i, &a)?;
            let start = match start {
                Some(s) => crate::library::sys_module::index(i, &s)?,
                None => 0,
            };
            let source = crate::library::generators::iterator_of(i, &it)?;
            Ok(lazy(Lazy::Numbered {
                source,
                next: Cell::new(Some(start)),
            }))
        }),
    );
    m.insert_str(
        "zip",
        native("zip", |i, a| {
            if a.keywords.len() > 1 {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!(
                        "zip() takes at most 1 keyword argument ({} given)",
                        a.keywords.len()
                    ),
                ));
            }
            if let Some((name, _)) = a.keywords.iter().find(|(name, _)| &**name != "strict") {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("zip() got an unexpected keyword argument '{name}'"),
                ));
            }
            let strict = match a.keyword("strict") {
                Some(strict) => i.truth(strict)?,
                None => false,
            };
            let mut sources = Vec::with_capacity(a.positional.len());
            for v in &a.positional {
                sources.push(crate::library::generators::iterator_of(i, v)?);
            }
            Ok(lazy(Lazy::Together { sources, strict }))
        }),
    );
    m.insert_str(
        "map",
        native("map", |i, a| {
            no_keywords(i, &a, "map")?;
            if a.positional.len() < 2 {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    "map() must have at least two arguments.",
                ));
            }
            let function = arg(i, &a, 0, "function")?;
            let mut sources = Vec::with_capacity(a.positional.len() - 1);
            for v in &a.positional[1..] {
                sources.push(crate::library::generators::iterator_of(i, v)?);
            }
            Ok(lazy(Lazy::Mapped { function, sources }))
        }),
    );
    m.insert_str(
        "filter",
        native("filter", |i, a| {
            no_keywords(i, &a, "filter")?;
            exactly(i, &a, "filter", 2)?;
            let test = match arg(i, &a, 0, "function")? {
                Value::None => None,
                test => Some(test),
            };
            let it = arg(i, &a, 1, "iterable")?;
            let source = crate::library::generators::iterator_of(i, &it)?;
            Ok(lazy(Lazy::Chosen { test, source }))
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
    m.insert_str("reversed", native("reversed", reversed));
    m.insert_str(
        "sum",
        native("sum", |i, a| {
            let it = arg(i, &a, 0, "iterable")?;
            let mut total = opt(&a, 1, "start").unwrap_or(Value::Int(0));
            // Each element is added as it is given: adding may change
            // what is yet to come.
            let mut steps = i.steps(&it)?;
            while let Some(v) = i.step(&mut steps)? {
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
            // No further than the first that is true: the rest is not
            // asked for.
            let mut steps = i.steps(&it)?;
            while let Some(v) = i.step(&mut steps)? {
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
            // No further than the first that is false.
            let mut steps = i.steps(&it)?;
            while let Some(v) = i.step(&mut steps)? {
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
                        ExceptionClass::TypeError,
                        vec![Value::str("iter(v, w): v must be callable")],
                    ));
                }
                let module = i.import("_sequence_iteration")?;
                let class = i.member(&module, "CallableIterator")?;
                return i.call(&class, Arguments::new(vec![v, sentinel]));
            }
            if v.opaque::<Cursor>().is_some()
                || v.opaque::<Lazy>().is_some()
                || v.opaque::<StructIter>().is_some()
            {
                return Ok(v);
            }
            // An open file is its own iterator, over the lines it has left.
            if v.opaque::<PyFile>().is_some() {
                let own = i.member(&v, "__iter__")?;
                return i.call(&own, Arguments::default());
            }
            crate::library::generators::iterator_of(i, &v)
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
                    (None, None) => Err(raise(i, ExceptionClass::StopIteration, vec![])),
                };
            }
            if let Some(made) = v.opaque::<Lazy>() {
                return match (i.advance(made)?, a.positional.get(1)) {
                    (Some(value), _) => Ok(value),
                    (None, Some(default)) => Ok(default.clone()),
                    (None, None) => Err(raise(i, ExceptionClass::StopIteration, vec![])),
                };
            }
            if let Some(records) = v.opaque::<StructIter>() {
                return match (records.next_record(), a.positional.get(1)) {
                    (Some(value), _) => Ok(value),
                    (None, Some(default)) => Ok(default.clone()),
                    (None, None) => Err(raise(i, ExceptionClass::StopIteration, vec![])),
                };
            }
            if let Some(scanner) = v.opaque::<crate::library::py_scanner::PyScanner>() {
                return match (scanner.step(i)?, a.positional.get(1)) {
                    (Some(value), _) => Ok(value),
                    (None, Some(default)) => Ok(default.clone()),
                    (None, None) => Err(raise(i, ExceptionClass::StopIteration, vec![])),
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
            let Some(cursor) = v.opaque::<Cursor>() else {
                return Err(i.fault(Fault::Next { value: v }));
            };
            match (cursor.step(), a.positional.get(1)) {
                (Some(value), _) => Ok(value),
                (None, Some(default)) => Ok(default.clone()),
                (None, None) => Err(raise(i, ExceptionClass::StopIteration, vec![])),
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
                        let kind = crate::library::type_name::of_class(&object.class);
                        return Err(fail(
                            i,
                            ErrorKind::Attribute,
                            format!("'{kind}' object has no attribute '{name}'"),
                        ));
                    }
                }
                Value::Class(class) => {
                    if let Some(refused) = kept_by_every_type(i, &class.name, &name) {
                        return Err(refused);
                    }
                    class.members.borrow_mut().remove(&n).ok();
                }
                // A named tuple type is a class of the program's.
                Value::Native(native) if crate::library::named_tuples::is_type(native) => {
                    if let Some(refused) = kept_by_every_type(i, &native.name, &name) {
                        return Err(refused);
                    }
                    if native
                        .fields
                        .borrow_mut()
                        .remove(&n)
                        .ok()
                        .flatten()
                        .is_none()
                    {
                        let message =
                            format!("type object '{}' has no attribute '{name}'", native.name);
                        return Err(fail(i, ErrorKind::Attribute, message));
                    }
                    crate::library::named_tuples::changed(native, &name, None);
                }
                Value::Map(map) => {
                    map.borrow_mut().remove(&n).ok();
                }
                other => {
                    let message = if crate::library::named_tuple_types::is_field(i, other, &name) {
                        "can't delete attribute".to_string()
                    } else {
                        let kind = crate::library::sys_module::class_name(i, other);
                        format!(
                            "'{kind}' object has no attribute '{name}' and no __dict__ for \
                             setting new attributes"
                        )
                    };
                    return Err(fail(i, ErrorKind::Attribute, message));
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
            // An object whose class has a `__dir__` of its own lists what
            // that gives, sorted.
            if let Value::Object(_) = &o
                && let Some(method) = i.special_member(&o, "__dir__")?
            {
                let listed = i.call(&method, Arguments::default())?;
                let listed = i.elements(&listed)?;
                // Sorted as `sorted` sorts them, whatever they are: names
                // that do not compare are a TypeError.
                let listed = sort(i, listed, None, false)?;
                return Ok(Value::list(listed));
            }
            // A module lists the names it holds, or what a `__dir__` it
            // holds gives, sorted (CPython's `module.__dir__`).
            if let Value::Object(object) = &o
                && is_module_object(i, &o)
            {
                let own = object.fields.borrow().get_str("__dir__");
                let listed = match own {
                    Some(method) => {
                        let listed = i.call(&method, Arguments::default())?;
                        i.elements(&listed)?
                    }
                    None => object
                        .fields
                        .borrow()
                        .keys()
                        .into_iter()
                        .filter(|key| !matches!(key, Value::Str(k) if k.starts_with('$')))
                        .collect(),
                };
                let listed = sort(i, listed, None, false)?;
                return Ok(Value::list(listed));
            }
            // A class whose metaclass has a `__dir__` lists what that
            // gives for the class, sorted.
            if let Value::Class(class) = &o
                && let Some(Value::Class(meta)) = class.member(HiddenMember::Metaclass.key())
                && let Some(method) = i.special_member_of(&o, &meta, "__dir__")?
            {
                let listed = i.call(&method, Arguments::default())?;
                let listed = i.elements(&listed)?;
                let listed = sort(i, listed, None, false)?;
                return Ok(Value::list(listed));
            }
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
                // answers to are its methods. A module's dict is one too.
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
                // A map whose keys are its attributes (argparse's namespace).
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
        m.insert_str(Intrinsic::Dir.symbol(), dir);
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
                // What argparse's `parse_args` gives, which is a map here.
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
    // `staticmethod` and `classmethod` are types, what they make their
    // objects (`decorator_made`).
    m.insert_str(
        "staticmethod",
        as_type(native("staticmethod", |i, a| {
            let f = arg(i, &a, 0, "function")?;
            Ok(descriptor(
                Native::holding("staticmethod", f, |i, f, a| i.call(f, a)),
                DescriptorKind::Static,
            ))
        })),
    );
    m.insert_str(
        "classmethod",
        as_type(native("classmethod", |i, a| {
            let f = arg(i, &a, 0, "function")?;
            Ok(descriptor(
                Native::class_method_holding("classmethod", f, |i, f, a| i.call(f, a)),
                DescriptorKind::Class,
            ))
        })),
    );
    m.insert_str(
        "property",
        native("property", |i, a| {
            let given = |at: usize, name: &str| match opt(&a, at, name) {
                Some(Value::None) | None => None,
                Some(v) => Some(v),
            };
            let get = given(0, "fget");
            let doc = given(3, "doc");
            Ok(property_of(i, get, given(1, "fset"), given(2, "fdel"), doc))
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
    intrinsic(&mut m, Intrinsic::DeclareMissing, |i, a| {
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
    });
    intrinsic(&mut m, Intrinsic::DeclareGlobalMissing, |i, a| {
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
    });
    intrinsic(&mut m, Intrinsic::UnbindOutside, |i, a| {
        if let Some(Value::Str(name)) = a.positional.first()
            && i.in_current_scope(|_, scope| scope.unbind_outside_members(name)) == Some(false)
        {
            return Err(fail(i, ErrorKind::Name, format!("{name} is not defined")));
        }
        Ok(Value::None)
    });
    intrinsic(&mut m, Intrinsic::UnbindGlobal, |i, a| {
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
    });
    intrinsic(&mut m, Intrinsic::List, |_, a| {
        Ok(Value::list(a.positional))
    });
    intrinsic(&mut m, Intrinsic::Unpack, unpack);
    intrinsic(&mut m, Intrinsic::Tuple, |_, a| {
        Ok(Value::tuple(a.positional))
    });
    intrinsic(&mut m, Intrinsic::Dict, |i, a| {
        let mut out = Map::data();
        for v in &a.positional {
            merge(i, &mut out, v)?;
        }
        Ok(Value::map(out))
    });
    intrinsic(&mut m, Intrinsic::Format, |i, a| interpolate(i, &a));
    intrinsic(&mut m, Intrinsic::Enter, enter);
    intrinsic(&mut m, Intrinsic::SetSlice, |i, a| set_slice(i, &a, true));
    intrinsic(&mut m, Intrinsic::DelSlice, |i, a| set_slice(i, &a, false));
    // `%`: formatting with a string on the left, the remainder otherwise.
    intrinsic(&mut m, Intrinsic::Mod, |i, a| {
        let left = arg(i, &a, 0, "left")?;
        let right = arg(i, &a, 1, "right")?;
        match percent(i, &left, &right) {
            Some(formatted) => formatted,
            None => i.binary(BinaryOp::Modulo, &left, &right),
        }
    });
    crate::library::in_place::insert(&mut m);
    intrinsic(&mut m, Intrinsic::Positive, |i, a| {
        let v = arg(i, &a, 0, "x")?;
        positive(i, v)
    });
    intrinsic(&mut m, Intrinsic::Public, |i, a| {
        let module = arg(i, &a, 0, "module")?;
        // A module's names are its namespace's, which are its fields.
        // What its `__all__` names are its attributes, as CPython reads
        // them: its own `__getattr__` may give one it does not hold
        // (PEP 562), and one it cannot give is an error.
        let (map, all) = match &module {
            Value::Map(map) => (map.clone(), map.borrow().get_str("__all__")),
            Value::Object(object) => {
                let mut all = module_all(i, &module)?;
                // A package's `__all__` may list submodules not
                // imported yet. CPython's star import imports them all
                // first, going through the list as it is then (a
                // submodule may add to it), then reads the names from
                // the package as it then is, `__all__` among them.
                let package = object.fields.borrow().get_str("__path__").is_some();
                if let Some(listed) = &all
                    && package
                {
                    let mut names = i.steps(listed)?;
                    while let Some(name) = i.step(&mut names)? {
                        let n = text(i, &name)?;
                        match i.member(&module, &n) {
                            Ok(_) => {}
                            Err(e) if is_attribute_error(i, &e) => {
                                package_child(i, &object.fields, &n)?;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    all = module_all(i, &module)?;
                }
                (object.fields.clone(), all)
            }
            // What is neither (a module that put `None` in its own
            // place as it loaded) has no names to give.
            _ => {
                return Err(raise(
                    i,
                    ExceptionClass::ImportError,
                    vec![Value::str(
                        "from-import-* object has no __dict__ and no __all__",
                    )],
                ));
            }
        };
        let mut out = Map::new();
        if let Some(all) = all {
            // Through the list as it is while its names are read: a
            // module's own `__getattr__` may add to it.
            let mut names = i.steps(&all)?;
            while let Some(name) = i.step(&mut names)? {
                let n = text(i, &name)?;
                let value = match &module {
                    Value::Object(_) => i.member(&module, &n)?,
                    _ => match map.borrow().get_str(&n) {
                        Some(v) => v,
                        None => continue,
                    },
                };
                out.insert_str(&n, value);
            }
        } else {
            let map = map.borrow();
            for (k, v) in map.iter() {
                if let Value::Str(k) = k
                    && !k.starts_with('_')
                {
                    out.insert_str(k, v.clone());
                }
            }
        }
        Ok(Value::map(out))
    });
    intrinsic(&mut m, Intrinsic::ImportDotted, |i, a| {
        let name = arg(i, &a, 0, "name")?;
        let name = text(i, &name)?;
        import_dotted(i, &name)
    });
    // `raise value from cause`: the exception to raise, recording its
    // cause; a class on either side stands for an instance made bare.
    intrinsic(&mut m, Intrinsic::RaiseFrom, |i, a| {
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
    });
    intrinsic(&mut m, Intrinsic::ImportFrom, |i, a| {
        let module = arg(i, &a, 0, "module")?;
        let name = arg(i, &a, 1, "name")?;
        let member = arg(i, &a, 2, "member")?;
        let member = text(i, &member)?;
        match i.member(&module, &member) {
            Ok(v) => Ok(v),
            // Only a missing attribute is looked for as a submodule:
            // anything else the lookup raised (a module's own
            // `__getattr__` may raise anything) is the error.
            Err(e) if !is_attribute_error(i, &e) => Err(e),
            Err(_) => {
                let name = text(i, &name)?;
                // A submodule not yet imported. When there is no such
                // submodule the member is what is missing; when there is
                // one, why it failed to load is what to report.
                let dotted = format!("{name}.{member}");
                match import_dotted(i, &dotted) {
                    Ok(v) => Ok(v),
                    // Neither a member nor a submodule: an ImportError,
                    // as Python raises it, naming the module's file.
                    Err(failed) if no_module(&failed, &dotted) => {
                        Err(cannot_import(i, &module, &name, &member))
                    }
                    Err(failed) => Err(failed),
                }
            }
        }
    });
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

/// The `__all__` attribute of the module `module`, read as an attribute
/// (its own `__getattr__` may give it): `None` when it has none.
fn module_all(i: &mut Interpreter, module: &Value) -> Result<Option<Value>, Exception> {
    match i.member(module, "__all__") {
        Ok(all) => Ok(Some(all)),
        Err(e) if is_attribute_error(i, &e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The submodule `child` of the package whose namespace is `namespace`,
/// imported now: `None` when it is no package, or has no such submodule.
/// An error the submodule's own code raises is the error.
fn package_child(
    i: &mut Interpreter,
    namespace: &Rc<RefCell<Map>>,
    child: &str,
) -> Result<Option<Value>, Exception> {
    let package = {
        let namespace = namespace.borrow();
        if namespace.get_str("__path__").is_none() {
            return Ok(None);
        }
        match namespace.get_str("__name__") {
            Some(Value::Str(name)) => name,
            _ => return Ok(None),
        }
    };
    let dotted = format!("{package}.{child}");
    match import_dotted(i, &dotted) {
        Ok(module) => Ok(Some(module)),
        Err(failed) if no_module(&failed, &dotted) => Ok(None),
        Err(failed) => Err(failed),
    }
}

/// The ImportError `from name import member` raises when `module` has no
/// such member and there is no such submodule, in CPython's words: they
/// name the module's file, or say its location is unknown. The error's
/// `name` and `path` are the module's name and file, as CPython's are.
fn cannot_import(i: &mut Interpreter, module: &Value, name: &str, member: &str) -> Exception {
    let file = match module {
        Value::Object(object) => object.fields.borrow().get_str("__file__"),
        Value::Map(map) => map.borrow().get_str("__file__"),
        _ => None,
    };
    let (place, path) = match file {
        Some(Value::Str(file)) => (file.to_string(), Value::Str(file)),
        _ => ("unknown location".to_string(), Value::None),
    };
    let message = format!("cannot import name '{member}' from '{name}' ({place})");
    let e = raise(i, ExceptionClass::ImportError, vec![Value::str(message)]);
    if let Value::Object(object) = &e.value {
        let mut fields = object.fields.borrow_mut();
        fields.insert_str("name", Value::str(name));
        fields.insert_str("path", path);
    }
    e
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

/// Whether a native is one of Python's own types, which is itself a
/// `type`, rather than a function.
pub(crate) fn is_builtin_type(native: &Native) -> bool {
    BuiltinType::of(native).is_some_and(BuiltinType::known_by_name)
        || native
            .fields
            .try_borrow()
            .is_ok_and(|f| f.has_str(HiddenMember::Kind.key()))
        || crate::library::named_tuples::is_type(native)
}

/// `function` as one of Python's types: an instance of `type`, shown as
/// a class.
pub(crate) fn as_type(function: Value) -> Value {
    if let Value::Native(native) = &function {
        native
            .fields
            .borrow_mut()
            .insert_str(HiddenMember::Kind.key(), Value::Bool(true));
    }
    function
}

/// The value an iterator that makes its elements when asked is.
fn lazy(made: Lazy) -> Value {
    Value::Opaque(Rc::new(made))
}

/// Python's type for `value`, when it is an iterator that makes its
/// elements when asked and has a type of its own here.
pub(crate) fn lazy_kind(value: &Value) -> Option<BuiltinType> {
    value.opaque::<Lazy>().and_then(lazy_type)
}

/// The iterable and the start `enumerate` was given, as CPython reads
/// them: one or two arguments, and by name only `iterable` alone, `start`
/// after the iterable, or the two in either order.
fn enumerated(i: &mut Interpreter, a: &Arguments) -> Result<(Value, Option<Value>), Exception> {
    let invalid = |i: &mut Interpreter, name: &str| {
        fail(
            i,
            ErrorKind::Type,
            format!("'{name}' is an invalid keyword argument for enumerate()"),
        )
    };
    let named: Vec<(&str, &Value)> = a.keywords.iter().map(|(k, v)| (&**k, v)).collect();
    match (a.positional.as_slice(), named.as_slice()) {
        ([it], []) => Ok((it.clone(), None)),
        ([it, start], []) => Ok((it.clone(), Some(start.clone()))),
        ([], [("iterable", it)]) => Ok(((*it).clone(), None)),
        ([], [(other, _)]) => Err(invalid(i, other)),
        ([it], [("start", start)]) => Ok((it.clone(), Some((*start).clone()))),
        ([_], [(other, _)]) => Err(invalid(i, other)),
        ([], [("start", start), ("iterable", it)]) | ([], [("iterable", it), ("start", start)]) => {
            Ok(((*it).clone(), Some((*start).clone())))
        }
        // The first name that is out of place.
        ([], [("start", _), (other, _)]) | ([], [("iterable", _), (other, _)]) => {
            Err(invalid(i, other))
        }
        ([], [(other, _), _]) => Err(invalid(i, other)),
        ([], _) => Err(fail(
            i,
            ErrorKind::Type,
            "enumerate() missing required argument 'iterable'",
        )),
        (given, named) => Err(fail(
            i,
            ErrorKind::Type,
            format!(
                "enumerate() takes at most 2 arguments ({} given)",
                given.len() + named.len()
            ),
        )),
    }
}

/// The length an object's `__len__` said, as CPython takes it: a whole
/// number (its `__index__` is asked), not below zero, and no more than
/// an index holds.
fn said_length(i: &mut Interpreter, said: &Value) -> Result<i128, Exception> {
    let length = crate::library::sys_module::index(i, said)?;
    if length < 0 {
        return Err(fail(i, ErrorKind::Value, "__len__() should return >= 0"));
    }
    if length > i128::from(i64::MAX) {
        return Err(fail(
            i,
            ErrorKind::Overflow,
            "cannot fit 'int' into an index-sized integer",
        ));
    }
    Ok(length)
}

/// Refuses arguments given by name to `name`, which takes none so.
fn no_keywords(i: &mut Interpreter, a: &Arguments, name: &str) -> Result<(), Exception> {
    match a.keywords.is_empty() {
        true => Ok(()),
        false => Err(fail(
            i,
            ErrorKind::Type,
            format!("{name}() takes no keyword arguments"),
        )),
    }
}

/// Refuses any number of arguments but `count` to `name`.
fn exactly(i: &mut Interpreter, a: &Arguments, name: &str, count: usize) -> Result<(), Exception> {
    let given = a.positional.len();
    if given == count {
        return Ok(());
    }
    let plural = if count == 1 { "" } else { "s" };
    Err(fail(
        i,
        ErrorKind::Type,
        format!("{name} expected {count} argument{plural}, got {given}"),
    ))
}

/// Python's type for `made`, where it has one of its own here.
fn lazy_type(made: &Lazy) -> Option<BuiltinType> {
    match made {
        Lazy::Numbered { .. } => Some(BuiltinType::Enumerate),
        Lazy::Together { .. } => Some(BuiltinType::Zip),
        Lazy::Mapped { .. } => Some(BuiltinType::Map),
        Lazy::Chosen { .. } => Some(BuiltinType::Filter),
        Lazy::Backwards { .. } => None,
    }
}

/// `reversed(sequence)`: an iterator from its last element to its first.
/// A class's own `__reversed__` says what that is; a list is read as it
/// is at each step; what has a length and takes whole numbers is asked
/// for each element by its number.
fn reversed(i: &mut Interpreter, a: Arguments) -> Outcome {
    no_keywords(i, &a, "reversed")?;
    exactly(i, &a, "reversed", 1)?;
    let sequence = arg(i, &a, 0, "sequence")?;
    let refused = |i: &mut Interpreter, sequence: &Value| {
        let class = crate::library::sys_module::class_name(i, sequence);
        fail(
            i,
            ErrorKind::Type,
            format!("'{class}' object is not reversible"),
        )
    };
    if let Value::Object(_) = &sequence {
        // Found and bound as Python finds a special method: a class's own
        // `__reversed__` is called, and a `staticmethod` or `classmethod`
        // one is bound before it is.
        match i.special_member(&sequence, "__reversed__")? {
            Some(Value::None) => return Err(refused(i, &sequence)),
            Some(own) => return i.call(&own, Arguments::new(vec![])),
            None => {}
        }
    }
    let kept = match &sequence {
        Value::Object(_) => i.host().unwrap(&sequence),
        _ => None,
    };
    match kept.as_ref().unwrap_or(&sequence) {
        Value::List(list) => Ok(lazy(Lazy::backwards(list.clone()))),
        // What cannot change, or is gone through as it is now.
        Value::Tuple(_) | Value::Str(_) | Value::Bytes(_) | Value::Map(_) => {
            let mut elements = i.elements(&sequence)?;
            elements.reverse();
            Ok(Value::Opaque(Rc::new(Cursor::over(elements))))
        }
        // A dict's keys, values or items.
        view @ Value::Opaque(_) if view.opaque::<PySet>().is_some_and(|set| set.view) => {
            let mut elements = i.elements(view)?;
            elements.reverse();
            Ok(Value::Opaque(Rc::new(Cursor::over(elements))))
        }
        // A sequence of the program's: what takes whole numbers, asked
        // how long it is now.
        Value::Object(object) if object.class.member("__getitem__").is_some() => {
            let Some(length) = object.class.member("__len__") else {
                let class = crate::library::sys_module::class_name(i, &sequence);
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("object of type '{class}' has no len()"),
                ));
            };
            let length = i.call(&length, Arguments::new(vec![sequence.clone()]))?;
            let length = Value::Int(said_length(i, &length)?);
            let module = i.import("_sequence_iteration")?;
            let class = i.member(&module, "reversed")?;
            i.call(&class, Arguments::new(vec![sequence.clone(), length]))
        }
        _ => Err(refused(i, &sequence)),
    }
}

/// A `property` of `get`, `set` and `delete`, described by `doc`, or
/// without it by its getter's docstring, as CPython's is.
pub(crate) fn property_of(
    i: &mut Interpreter,
    get: Option<Value>,
    set: Option<Value>,
    delete: Option<Value>,
    doc: Option<Value>,
) -> Value {
    let (doc, doc_of_get) = match (doc, &get) {
        (Some(doc), _) => (doc, false),
        (None, Some(get)) => (i.member(get, "__doc__").unwrap_or(Value::None), true),
        (None, None) => (Value::None, false),
    };
    Value::Opaque(Rc::new(uast_eval::Accessor {
        get,
        set,
        delete,
        doc,
        doc_of_get,
    }))
}

/// `T.__new__(class, ...)` of Python's type `builtin` (`T`) for a class
/// that is no class of the program: `T` itself, a named tuple type when
/// `T` is `tuple`, or what is refused in CPython's words. `given` is what
/// follows the class.
fn new_of_type(
    i: &mut Interpreter,
    builtin: &Rc<Native>,
    class: Value,
    given: Arguments,
) -> Outcome {
    let of = &builtin.name;
    let other = match &class {
        Value::Native(native) if Rc::ptr_eq(native, builtin) => return i.call(&class, given),
        Value::Native(native)
            if BuiltinType::Tuple.is(builtin)
                && crate::library::named_tuples::shape_of(native).is_some() =>
        {
            // Names are refused unless the type has an `__init__` of its
            // own to take them, as CPython's tuple refuses them.
            if !given.keywords.is_empty() && !native.fields.borrow().has_str("__init__") {
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    "tuple() takes no keyword arguments",
                ));
            }
            let items = match given.positional.as_slice() {
                [] => Vec::new(),
                [items] => i.elements(items)?,
                more => {
                    let message = format!("tuple expected at most 1 argument, got {}", more.len());
                    return Err(fail(i, ErrorKind::Type, message));
                }
            };
            return crate::library::named_tuple_types::of_class(i, &class, items);
        }
        Value::Native(native) if is_builtin_type(native) => Some(native.name.clone()),
        _ => None,
    };
    let message = match other {
        Some(name) => format!("{of}.__new__({name}): {name} is not a subtype of {of}"),
        None => {
            let kind = crate::library::sys_module::class_name(i, &class);
            format!("{of}.__new__(X): X is not a type object ({kind})")
        }
    };
    Err(fail(i, ErrorKind::Type, message))
}

/// The class Python's type `native` is as a base: its objects keep a value
/// of the type, made by `__new__` (or `__init__` for a type whose values
/// change), which is what they are wherever the class does not say
/// otherwise.
pub(crate) fn type_class(i: &mut Interpreter, builtin: &Rc<Native>) -> Value {
    let kind = BuiltinType::of(builtin);
    if let Some(kind) = kind
        && let Some(host) = i.host_as::<PythonHost>()
        && let Some(class) = host.type_classes.get(&kind)
    {
        return class.clone();
    }
    let mut members = Map::new();
    members.insert_str(HiddenMember::Builtin.key(), Value::Native(builtin.clone()));
    let make = Value::Native(builtin.clone());
    let changes = kind.is_some_and(BuiltinType::mutable);
    let new_make = make.clone();
    let new_of = builtin.clone();
    let new = native("__new__", move |i, a| {
        let mut a = a;
        if a.positional.is_empty() {
            let message = format!("{}.__new__(): not enough arguments", new_of.name);
            return Err(fail(i, ErrorKind::Type, message));
        }
        let class = a.positional.remove(0);
        let given = if changes { Arguments::default() } else { a };
        let Value::Class(class) = class else {
            return new_of_type(i, &new_of, class, given);
        };
        let value = i.call(&new_make, given)?;
        let object = i.allocate(&class);
        if let Value::Object(o) = &object {
            o.fields
                .borrow_mut()
                .insert_str(HiddenMember::Value.key(), value);
        }
        Ok(object)
    });
    // Bound to the type, as CPython's `tuple.__new__` is.
    let new = crate::library::helpers::owned_by(new, &make);
    members.insert_str("__new__", new);
    members.insert_str(
        "__init__",
        Native::method("__init__", move |i, a| {
            let mut a = a;
            let this = a.positional.remove(0);
            if changes && (!a.positional.is_empty() || !a.keywords.is_empty()) {
                let value = i.call(&make, a)?;
                if let Value::Object(o) = &this {
                    o.fields
                        .borrow_mut()
                        .insert_str(HiddenMember::Value.key(), value);
                }
            }
            Ok(Value::None)
        }),
    );
    // The type's own hash, found where the type is in a class's order, so
    // that a base after it defining `__eq__` (and so no hash) does not
    // take it away. A type whose values change has none. The hash is
    // named `hash`, as what a value of the type hashes by is, so that an
    // object of the class is a key as its value is.
    let hash = if changes {
        Value::None
    } else {
        Native::method("hash", |i, a| {
            let this = arg(i, &a, 0, "self")?;
            python_hash(i, &this)
        })
    };
    members.insert_str("__hash__", hash);
    let class = Value::Class(Rc::new(Class {
        name: builtin.name.clone(),
        bases: vec![],
        members: RefCell::new(members),
        constructor: "__init__".into(),
        resolution: Default::default(),
    }));
    if let Some(kind) = kind
        && let Some(host) = i.host_as::<PythonHost>()
    {
        host.type_classes.insert(kind, class.clone());
    }
    class
}

/// `str(object, encoding, errors)`: the bytes `object` is, decoded as
/// `bytes.decode` does with the rest of the arguments.
fn decoded(i: &mut Interpreter, object: &Value, a: &Arguments) -> Outcome {
    if crate::library::helpers::text(i, object).is_ok() {
        return Err(fail(i, ErrorKind::Type, "decoding str is not supported"));
    }
    // Bytes and buffers of them are read; that an object says which
    // bytes it is (`__bytes__`) makes it none, and a view that cannot be
    // read as one run of bytes is none here.
    let bytes = match crate::library::bytes_methods::bytes_like(i, object) {
        Ok(Some(bytes)) => bytes,
        _ => {
            let class = crate::library::sys_module::class_name(i, object);
            let message = format!("decoding to str: need a bytes-like object, {class} found");
            return Err(fail(i, ErrorKind::Type, message));
        }
    };
    let rest = Arguments {
        positional: a.positional.iter().skip(1).cloned().collect(),
        keywords: a.keywords.clone(),
    };
    crate::library::bytes_methods::decode(i, &bytes, rest)
}

/// Whether `value` is plainly data, which no class test takes as a class:
/// a number, text, bytes, `None`, a list, or a dict (a module's too).
fn data(value: &Value) -> bool {
    matches!(
        value,
        Value::None
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Float(_)
            | Value::Str(_)
            | Value::Bytes(_)
            | Value::List(_)
            | Value::Map(_)
    )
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
    let own = own_classes(i);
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
            is_instance(value, &derived, &own)
        } else {
            subclass(value, &derived, &own)
        });
    }
    let plain = if instance {
        is_instance(value, class, &own)
            || crate::library::named_tuples::instance_of(i, value, class)
    } else {
        subclass(value, class, &own)
    };
    if plain {
        return Ok(true);
    }
    if let Value::Class(c) = class
        && let Some(Value::Class(meta)) = c.member(HiddenMember::Metaclass.key())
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
                is_instance(value, &registered, &own)
            } else {
                subclass(value, &registered, &own)
            };
            if found {
                return Ok(true);
            }
        }
        if *c.name == *PlainClass::PathLike.name() {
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
        Value::Native(n) if BuiltinType::Type.is(&n) => Ok(i
            .host()
            .global(Intrinsic::Type.symbol())
            .unwrap_or(Value::None)),
        Value::Native(n) if BuiltinType::of(&n).is_some_and(BuiltinType::derivable) => {
            Ok(type_class(i, &n))
        }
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
pub(crate) fn is_attribute_error(i: &mut Interpreter, e: &Exception) -> bool {
    if e.kind == Some(ErrorKind::Attribute) {
        return true;
    }
    match (
        &e.value,
        i.host().global(ExceptionClass::AttributeError.name()),
    ) {
        (Value::Object(o), Some(Value::Class(c))) => o.class.derives(&c),
        _ => false,
    }
}

/// Whether `value` is a module: an object of `types.ModuleType`, the
/// host's class modules are objects of, or of a class deriving from it.
pub(crate) fn is_module_object(i: &mut Interpreter, value: &Value) -> bool {
    let Value::Object(object) = value else {
        return false;
    };
    match plain_class(i, PlainClass::Module) {
        Value::Class(module) => object.class.derives(&module),
        _ => false,
    }
}

/// A class of the host's own with no members, made once, standing for one
/// of Python's types that is not a class here.
pub(crate) fn plain_class(i: &mut Interpreter, which: PlainClass) -> Value {
    match i.host_as::<PythonHost>() {
        Some(host) => plain_class_of(host, which),
        None => Value::None,
    }
}

/// [`plain_class`] from the host itself.
pub(crate) fn plain_class_of(host: &mut PythonHost, which: PlainClass) -> Value {
    host.plain_classes
        .entry(which)
        .or_insert_with(|| {
            let name = which.name();
            let mut members = Map::new();
            // `types.ModuleType`, the class modules are objects of: one it
            // makes, or a class deriving from it makes, knows its name.
            if which == PlainClass::Module {
                members.insert_str(
                    "__init__",
                    Native::method("__init__", |i, a| {
                        let this = arg(i, &a, 0, "self")?;
                        for (name, value) in crate::library::small_modules::module_fields(i, &a, 1)?
                        {
                            i.set_member(&this, name, value)?;
                        }
                        Ok(Value::None)
                    }),
                );
            }
            // An abstract base (`os.PathLike`): classes registered with it
            // count as its subclasses, as `abc.ABCMeta.register` makes them.
            if which == PlainClass::PathLike {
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

/// What the module `module` holds under `name`, read from its namespace
/// without running anything: a module is an object whose fields are its
/// namespace (or, as another language's host may give it, the map).
pub(crate) fn module_holds(module: &Value, name: &str) -> Option<Value> {
    match module {
        Value::Object(object) => object.fields.borrow().get_str(name),
        Value::Map(map) => map.borrow().get_str(name),
        _ => None,
    }
}

/// A module as the program has it: an object of `types.ModuleType` whose
/// fields are `namespace`, so that its `__dict__` is that map and what
/// its code binds is set on it.
pub(crate) fn module_object(host: &mut PythonHost, namespace: Rc<RefCell<Map>>) -> Value {
    let Value::Class(class) = plain_class_of(host, PlainClass::Module) else {
        return Value::Map(namespace);
    };
    // Its keys are data to the program, which reads the module's
    // attributes through the module, never through its dict.
    namespace.borrow_mut().make_data();
    Value::Object(Rc::new(uast_eval::Object {
        class,
        fields: namespace,
        hash: std::cell::Cell::new(None),
        keyed_as: std::cell::OnceCell::new(),
        host_state: std::cell::OnceCell::new(),
    }))
}

/// The class a class definition makes: `class` as its body defined it,
/// or what its metaclass (given, or its bases') makes of it. What CPython's
/// `type.__new__` adds to a class ([`class_members`]) is added here, or by
/// `type.__new__` when a metaclass's `__new__` calls it with the namespace
/// as the body left it (and as the metaclass changed it).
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
    // The metaclass given, or else its bases': a `__metaclass__` the body
    // itself defines is an attribute like any other, as in Python 3.
    let metaclass = match a.positional.get(1) {
        Some(Value::Native(n)) if BuiltinType::Type.is(n) => None,
        Some(given) => Some(given.clone()),
        None => made
            .bases
            .iter()
            .find_map(|base| base.member(HiddenMember::Metaclass.key())),
    };
    let Some(Value::Class(meta)) = metaclass else {
        class_members(&mut made.members.borrow_mut());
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
        let result = i.call(&new, given)?;
        // What `__new__` gave is the metaclass's own to go on with only
        // when it is a class of that metaclass: one it had another
        // metaclass make (or `type` itself) is left as it was made, as
        // CPython leaves it.
        let of_meta = match &result {
            Value::Class(c) => match c.member(HiddenMember::Metaclass.key()) {
                Some(Value::Class(own)) => Rc::ptr_eq(&own, &meta) || own.derives(&meta),
                _ => false,
            },
            _ => false,
        };
        if !of_meta {
            return Ok(result);
        }
        result
    } else {
        let mut members = made.members.borrow().clone();
        class_members(&mut members);
        let result = class_of(&made.name, &made.bases, members);
        init_subclass(i, &result, &a.keywords)?;
        result
    };
    if let Value::Class(c) = &result {
        // A class of a metaclass deriving from this one keeps its own.
        if !matches!(
            c.members.borrow().get_str(HiddenMember::Metaclass.key()),
            Some(Value::Class(_))
        ) {
            c.members
                .borrow_mut()
                .insert_str(HiddenMember::Metaclass.key(), Value::Class(meta.clone()));
        }
        // Its own metaclass's `__init__`, which is this one's or one
        // deriving from it.
        let own = match c.members.borrow().get_str(HiddenMember::Metaclass.key()) {
            Some(Value::Class(own)) => own,
            _ => meta.clone(),
        };
        if let Some(init @ Value::Function(_)) = own.member("__init__") {
            let mut given = vec![result.clone()];
            given.extend(arguments());
            i.call(&init, Arguments::new(given))?;
        }
    }
    Ok(result)
}

/// What CPython's `type.__new__` adds to the namespace a class is made
/// with: a class defining `__eq__` and not `__hash__` has a `__hash__` of
/// None, so that its objects cannot be keys, even when a base hashes its
/// own. Setting `__eq__` on a class once it is made changes nothing.
pub(crate) fn class_members(members: &mut Map) {
    if members.get_str("__eq__").is_some() && members.get_str("__hash__").is_none() {
        members.insert_str("__hash__", Value::None);
    }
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
        members.insert_str(HiddenMember::Metaclass.key(), a.positional[0].clone());
    }
    class_members(&mut members);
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
    let mut module = imported(i, parts[0])?;
    for at in 1..parts.len() {
        let name = parts[..=at].join(".");
        // A package that put `None` in its own place as it loaded has no
        // submodules: CPython refuses one before looking for it.
        if matches!(module, Value::None) {
            let parent = parts[..at].join(".");
            let message = format!("No module named '{name}'; '{parent}' is not a package");
            return Err(module_not_found(i, message, &name));
        }
        let child = imported(i, &name)?;
        i.set_member(&module, parts[at], child.clone())?;
        module = child;
    }
    Ok(module)
}

/// The module `name`, imported. `None` in `sys.modules` under its name
/// when the import starts halts it, as in CPython: a ModuleNotFoundError
/// naming it. A module that puts `None` there itself as it loads is `None`
/// to the import that loaded it.
fn imported(i: &mut Interpreter, name: &str) -> Outcome {
    if !matches!(i.host().bound_module(name), Some(Some(Value::None))) {
        return i.import(name);
    }
    let message = format!("import of {name} halted; None in sys.modules");
    Err(module_not_found(i, message, name))
}

/// A ModuleNotFoundError saying `message`, for the module `name`.
fn module_not_found(i: &mut Interpreter, message: String, name: &str) -> Exception {
    let e = raise(
        i,
        ExceptionClass::ModuleNotFoundError,
        vec![Value::str(message)],
    );
    if let Value::Object(object) = &e.value {
        object
            .fields
            .borrow_mut()
            .insert_str("name", Value::str(name));
    }
    e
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
        // Each element is put in as it is given: hashing it may change
        // what is yet to come.
        let mut steps = i.steps(v)?;
        while let Some(e) = i.step(&mut steps)? {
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
            let mut steps = i.steps(other)?;
            let mut at = 0;
            while let Some(given) = i.step(&mut steps)? {
                let (key, value) = pair(i, &given, at)?;
                at += 1;
                let key = i.key_for(&key, out)?;
                if out.insert(key.clone(), value).is_err() {
                    return Err(i.fault(Fault::NoKey { key }));
                }
            }
        }
    }
    Ok(())
}

/// The key and the value the element at `at` of a sequence of pairs
/// gives, refused in CPython's words: one that is not iterable, or that
/// holds other than two.
pub(crate) fn pair(
    i: &mut Interpreter,
    given: &Value,
    at: usize,
) -> Result<(Value, Value), Exception> {
    let mut parts = match i.elements(given) {
        Ok(parts) => parts,
        Err(e) if crate::library::helpers::is_type_error(i, &e) => {
            return Err(fail(
                i,
                ErrorKind::Type,
                format!("cannot convert dictionary update sequence element #{at} to a sequence"),
            ));
        }
        Err(e) => return Err(e),
    };
    let length = parts.len();
    match (parts.pop(), parts.pop(), parts.is_empty()) {
        (Some(value), Some(key), true) => Ok((key, value)),
        _ => Err(fail(
            i,
            ErrorKind::Value,
            format!("dictionary update sequence element #{at} has length {length}; 2 is required"),
        )),
    }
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
    let kind = match v {
        Value::Object(o) => return Value::Class(o.class.clone()),
        Value::Str(_) => BuiltinType::Str,
        Value::Bytes(_) => BuiltinType::Bytes,
        Value::Int(_) => BuiltinType::Int,
        Value::Float(_) => BuiltinType::Float,
        Value::Bool(_) => BuiltinType::Bool,
        Value::List(_) => BuiltinType::List,
        Value::Tuple(_) => BuiltinType::Tuple,
        Value::Map(_) => BuiltinType::Dict,
        Value::Opaque(_) if v.opaque::<PySet>().is_some_and(|s| s.view) => {
            return plain_class(i, PlainClass::DictKeys);
        }
        Value::Opaque(_) if v.opaque::<PySet>().is_some_and(|s| s.frozen) => BuiltinType::Frozenset,
        Value::Opaque(_) if v.opaque::<PySet>().is_some() => BuiltinType::Set,
        Value::None => return value_type(i, Kind::NoneType),
        Value::Class(c) => match c.member(HiddenMember::Metaclass.key()) {
            Some(meta) => return meta,
            None => BuiltinType::Type,
        },
        // The types the `types` module names.
        Value::Function(_) => return value_type(i, Kind::Function),
        // A built-in bound to an object is a built-in, as CPython's
        // `obj.__format__` is, not a method with a `__func__` of code.
        Value::Method(m) if matches!(m.function, Value::Native(_)) => {
            return value_type(i, Kind::Builtin);
        }
        Value::Method(_) => return value_type(i, Kind::Method),
        // What `staticmethod(f)` or `classmethod(f)` made is of that type.
        Value::Native(n) if decorator_made(n) => {
            return i.host().global(&n.name).unwrap_or(Value::None);
        }
        Value::Native(n) if is_builtin_type(n) => BuiltinType::Type,
        Value::Native(_) => return value_type(i, Kind::Builtin),
        Value::Opaque(_) if v.opaque::<uast_eval::SliceValue>().is_some() => BuiltinType::Slice,
        Value::Opaque(_) if v.opaque::<uast_eval::Accessor>().is_some() => BuiltinType::Property,
        Value::Opaque(_) if v.opaque::<PyFile>().is_some() => {
            let class = file_classes(v)[0];
            return match i.import("io") {
                Ok(io) => i.member(&io, class).unwrap_or(Value::None),
                Err(_) => Value::None,
            };
        }
        Value::Opaque(_) if v.opaque::<uast_eval::Generator>().is_some() => {
            return value_type(i, Kind::Generator);
        }
        Value::Opaque(_)
            if v.opaque::<crate::library::not_implemented::NotImplemented>()
                .is_some() =>
        {
            return value_type(i, Kind::NotImplementedType);
        }
        Value::Opaque(_) => v
            .opaque::<Lazy>()
            .and_then(lazy_type)
            .unwrap_or(BuiltinType::Object),
    };
    i.host().global(kind.name()).unwrap_or(Value::None)
}

/// The type values of `kind` have.
fn value_type(i: &mut Interpreter, kind: Kind) -> Value {
    i.host_as::<PythonHost>()
        .and_then(|host| host.kind(kind))
        .unwrap_or(Value::None)
}

/// Python's own `object` and `type`.
fn own_classes(i: &mut Interpreter) -> OwnClasses {
    i.host_as::<PythonHost>()
        .map(|host| host.own_classes.clone())
        .unwrap_or_default()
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

/// Whether `v` is an instance of `class`, as the classes themselves say:
/// everything is one of `object`, which is `own`'s and not whatever
/// class has that name.
fn is_instance(v: &Value, class: &Value, own: &OwnClasses) -> bool {
    match class {
        Value::Tuple(classes) => classes.iter().any(|c| is_instance(v, c, own)),
        Value::Class(c) if own.is_object(c) => true,
        Value::Class(c) => match v {
            Value::Object(o) => o.class.derives(c),
            Value::Class(k) => match k.member(HiddenMember::Metaclass.key()) {
                Some(Value::Class(meta)) => meta.derives(c),
                _ => own.is_type(c),
            },
            Value::Opaque(_) if v.opaque::<PyFile>().is_some() => {
                // A file open() made is an instance of io's classes for it.
                let from_io = matches!(
                    c.members.borrow().get_str("__module__"),
                    Some(Value::Str(m)) if &*m == "io"
                );
                from_io && file_classes(v).contains(&&*c.name)
            }
            _ => false,
        },
        // A named tuple type has the name the program gave it, and is
        // asked as one (`named_tuples::instance_of`).
        Value::Native(n) if crate::library::named_tuples::is_type(n) => false,
        Value::Native(n) => {
            let Some(kind) = BuiltinType::of(n) else {
                // Some other built-in, which an object of a class deriving
                // from it is an instance of.
                return matches!(
                    v,
                    Value::Object(o) if matches!(o.class.member(HiddenMember::Builtin.key()), Some(Value::Native(b)) if b.name == n.name)
                );
            };
            use BuiltinType as T;
            match (kind, v) {
                (T::Kind(Kind::Function | Kind::Method), Value::Object(_)) => false,
                (_, Value::Object(o)) => {
                    matches!(o.class.member(HiddenMember::Builtin.key()), Some(Value::Native(b)) if b.name == n.name)
                }
                (T::Str, Value::Str(_)) => true,
                (T::Bytes, Value::Bytes(_)) => true,
                (T::Int, Value::Int(_) | Value::Bool(_)) => true,
                (T::Float, Value::Float(_)) => true,
                (T::Bool, Value::Bool(_)) => true,
                (T::List, Value::List(_)) => true,
                (T::Tuple, Value::Tuple(_)) => true,
                (T::Dict, Value::Map(_)) => true,
                (T::Set | T::Frozenset, Value::Opaque(_)) => {
                    v.opaque::<PySet>().is_some_and(|s| !s.view)
                }
                (T::Type, Value::Class(_)) => true,
                (T::Type, Value::Native(k)) => is_builtin_type(k),
                (T::Kind(Kind::Function), Value::Function(_)) => true,
                // A built-in bound to an object is a built-in, not a method.
                (T::Kind(Kind::Method), Value::Method(m)) => {
                    !matches!(m.function, Value::Native(_))
                }
                (T::Kind(Kind::Builtin), Value::Native(_)) => true,
                (T::Kind(Kind::Builtin), Value::Method(m)) => {
                    matches!(m.function, Value::Native(_))
                }
                (T::Kind(Kind::NoneType), Value::None) => true,
                (T::Kind(Kind::NotImplementedType), Value::Opaque(_)) => v
                    .opaque::<crate::library::not_implemented::NotImplemented>()
                    .is_some(),
                (T::Slice, Value::Opaque(_)) => v.opaque::<uast_eval::SliceValue>().is_some(),
                (T::Property, Value::Opaque(_)) => v.opaque::<uast_eval::Accessor>().is_some(),
                (T::Kind(Kind::Generator), Value::Opaque(_)) => {
                    v.opaque::<uast_eval::Generator>().is_some()
                }
                (lazy, Value::Opaque(_)) if lazy.lazy() => {
                    v.opaque::<Lazy>().and_then(lazy_type) == Some(lazy)
                }
                // What `staticmethod(f)` and `classmethod(f)` made.
                (T::StaticMethod | T::ClassMethod, Value::Native(made)) => {
                    matches!(made.fields.borrow().get_str(HiddenMember::Descriptor.key()), Some(Value::Opaque(k)) if k.downcast_ref::<DescriptorKind>().is_some_and(|k| k.builtin_type() == kind))
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Whether the class `c` derives from `base`. Every class, and each of
/// Python's own types, derives from `object`, which is `own`'s and not
/// whatever class has that name.
fn subclass(c: &Value, base: &Value, own: &OwnClasses) -> bool {
    match (c, base) {
        (_, Value::Tuple(bases)) => bases.iter().any(|b| subclass(c, b, own)),
        (Value::Class(c), Value::Class(b)) => c.derives(b) || own.is_object(b),
        // A named tuple type has the name the program gave it: it is
        // itself, and what derives from it, whatever it is called.
        (_, Value::Native(b)) if crate::library::named_tuples::is_type(b) => match c {
            Value::Native(c) => Rc::ptr_eq(c, b),
            _ => crate::library::named_tuples::derives_from_type(c, b),
        },
        // And it is a type of tuples.
        (Value::Native(c), Value::Native(b)) if crate::library::named_tuples::is_type(c) => {
            BuiltinType::Tuple.is(b)
        }
        (Value::Native(c), Value::Native(b)) => {
            Rc::ptr_eq(c, b) || (BuiltinType::Bool.is(c) && BuiltinType::Int.is(b))
        }
        (Value::Native(c), Value::Class(b)) => is_builtin_type(c) && own.is_object(b),
        // A metaclass derives from `type`.
        (Value::Class(c), Value::Native(b)) if own.is_type_itself(b) => own.is_metaclass(c),
        // A class deriving from one of Python's own types, which it
        // keeps as its `$builtin`.
        (Value::Class(c), Value::Native(b)) => match c.member(HiddenMember::Builtin.key()) {
            Some(Value::Native(of)) => {
                of.name == b.name || (BuiltinType::Bool.is(&of) && BuiltinType::Int.is(b))
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether `n` is what `staticmethod(f)` or `classmethod(f)` made,
/// which [`descriptor`] marks with its kind.
pub(crate) fn decorator_made(n: &uast_eval::Native) -> bool {
    matches!(
        n.fields.borrow().get_str(HiddenMember::Descriptor.key()),
        Some(Value::Opaque(k)) if k.is::<DescriptorKind>()
    )
}

fn descriptor(made: Value, kind: DescriptorKind) -> Value {
    if let Value::Native(n) = &made {
        n.fields
            .borrow_mut()
            .insert_str(HiddenMember::Descriptor.key(), Value::Opaque(Rc::new(kind)));
    }
    made
}

/// CPython's refusal to delete `name` from the type called `kind`, when
/// `name` is one of what every type has rather than holds.
fn kept_by_every_type(i: &mut Interpreter, kind: &str, name: &str) -> Option<Exception> {
    match name {
        "__module__" | "__doc__" | "__name__" | "__qualname__" | "__bases__" => {
            let message = format!("cannot delete '{name}' attribute of immutable type '{kind}'");
            Some(fail(i, ErrorKind::Type, message))
        }
        "__dict__" | "__mro__" => {
            let message = format!("attribute '{name}' of 'type' objects is not writable");
            Some(fail(i, ErrorKind::Attribute, message))
        }
        _ => None,
    }
}

/// Raises the built-in exception `class`, as the program's builtins name
/// it.
pub(crate) fn raise(i: &mut Interpreter, class: ExceptionClass, args: Vec<Value>) -> Exception {
    let class = i.host().global(class.name());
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
    Err(raise(i, ExceptionClass::SystemExit, vec![code]))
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
pub(crate) fn callable(v: &Value) -> bool {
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
        .and_then(|sys| module_holds(&sys, name));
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

/// `left % right` when `left` is a template that formats: a string or
/// bytes, or an object extending one whose class says nothing itself of
/// `%` (Blink's web_idl `Identifier`, a `str` subclass). The template
/// formats whatever the right side's class would answer, unless that class
/// derives from the left's type and has its own `__rmod__`, which CPython
/// asks first (`'%s' % R('x')` of a `str` subclass `R`); when that
/// declines, the template formats.
pub(crate) fn percent(i: &mut Interpreter, left: &Value, right: &Value) -> Option<Outcome> {
    let extended = match left {
        Value::Object(object) if object.class.member("__mod__").is_none() => i.host().unwrap(left),
        _ => None,
    };
    let template = extended.as_ref().unwrap_or(left);
    if !matches!(template, Value::Str(_) | Value::Bytes(_)) {
        return None;
    }
    if derived_answers_first(i, left, template, right) {
        match i.overloaded(BinaryOp::Modulo, left, right) {
            Ok(Some(answer)) => return Some(Ok(answer)),
            Ok(None) => {}
            Err(e) => return Some(Err(e)),
        }
    }
    match template {
        Value::Str(template) => Some(crate::library::format::percent(i, template, right)),
        Value::Bytes(template) => Some(crate::library::format::percent_bytes(i, template, right)),
        _ => None,
    }
}

/// Whether `right` is an object whose class derives from the type of
/// `left` (whose template, as a string or bytes, is `template`) and says
/// `%` anew from the right, so that Python asks it before `left`.
fn derived_answers_first(
    i: &mut Interpreter,
    left: &Value,
    template: &Value,
    right: &Value,
) -> bool {
    let Value::Object(theirs) = right else {
        return false;
    };
    let Some(reflected) = theirs.class.member("__rmod__") else {
        return false;
    };
    match left {
        Value::Object(ours) => {
            !Rc::ptr_eq(&ours.class, &theirs.class)
                && theirs.class.derives(&ours.class)
                && ours
                    .class
                    .member("__rmod__")
                    .is_none_or(|own| !own.same(&reflected))
        }
        _ => i.host().unwrap(right).is_some_and(|value| {
            std::mem::discriminant(&value) == std::mem::discriminant(template)
        }),
    }
}

/// `+v`: what an object's `__pos__` gives, and otherwise the number `v`
/// is or extends, as a plain number (`+True` is 1, and `+I(2)` of an int
/// subclass the int 2). Anything else is refused, named as it is.
fn positive(i: &mut Interpreter, v: Value) -> Outcome {
    if let Some(pos) = i.special_member(&v, "__pos__")? {
        return i.call(&pos, Arguments::new(vec![]));
    }
    let number = match &v {
        Value::Object(_) => i.host().unwrap(&v),
        _ => None,
    };
    match number.as_ref().unwrap_or(&v) {
        Value::Bool(b) => Ok(Value::Int(i128::from(*b))),
        number @ (Value::Int(_) | Value::Float(_)) => Ok(number.clone()),
        _ => {
            let class = crate::library::sys_module::class_name(i, &v);
            let message = format!("bad operand type for unary +: '{class}'");
            Err(fail(i, ErrorKind::Type, message))
        }
    }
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
    // Each element is weighed as it is given: its key and the comparison
    // may change what is yet to come.
    let mut steps = if a.positional.len() == 1 {
        i.steps(&a.positional[0])?
    } else {
        Steps::Elements(a.positional.clone().into_iter())
    };
    let key = a.keyword("key").cloned();
    let mut best: Option<(Value, Value)> = None;
    while let Some(v) = i.step(&mut steps)? {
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
pub(crate) fn python_hash(i: &mut Interpreter, v: &Value) -> Result<Value, uast_eval::Exception> {
    if let Value::Object(o) = v {
        match o.class.member("__hash__") {
            Some(f @ Value::Function(_)) => return i.call(&f, Arguments::new(vec![v.clone()])),
            // A class saying it has no hash, as one defining `__eq__` and
            // not `__hash__` does, though it extends a value that hashes.
            Some(Value::None) => return Err(i.fault(Fault::NoKey { key: v.clone() })),
            _ => {}
        }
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
