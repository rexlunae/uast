//! What the host adds to values: the methods of Python's built-in types,
//! operators on sets, and iterating the library's own values.

use crate::library::builtin_type::BuiltinType;
use crate::library::container_methods::{list_member, map_member, tuple_member};
use crate::library::exception_class::ExceptionClass;
use crate::library::exception_family::ExceptionFamily;
use crate::library::helpers::method;
use crate::library::kind::Kind;
use crate::library::py_arg_parser::PyArgParser;
use crate::library::py_file::PyFile;
use crate::library::py_match::PyMatch;
use crate::library::py_pattern::PyPattern;
use crate::library::py_scanner::PyScanner;
use crate::library::py_set::PySet;
use crate::library::python_host::PythonHost;
use crate::library::struct_iter::StructIter;
use crate::library::super_proxy::SuperProxy;
use crate::library::{
    argparse_module, bytes_methods, file_methods, re_module, set_methods, str_methods,
};
use std::rc::Rc;
use uast_eval::{Access, BoundMethod, Class, Cursor, ErrorKind, Value};
use uast_semantic::BinaryOp;

/// The member `name` of `value` that Python gives it.
pub(crate) fn member(host: &mut PythonHost, value: &Value, name: &str) -> Option<Value> {
    if name == "__class__" && !matches!(value, Value::Object(_)) {
        // The type of one of Python's own values, as type() gives it.
        let kind = match value {
            Value::Str(_) => BuiltinType::Str,
            Value::Bytes(_) => BuiltinType::Bytes,
            Value::Int(_) => BuiltinType::Int,
            Value::Float(_) => BuiltinType::Float,
            Value::Bool(_) => BuiltinType::Bool,
            Value::List(_) => BuiltinType::List,
            // A named tuple's is the type `namedtuple` made, as type()
            // gives it.
            Value::Tuple(tuple) => match host.named.entry(tuple) {
                Some((_, Some(made))) => return Some(Value::Native(made)),
                _ => BuiltinType::Tuple,
            },
            Value::Map(_) => BuiltinType::Dict,
            Value::Opaque(_) if value.opaque::<PySet>().is_some_and(|s| s.view) => {
                // The same class as type() gives.
                return Some(crate::library::builtins::plain_class_of(
                    host,
                    crate::library::plain_class::PlainClass::DictKeys,
                ));
            }
            Value::Opaque(_) if value.opaque::<PySet>().is_some_and(|s| s.frozen) => {
                BuiltinType::Frozenset
            }
            Value::Opaque(_) if value.opaque::<PySet>().is_some() => BuiltinType::Set,
            // An iterator that makes its elements when asked has the type
            // `type()` gives it, so that `type(m) is map` and
            // `m.__class__ is map` agree.
            Value::Opaque(_) if let Some(kind) = crate::library::builtins::lazy_kind(value) => kind,
            // A generator's, as type() gives it: types.GeneratorType.
            Value::Opaque(_) if value.opaque::<uast_eval::Generator>().is_some() => {
                return host.kind(Kind::Generator);
            }
            // `NotImplemented`'s, as type() gives it.
            Value::Opaque(_)
                if value
                    .opaque::<crate::library::not_implemented::NotImplemented>()
                    .is_some() =>
            {
                return host.kind(Kind::NotImplementedType);
            }
            // A function's, a method's and a built-in's, as type() gives
            // them: a built-in bound to an object is a built-in.
            Value::Function(_) => return host.kind(Kind::Function),
            Value::Method(m) if matches!(m.function, Value::Native(_)) => {
                return host.kind(Kind::Builtin);
            }
            Value::Method(_) => return host.kind(Kind::Method),
            // What `staticmethod(f)` or `classmethod(f)` made, as type()
            // gives it.
            Value::Native(n) if crate::library::builtins::decorator_made(n) => {
                return host.builtins.get_str(&n.name);
            }
            Value::Native(n) if crate::library::builtins::is_builtin_type(n) => BuiltinType::Type,
            Value::Native(_) => return host.kind(Kind::Builtin),
            // What `property(...)` made, as type() gives it.
            Value::Opaque(_) if value.opaque::<uast_eval::Accessor>().is_some() => {
                BuiltinType::Property
            }
            Value::None => {
                // The same type as type() gives: types.NoneType.
                return host.kind(Kind::NoneType);
            }
            Value::Class(c) => match c.member(METACLASS) {
                Some(meta) => return Some(meta),
                None => BuiltinType::Type,
            },
            // A file's io class, as type() gives it, once io is loaded
            // (type() loads it; this cannot import).
            Value::Opaque(_) if value.opaque::<crate::library::py_file::PyFile>().is_some() => {
                let class = crate::library::builtins::file_classes(value)[0];
                let io = host.modules.borrow().get_str("io");
                match io.and_then(|io| crate::library::builtins::module_holds(&io, class)) {
                    Some(class) => return Some(class),
                    None => BuiltinType::Object,
                }
            }
            _ => BuiltinType::Object,
        };
        return host.builtins.get_str(kind.name());
    }
    // `x.__hash__`: none for a value Python cannot hash (a list, a dict, a
    // set, an object whose class defines equality but no hash, as
    // make_copy.py of Blink's web_idl asks), else `hash` bound to it. An
    // object's class's own `__hash__` was found before the host is asked;
    // a class's own, or a type's (`list.__hash__`), is read as the class's
    // or type's members say.
    // `super().__hash__` is the next class's, as a proxy's members are.
    if name == "__hash__"
        && !matches!(value, Value::Class(_))
        && !matches!(value, Value::Native(n) if crate::library::builtins::is_builtin_type(n))
        && value.opaque::<SuperProxy>().is_none()
    {
        let unhashable = match value {
            Value::List(_) | Value::Map(_) => true,
            Value::Opaque(_) => value.opaque::<PySet>().is_some_and(|s| s.view || !s.frozen),
            // A class defining equality and no hash was given a `__hash__`
            // of None when it was made, found before the host is asked.
            Value::Object(o) => {
                let inner = o.fields.borrow().get_str(crate::library::builtins::WRAPPED);
                if let Some(inner) = inner {
                    return member(host, &inner, name);
                }
                false
            }
            _ => false,
        };
        if unhashable {
            return Some(Value::None);
        }
        let hash = host.builtins.get_str("hash")?;
        return Some(method(name, value, move |i, v, _| {
            i.call(&hash, uast_eval::Arguments::new(vec![v.clone()]))
        }));
    }
    // `type.__call__`, `type.__new__` and `type.__init__` are those of the
    // class metaclasses derive from (Mako calls `type.__call__(cls, ...)`
    // to make an object past its metaclass's own `__call__`).
    if let Value::Native(n) = value
        && BuiltinType::Type.is(n)
        && matches!(name, "__call__" | "__new__" | "__init__")
        && let Some(Value::Class(ty)) = host
            .builtins
            .get_str(crate::intrinsic::Intrinsic::Type.symbol())
    {
        return ty.members.borrow().get_str(name);
    }
    // Calling `f.__call__` calls `f`.
    if name == "__call__"
        && matches!(
            value,
            Value::Function(_) | Value::Native(_) | Value::Method(_) | Value::Class(_)
        )
    {
        return Some(value.clone());
    }
    let found = own_member(host, value, name);
    // What every value of Python's own types has: `[].__iter__`.
    if found.is_none()
        && name.starts_with("__")
        && matches!(
            value,
            Value::Str(_) | Value::Bytes(_) | Value::List(_) | Value::Tuple(_) | Value::Map(_)
        )
    {
        return value_dunder(value, name);
    }
    found
}

/// The function `staticmethod(f)` or `classmethod(f)` was given, when
/// `value` is what one of them made.
fn decorated(value: &Value) -> Option<Value> {
    let Value::Native(n) = value else {
        return None;
    };
    let made = matches!(
        n.fields.borrow().get_str(crate::library::builtins::DESCRIPTOR),
        Some(Value::Str(kind)) if *kind == *n.name
    );
    made.then(|| n.held.clone()).flatten()
}

fn own_member(host: &mut PythonHost, value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Method(m) => match name {
            "__self__" => Some(m.receiver.clone()),
            // A class method's function, not what wraps it.
            "__func__" => Some(decorated(&m.function).unwrap_or_else(|| m.function.clone())),
            // What the function was given, then what every function has.
            _ => match &m.function {
                Value::Function(c) => c.fields.borrow().get_str(name),
                Value::Native(n) => n.fields.borrow().get_str(name),
                _ => None,
            }
            .or_else(|| member(host, &m.function.clone(), name)),
        },
        Value::Str(s) => str_methods::member(s, name),
        Value::Bytes(b) => bytes_methods::member(b, name),
        Value::List(l) => list_member(l, name),
        Value::Tuple(t) => host.named.member(t, name).or_else(|| tuple_member(t, name)),
        Value::Map(m) => map_member(m, name),
        Value::Int(n) => match name {
            "real" | "numerator" => Some(Value::Int(*n)),
            "imag" => Some(Value::Int(0)),
            "denominator" => Some(Value::Int(1)),
            "to_bytes" => {
                let n = *n;
                Some(method(name, value, move |i, _, a| int_to_bytes(i, n, &a)))
            }
            "bit_length" => {
                let n = *n;
                Some(method(name, value, move |_, _, _| {
                    Ok(Value::Int(i128::from(
                        128 - n.unsigned_abs().leading_zeros(),
                    )))
                }))
            }
            _ => None,
        },
        Value::Float(f) => match name {
            "real" => Some(Value::Float(*f)),
            "imag" => Some(Value::Float(0.0)),
            "is_integer" => {
                let f = *f;
                Some(method(name, value, move |_, _, _| {
                    Ok(Value::Bool(f.is_finite() && f.fract() == 0.0))
                }))
            }
            _ => None,
        },
        Value::Object(o) => match name {
            "__class__" => Some(Value::Class(o.class.clone())),
            // Its fields, shared, as a dictionary whose keys are data.
            "__dict__" => {
                o.fields.borrow_mut().make_data();
                Some(Value::Map(o.fields.clone()))
            }
            // An object of a class deriving from one of Python's types has
            // that type's members, on the value it keeps.
            _ => {
                let inner = o
                    .fields
                    .borrow()
                    .get_str(crate::library::builtins::WRAPPED)?;
                // An operator of the value's type, bound to the object
                // itself, which a reflected `%` formats as itself.
                if operator_of(name).is_some_and(|(op, _)| op != BinaryOp::In)
                    && let Some(operator) = value_dunder_of(value, &inner, name)
                {
                    return Some(operator);
                }
                member(host, &inner, name).or_else(|| value_dunder_of(value, &inner, name))
            }
        },
        Value::Class(c) => match name {
            "__name__" | "__qualname__" => Some(Value::str(&*c.name)),
            // A class that names no module it was defined in is one of
            // Python's own, such as an exception.
            "__module__" => Some(Value::str("builtins")),
            // Every class derives from `object`, whose `__new__` it has
            // unless it defines its own: `C.__new__ is object.__new__`.
            "__new__" => match host.builtins.get_str(BuiltinType::Object.name())? {
                Value::Class(object) => object.member("__new__"),
                _ => None,
            },
            "__bases__" => Some(Value::tuple(
                c.bases.iter().cloned().map(Value::Class).collect(),
            )),
            "__mro__" => Some(Value::tuple(
                order(c).into_iter().map(Value::Class).collect(),
            )),
            "__dict__" => Some(class_dict(c)),
            // A class without a docstring.
            "__doc__" => Some(Value::None),
            // `object`'s hash, unless the class defines equality of its own,
            // which leaves its objects without one.
            "__hash__" => Some(if c.member("__eq__").is_some() {
                Value::None
            } else {
                host.builtins.get_str("hash")?
            }),
            // What the class's metaclass defines, bound to the class as
            // reading it from an object of the metaclass binds it: a class
            // method to the metaclass, a static method to nothing.
            _ => match c.member(METACLASS) {
                Some(Value::Class(meta)) => {
                    let found = meta.member(name)?;
                    let receiver = match &found {
                        Value::Function(_) => Some(value.clone()),
                        Value::Native(n) if n.binds_class => Some(Value::Class(meta.clone())),
                        Value::Native(n) if n.binds => Some(value.clone()),
                        _ => None,
                    };
                    Some(match receiver {
                        Some(receiver) => Value::Method(Rc::new(BoundMethod {
                            receiver,
                            function: found,
                        })),
                        None => found,
                    })
                }
                _ => None,
            },
        },
        Value::Native(n) if n.fields.borrow().get_str(name).is_some() => {
            let found = n.fields.borrow().get_str(name)?;
            match &found {
                // A class method a named tuple type was given binds to it.
                Value::Native(f) if f.binds_class && crate::library::named_tuples::is_type(n) => {
                    Some(Value::Method(Rc::new(BoundMethod {
                        receiver: value.clone(),
                        function: found.clone(),
                    })))
                }
                _ => Some(found),
            }
        }
        // A named tuple type has the name its program gave it, which says
        // nothing of what it is: one called `list` is no list. Beyond its
        // own members (how it is made among them) it has a tuple's.
        Value::Native(n) if crate::library::named_tuples::is_type(n) => match name {
            "__name__" | "__qualname__" => Some(Value::str(&*n.name)),
            _ => match crate::library::named_tuple_types::member(value, name) {
                Some(own) => Some(own),
                None => {
                    let tuple = host.own_classes.tuple()?;
                    member(host, &tuple, name)
                }
            },
        },
        Value::Native(n) => match (BuiltinType::of(n), name) {
            (_, "__func__" | "__wrapped__") if decorated(value).is_some() => decorated(value),
            // A builtin type's method bound to the type.
            (_, "__self__") if n.fields.borrow().has_str(crate::library::helpers::OWNER) => {
                let owner = n.fields.borrow().get_str(crate::library::helpers::OWNER)?;
                owner
                    .opaque::<crate::library::builtin_owner::BuiltinOwner>()?
                    .get()
            }
            (_, "__name__" | "__qualname__") => Some(Value::str(&*n.name)),
            // Python's own types are of `builtins`, as those the `types`
            // module names are (a function's, a module's).
            (_, "__module__") if crate::library::builtins::is_builtin_type(n) => {
                Some(Value::str("builtins"))
            }
            (Some(BuiltinType::Type), "__new__") => Some(crate::library::helpers::native(
                "__new__",
                crate::library::builtins::type_new,
            )),
            (Some(BuiltinType::Int), "from_bytes") => Some(crate::library::helpers::native(
                "from_bytes",
                int_from_bytes,
            )),
            (Some(BuiltinType::Str), "maketrans") => Some(crate::library::helpers::native(
                "maketrans",
                crate::library::str_methods::maketrans,
            )),
            (Some(BuiltinType::Dict), "fromkeys") => {
                Some(crate::library::helpers::native("fromkeys", dict_fromkeys))
            }
            (Some(BuiltinType::Bytes | BuiltinType::Bytearray), "maketrans") => {
                Some(crate::library::helpers::native(
                    "maketrans",
                    crate::library::bytes_methods::maketrans,
                ))
            }
            (Some(BuiltinType::Bytes | BuiltinType::Bytearray), "fromhex") => {
                Some(crate::library::helpers::native("fromhex", bytes_fromhex))
            }
            (_, "__doc__") => Some(Value::None),
            // `list[str]` and the like (PEP 585) mean the type itself here,
            // as subscripting a class does: usable as a base or an
            // annotation.
            (
                Some(
                    BuiltinType::List
                    | BuiltinType::Dict
                    | BuiltinType::Tuple
                    | BuiltinType::Set
                    | BuiltinType::Frozenset
                    | BuiltinType::Type,
                ),
                "__class_getitem__",
            ) => {
                let kind = value.clone();
                Some(uast_eval::Native::value(
                    "__class_getitem__",
                    move |_, _| Ok(kind.clone()),
                ))
            }
            // What `hash` uses for the type's values: none for the mutable
            // containers, which have no hash (dataclasses reads
            // `default.__class__.__hash__` to refuse them as defaults).
            (
                Some(
                    BuiltinType::List
                    | BuiltinType::Dict
                    | BuiltinType::Set
                    | BuiltinType::Bytearray,
                ),
                "__hash__",
            ) => Some(Value::None),
            (_, "__hash__") => host.builtins.get_str("hash"),
            // What the type has from `object` rather than its own:
            // `object`'s, which takes any value (`list.__str__(42)` is
            // `'42'`), as CPython's descriptor is the one `object` defines.
            (Some(kind), _) if from_object(kind, name) => {
                match host.builtins.get_str(BuiltinType::Object.name()) {
                    Some(Value::Class(object)) => object.member(name),
                    _ => None,
                }
            }
            (Some(kind), _) if kind.derivable() => {
                // Only what values of the type have: `hasattr(dict,
                // "__deepcopy__")` is false.
                let sample = match kind {
                    BuiltinType::Str => Value::str(""),
                    BuiltinType::Bytes => Value::bytes(b""),
                    BuiltinType::Int => Value::Int(0),
                    BuiltinType::Float => Value::Float(0.0),
                    BuiltinType::Tuple => Value::tuple(vec![]),
                    BuiltinType::List => Value::list(vec![]),
                    BuiltinType::Dict => Value::map(uast_eval::Map::data()),
                    BuiltinType::Set => set_methods::make(uast_eval::Map::new(), false),
                    _ => set_methods::make(uast_eval::Map::new(), true),
                };
                let known = matches!(name, "__new__" | "__init__" | "__iter__" | "__hash__")
                    || value_dunder(&sample, name).is_some()
                    || member(host, &sample, name).is_some();
                known.then(|| type_member(host, n, name))
            }
            // A built-in that makes values of a type of its own (such as
            // `types.MappingProxyType`): that type's own way to show them,
            // the same each time it is read.
            (_, "__repr__") => Some(type_member(host, n, name)),
            _ => None,
        },
        Value::Function(c) => match name {
            // The `__name__` of the globals it was made in, if they have one.
            "__module__" => c.module_binding("__name__").or(Some(Value::None)),
            // The globals it was made in: its module's namespace, which is
            // the module's `__dict__`.
            "__globals__" => Some(Value::Map(c.scope().module_scope().namespace())),
            "__name__" | "__qualname__" => {
                let path = qualified(c.name());
                Some(Value::str(if name == "__name__" {
                    path.rsplit('.').next().unwrap_or(path)
                } else {
                    path
                }))
            }
            "__code__" => {
                // The same code object each time, so that it can be kept
                // in a set and found there again.
                if let Some(code) = c.kept.borrow().get_str("code") {
                    return Some(code);
                }
                let code = code(host, c);
                c.kept.borrow_mut().insert_str("code", code.clone());
                Some(code)
            }
            "__defaults__" | "__kwdefaults__" | "__closure__" => Some(Value::None),
            "__doc__" => Some(docstring(c)),
            // A function is a descriptor: read through an object it is
            // that object's method, and through nothing it is itself.
            "__get__" => Some(method(name, value, |i, function, arguments| {
                let instance = match (&arguments.positional[..], &arguments.keywords[..]) {
                    // Through nothing it needs a class to be read from.
                    ([Value::None] | [Value::None, Value::None], []) => {
                        return Err(crate::library::helpers::fail(
                            i,
                            ErrorKind::Type,
                            "__get__(None, None) is invalid",
                        ));
                    }
                    ([instance] | [instance, _], []) => instance.clone(),
                    (_, [_, ..]) => {
                        return Err(crate::library::helpers::fail(
                            i,
                            ErrorKind::Type,
                            "wrapper __get__() takes no keyword arguments",
                        ));
                    }
                    (given, []) => {
                        return Err(crate::library::helpers::fail(
                            i,
                            ErrorKind::Type,
                            match given.len() {
                                0 => " expected at least 1 argument, got 0".to_string(),
                                n => format!(" expected at most 2 arguments, got {n}"),
                            },
                        ));
                    }
                };
                Ok(match instance {
                    Value::None => function.clone(),
                    receiver => Value::Method(Rc::new(BoundMethod {
                        receiver,
                        function: function.clone(),
                    })),
                })
            })),
            // The function's own members, shared: what is put in it is set.
            "__dict__" => {
                c.fields.borrow_mut().make_data();
                Some(Value::Map(c.fields.clone()))
            }
            _ => None,
        },
        Value::Opaque(_) => {
            if let Some(set) = value.opaque::<PySet>() {
                set_methods::member(value, set, name).or_else(|| value_dunder(value, name))
            } else if value.opaque::<PyFile>().is_some() {
                file_methods::member(value, name)
            } else if let Some(generator) = value.opaque::<uast_eval::Generator>() {
                crate::library::generators::member(value, generator, name)
            } else if value.opaque::<Cursor>().is_some() {
                match name {
                    "__iter__" => Some(method(name, value, |_, r, _| Ok(r.clone()))),
                    // One element at a time, so that a search stopping at a
                    // match leaves the rest (`x in obj` over a shared
                    // iterator: Devin on #272).
                    "__next__" => Some(method(name, value, |i, r, _| {
                        r.opaque::<Cursor>().and_then(Cursor::step).ok_or_else(|| {
                            crate::library::builtins::raise(
                                i,
                                ExceptionClass::StopIteration,
                                vec![],
                            )
                        })
                    })),
                    _ => None,
                }
            } else if value.opaque::<uast_eval::Lazy>().is_some() {
                match name {
                    "__iter__" => Some(method(name, value, |_, r, _| Ok(r.clone()))),
                    "__next__" => Some(method(name, value, |i, r, _| {
                        let next = match r.opaque::<uast_eval::Lazy>() {
                            Some(made) => i.advance(made)?,
                            None => None,
                        };
                        next.ok_or_else(|| {
                            crate::library::builtins::raise(
                                i,
                                ExceptionClass::StopIteration,
                                vec![],
                            )
                        })
                    })),
                    _ => None,
                }
            } else if value.opaque::<StructIter>().is_some() {
                match name {
                    "__iter__" => Some(method(name, value, |_, r, _| Ok(r.clone()))),
                    "__next__" => Some(method(name, value, |i, r, _| {
                        match r.opaque::<StructIter>().and_then(|it| it.next_record()) {
                            Some(record) => Ok(record),
                            None => Err(crate::library::builtins::raise(
                                i,
                                ExceptionClass::StopIteration,
                                vec![],
                            )),
                        }
                    })),
                    _ => None,
                }
            } else if value.opaque::<PyScanner>().is_some() {
                match name {
                    "__iter__" => Some(method(name, value, |_, r, _| Ok(r.clone()))),
                    "__next__" => Some(method(name, value, |i, r, _| {
                        match r.opaque::<PyScanner>() {
                            Some(scanner) => scanner.next(i),
                            None => unreachable!(),
                        }
                    })),
                    _ => None,
                }
            } else if value.opaque::<PyArgParser>().is_some() {
                argparse_module::parser_member(value, name)
            } else if value
                .opaque::<crate::library::py_subparsers::PySubparsers>()
                .is_some()
            {
                argparse_module::subparsers_member(value, name)
            } else if let Some(p) = value.opaque::<PyPattern>() {
                re_module::pattern_member(value, p, name)
            } else if let Some(m) = value.opaque::<PyMatch>() {
                re_module::match_member(value, m, name)
            } else if let Some(accessor) = value.opaque::<uast_eval::Accessor>() {
                accessor_member(value, accessor, name)
            } else if let Some(proxy) = value.opaque::<SuperProxy>() {
                after(proxy, name, &host.builtins)
            } else if let Some(bounds) = value.opaque::<uast_eval::SliceValue>() {
                slice_member(value, bounds, name)
            } else if let Some(code) = value.opaque::<crate::library::exec_module::PyCode>() {
                // What a code object tells of where it came from.
                match name {
                    "co_filename" => Some(Value::Str(code.filename.clone())),
                    "co_name" => Some(Value::str("<module>")),
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

/// A class and its bases, in the order Python looks members up (its
/// method resolution order).
fn order(class: &Rc<Class>) -> Vec<Rc<Class>> {
    let mut out = vec![class.clone()];
    out.extend(class.ancestors());
    out
}

/// `super(class, object).name`: the member from the classes after `class`
/// in the object's order, bound to the object.
fn after(proxy: &SuperProxy, name: &str, builtins: &uast_eval::Map) -> Option<Value> {
    let start = match &proxy.object {
        Value::Object(o) => o.class.clone(),
        Value::Class(c) => c.clone(),
        _ => return None,
    };
    let order = order(&start);
    let Some(at) = order.iter().position(|c| Rc::ptr_eq(c, &proxy.class)) else {
        // super() in a metaclass's method, given a class: the members after
        // the metaclass in its own order (ending in `type`), bound to the
        // class.
        return after_in_metaclass(proxy, &start, name);
    };
    for class in &order[at + 1..] {
        let Some(found) = class.members.borrow().get_str(name) else {
            continue;
        };
        let binds = match &found {
            Value::Function(_) => true,
            Value::Native(n) => n.binds,
            _ => false,
        };
        // `__init__` of one of Python's types does nothing to give.
        if class.member("$builtin").is_some() && name != "__init__" && name != "__new__" {
            break;
        }
        // A class method (and `__init_subclass__`, which Python makes one)
        // receives the class.
        let binds_class = match &found {
            Value::Native(n) => n.binds_class,
            Value::Function(_) => name == "__init_subclass__",
            _ => false,
        };
        return Some(if binds_class {
            Value::Method(Rc::new(BoundMethod {
                receiver: Value::Class(start.clone()),
                function: found,
            }))
        } else if binds && matches!(proxy.object, Value::Object(_)) {
            Value::Method(Rc::new(BoundMethod {
                receiver: proxy.object.clone(),
                function: found,
            }))
        } else {
            found
        });
    }
    // Past the program's classes: the members of the value of Python's
    // type the object keeps, or else `object`'s.
    match &proxy.object {
        Value::Object(o) => {
            let wrapped = o.fields.borrow().get_str(crate::library::builtins::WRAPPED);
            let Some(inner) = wrapped else {
                let Some(Value::Class(object)) = builtins.get_str(BuiltinType::Object.name())
                else {
                    return None;
                };
                let found = object.members.borrow().get_str(name)?;
                return Some(match &found {
                    Value::Native(n) if n.binds => Value::Method(Rc::new(BoundMethod {
                        receiver: proxy.object.clone(),
                        function: found.clone(),
                    })),
                    _ => found,
                });
            };
            value_dunder_of(&proxy.object, &inner, name).or_else(|| match &inner {
                // The hash of the value, which `super().__hash__()` in a
                // class deriving from `str` or `int` is.
                _ if name == "__hash__" && inner.key().is_some() => {
                    Some(method(name, &inner, |i, v, _| {
                        crate::library::builtins::python_hash(i, v)
                    }))
                }
                Value::Str(s) => str_methods::member(s, name),
                Value::Bytes(b) => bytes_methods::member(b, name),
                Value::List(l) => list_member(l, name),
                Value::Tuple(t) => tuple_member(t, name),
                Value::Map(m) => map_member(m, name),
                _ => None,
            })
        }
        // `super()` in a class method: `object`'s, a class method bound to
        // the class.
        Value::Class(class) => {
            let Some(Value::Class(object)) = builtins.get_str(BuiltinType::Object.name()) else {
                return None;
            };
            let found = object.members.borrow().get_str(name)?;
            Some(match &found {
                Value::Native(n) if n.binds_class => Value::Method(Rc::new(BoundMethod {
                    receiver: Value::Class(class.clone()),
                    function: found.clone(),
                })),
                _ => found,
            })
        }
        _ => None,
    }
}

/// `super(metaclass, class).name` in a metaclass's method: the member
/// from the classes after the metaclass in the class's metaclass's order,
/// bound to the class.
fn after_in_metaclass(proxy: &SuperProxy, class: &Rc<Class>, name: &str) -> Option<Value> {
    if !matches!(proxy.object, Value::Class(_)) {
        return None;
    }
    let Some(Value::Class(meta)) = class.member(METACLASS) else {
        return None;
    };
    let order = order(&meta);
    let at = order.iter().position(|c| Rc::ptr_eq(c, &proxy.class))?;
    for c in &order[at + 1..] {
        let Some(found) = c.members.borrow().get_str(name) else {
            continue;
        };
        let binds = match &found {
            Value::Function(_) => true,
            Value::Native(n) => n.binds || matches!(name, "__init__" | "__call__"),
            _ => false,
        };
        return Some(if binds {
            Value::Method(Rc::new(BoundMethod {
                receiver: proxy.object.clone(),
                function: found,
            }))
        } else {
            found
        });
    }
    None
}

/// A function's `__code__`: where it is defined and what it takes, as
/// tools that read their functions' definitions (ply) ask.
/// A function's docstring: the string its body starts with, or `None`.
fn docstring(c: &uast_eval::Closure) -> Value {
    use uast_semantic::{ExpressionKind, Literal, Statement};
    match c.function().body.first() {
        Some(Statement::Evaluate { value }) => match &value.kind {
            ExpressionKind::Literal(Literal::String(text)) => Value::str(clean_doc(text)),
            _ => Value::None,
        },
        _ => Value::None,
    }
}

/// A docstring as Python 3.13 keeps it: the first line without its
/// leading space, the others without the indent they all share.
fn clean_doc(text: &str) -> String {
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or("").trim_start();
    let rest: Vec<&str> = lines.collect();
    let margin = rest
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut out = first.to_string();
    for line in rest {
        out.push('\n');
        out.push_str(line.get(margin..).unwrap_or_else(|| line.trim_start()));
    }
    out
}

fn code(host: &mut PythonHost, c: &uast_eval::Closure) -> Value {
    use uast_semantic::ParameterKind as P;
    let function = c.function();
    let file = match c.module_binding("__file__") {
        Some(Value::Str(f)) => f.to_string(),
        _ => String::new(),
    };
    let line = host.line_of(&file, function.span.start);
    let positional = function
        .parameters
        .iter()
        .filter(|p| p.kind == P::Positional)
        .count();
    let names = function
        .parameters
        .iter()
        .map(|p| Value::str(&p.name))
        .collect();
    let path = qualified(&function.name);
    let mut code = uast_eval::Map::new();
    code.insert_str("co_filename", Value::str(&file));
    code.insert_str("co_firstlineno", Value::Int(line as i128));
    code.insert_str(
        "co_name",
        Value::str(path.rsplit('.').next().unwrap_or(path)),
    );
    code.insert_str("co_argcount", Value::Int(positional as i128));
    code.insert_str("co_varnames", Value::tuple(names));
    code.insert_str("co_flags", Value::Int(0));
    let class = crate::library::builtins::plain_class_of(
        host,
        crate::library::plain_class::PlainClass::Code,
    );
    let Value::Class(class) = class else {
        unreachable!("the code class is a class")
    };
    Value::Object(Rc::new(uast_eval::Object {
        class,
        fields: Rc::new(std::cell::RefCell::new(code)),
        hash: Default::default(),
        keyed_as: Default::default(),
        host_state: Default::default(),
    }))
}

/// `str.join` and the like: the member `name` of one of Python's own types
/// read through the type, which is given the value it is for first.
/// The member `name` read through the type `kind`, the same value each
/// time.
fn type_member(host: &mut PythonHost, kind: &Rc<uast_eval::Native>, name: &str) -> Value {
    host.type_members
        .entry((kind.name.to_string(), name.to_string()))
        .or_insert_with(|| unbound(kind.clone(), name))
        .clone()
}

fn unbound(kind: Rc<uast_eval::Native>, name: &str) -> Value {
    let name = name.to_string();
    // `int.__new__` and the like are bound to their type, as CPython's are.
    let owner = (name == "__new__").then(|| Value::Native(kind.clone()));
    // Any other is a method descriptor, as CPython's are: read through an
    // object of a class that holds it (`__add__ = list.__add__`), it is
    // bound to that object; read through the type, it is given the value
    // first.
    let label = name.clone();
    let body = move |i: &mut uast_eval::Interpreter, a: uast_eval::Arguments| {
        if name == "__new__" {
            let class = crate::library::builtins::type_class(i, &kind);
            let new = i.member(&class, "__new__")?;
            return i.call(&new, a);
        }
        let mut a = a;
        if a.positional.is_empty() {
            return Err(crate::library::helpers::fail(
                i,
                ErrorKind::Type,
                format!("{}.{name} needs an argument", kind.name),
            ));
        }
        let receiver = a.positional.remove(0);
        if !applies(&kind, &receiver) {
            let class = crate::library::sys_module::class_name(i, &receiver);
            let message = if name.starts_with("__") && name.ends_with("__") {
                format!(
                    "descriptor '{name}' requires a '{}' object but received a '{class}'",
                    kind.name
                )
            } else {
                format!(
                    "descriptor '{name}' for '{}' objects doesn't apply to a '{class}' object",
                    kind.name
                )
            };
            return Err(crate::library::helpers::fail(i, ErrorKind::Type, message));
        }
        let inner = i
            .host()
            .unwrap(&receiver)
            .unwrap_or_else(|| receiver.clone());
        if name == "__init__" {
            return init_builtin(i, &kind, &inner, a);
        }
        let function = match value_dunder_of(&receiver, &inner, &name) {
            Some(function) => function,
            None => i.member(&inner, &name)?,
        };
        i.call(&function, a)
    };
    match owner {
        Some(owner) => {
            crate::library::helpers::owned_by(crate::library::helpers::native(&label, body), &owner)
        }
        None => uast_eval::Native::method(&label, body),
    }
}

/// Whether Python's own type `kind` has its member `name` from `object`
/// rather than defining its own, as CPython's types do: the immutable
/// ones `__init__`, and all but `str` and `bytes` their `__str__`.
fn from_object(kind: BuiltinType, name: &str) -> bool {
    use BuiltinType as T;
    match name {
        "__init__" => matches!(
            kind,
            T::Str | T::Bytes | T::Int | T::Float | T::Tuple | T::Frozenset
        ),
        "__str__" => kind.derivable() && !matches!(kind, T::Str | T::Bytes),
        _ => false,
    }
}

/// Whether a method of Python's own type `kind`, read through the type,
/// takes `receiver` as its value: a value of the type, or an object of a
/// class deriving from it. A type that is no container or number of
/// Python's own (`types.MappingProxyType`) is not asked.
fn applies(native: &uast_eval::Native, receiver: &Value) -> bool {
    use BuiltinType as T;
    let Some(kind) = BuiltinType::of(native).filter(|kind| kind.derivable()) else {
        return true;
    };
    match receiver {
        Value::Object(object) => matches!(
            object.class.member("$builtin"),
            Some(Value::Native(own)) if own.name == native.name
        ),
        Value::Str(_) => kind == T::Str,
        Value::Bytes(_) => kind == T::Bytes,
        Value::Int(_) | Value::Bool(_) => kind == T::Int,
        Value::Float(_) => kind == T::Float,
        Value::Tuple(_) => kind == T::Tuple,
        Value::List(_) => kind == T::List,
        Value::Map(_) => kind == T::Dict,
        other => other
            .opaque::<PySet>()
            .is_some_and(|set| !set.view && kind == if set.frozen { T::Frozenset } else { T::Set }),
    }
}

/// `list.__init__(self, ...)` and the like, called by a subclass's own
/// `__init__`: a mutable value is filled again as its constructor would
/// fill it (a list or set emptied first, a dict updated), while an
/// immutable one (str, int, tuple...) was made whole by `__new__`, so its
/// `__init__` is `object.__init__`, which does nothing.
fn init_builtin(
    i: &mut uast_eval::Interpreter,
    kind: &uast_eval::Native,
    inner: &Value,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let kind_name = &*kind.name;
    let of = BuiltinType::of(kind);
    let (clear, fill) = match of {
        Some(BuiltinType::List) => (true, "extend"),
        Some(BuiltinType::Dict) => (false, "update"),
        Some(BuiltinType::Set) => (true, "update"),
        _ => return Ok(Value::None),
    };
    let fits = match of {
        Some(BuiltinType::List) => matches!(inner, Value::List(_)),
        // A module's `__dict__` among them; a module itself is no dict.
        Some(BuiltinType::Dict) => matches!(inner, Value::Map(_)),
        _ => inner
            .opaque::<PySet>()
            .is_some_and(|s| !s.frozen && !s.view),
    };
    // Checked before anything changes, so a refused call leaves the value
    // as it was (Devin on #265).
    let refusal = if !fits {
        Some(format!(
            "descriptor '__init__' requires a '{kind_name}' object"
        ))
    } else if a.positional.len() > 1 {
        Some(format!(
            "{kind_name} expected at most 1 argument, got {}",
            a.positional.len()
        ))
    } else if of != Some(BuiltinType::Dict) && !a.keywords.is_empty() {
        Some(format!("{kind_name}() takes no keyword arguments"))
    } else {
        None
    };
    if let Some(message) = refusal {
        return Err(crate::library::helpers::fail(i, ErrorKind::Type, message));
    }
    // The builtin methods themselves, not a key that happens to be named
    // `update` (Devin on #265).
    let builtin = |i: &mut uast_eval::Interpreter, name: &str| match inner {
        Value::List(l) => list_member(l, name).ok_or(()),
        Value::Map(m) => map_member(m, name).ok_or(()),
        _ => i.member(inner, name).map_err(|_| ()),
    };
    let missing = |i: &mut uast_eval::Interpreter, name: &str| {
        crate::library::helpers::fail(i, ErrorKind::Type, format!("{kind_name} has no {name}"))
    };
    if clear {
        let Ok(clear) = builtin(i, "clear") else {
            return Err(missing(i, "clear"));
        };
        i.call(&clear, uast_eval::Arguments::new(vec![]))?;
    }
    if !a.positional.is_empty() || !a.keywords.is_empty() {
        let Ok(fill) = builtin(i, fill) else {
            return Err(missing(i, fill));
        };
        i.call(&fill, a)?;
    }
    Ok(Value::None)
}

/// The operator a member named `name` of one of Python's own types is,
/// and whether it is the reflected side of it.
fn operator_of(name: &str) -> Option<(BinaryOp, bool)> {
    use BinaryOp as B;
    Some(match name {
        "__add__" => (B::Add, false),
        "__radd__" => (B::Add, true),
        "__mul__" => (B::Multiply, false),
        "__rmul__" => (B::Multiply, true),
        "__mod__" => (B::Modulo, false),
        "__rmod__" => (B::Modulo, true),
        "__eq__" => (B::Equal, false),
        "__ne__" => (B::NotEqual, false),
        "__lt__" => (B::Less, false),
        "__le__" => (B::LessEqual, false),
        "__gt__" => (B::Greater, false),
        "__ge__" => (B::GreaterEqual, false),
        "__contains__" => (B::In, true),
        _ => return None,
    })
}

/// The operator member `name` of a value of one of Python's own types,
/// which have them as operators rather than as members.
fn value_dunder(inner: &Value, name: &str) -> Option<Value> {
    value_dunder_of(inner, inner, name)
}

/// The member `name` of the value `inner`, for `receiver`, which is that
/// value or an object of a class deriving from its type. An operator
/// is bound to the receiver itself: a reflected `%` formats it as
/// itself, so that its class's own `__str__` and `__repr__` count.
fn value_dunder_of(receiver: &Value, inner: &Value, name: &str) -> Option<Value> {
    use BinaryOp as B;
    let (op, reflected) = match operator_of(name) {
        Some(operator) => operator,
        None => match name {
            "__repr__" => {
                return Some(method(name, inner, |i, r, _| {
                    Ok(Value::str(crate::library::format::py_repr(i, r)?))
                }));
            }
            "__str__" => {
                return Some(method(name, inner, |i, r, _| {
                    Ok(Value::str(crate::library::format::py_str(i, r)?))
                }));
            }
            "__len__" => {
                return Some(method(name, inner, |i, r, _| {
                    Ok(Value::Int(i.length(r)? as i128))
                }));
            }
            "__getitem__" => {
                return Some(method(name, inner, |i, r, a| {
                    let at = crate::library::helpers::arg(i, &a, 0, "key")?;
                    i.index(r, &at)
                }));
            }
            // Only containers whose elements change have these.
            "__setitem__" | "__delitem__" if !matches!(inner, Value::List(_) | Value::Map(_)) => {
                return None;
            }
            "__setitem__" => {
                return Some(method(name, inner, |i, r, a| {
                    let at = crate::library::helpers::arg(i, &a, 0, "key")?;
                    let value = crate::library::helpers::arg(i, &a, 1, "value")?;
                    i.set_index(r, &at, value)?;
                    Ok(Value::None)
                }));
            }
            "__delitem__" => {
                return Some(method(name, inner, |i, r, a| {
                    let at = crate::library::helpers::arg(i, &a, 0, "key")?;
                    i.remove(r, &at)?;
                    Ok(Value::None)
                }));
            }
            "__iter__" => {
                return Some(method(name, inner, |i, r, _| {
                    crate::library::generators::iterator_of(i, r)
                }));
            }
            // The int a whole number is, whatever a class deriving from `int`
            // makes of `int(x)`.
            "__index__" | "__int__" => {
                let whole = match inner {
                    Value::Int(n) => *n,
                    Value::Bool(b) => i128::from(*b),
                    _ => return None,
                };
                return Some(method(name, inner, move |_, _, _| Ok(Value::Int(whole))));
            }
            _ => return None,
        },
    };
    // The type's own side of the operator, as CPython's slot wrapper is:
    // `NotImplemented` for what it does not take (`(1).__add__(2.5)`), and
    // the other operand's class not asked (`int.__add__` given to an int
    // subclass whose `__radd__` would answer otherwise).
    Some(method(name, receiver, move |i, receiver, a| {
        let other = crate::library::helpers::arg(i, &a, 0, "other")?;
        let own = i
            .host()
            .unwrap(receiver)
            .unwrap_or_else(|| receiver.clone());
        if op != B::In {
            let value = i.host().unwrap(&other).unwrap_or_else(|| other.clone());
            let takes = crate::library::inherited_operators::inherited(op, &own, &value, reflected);
            if takes == uast_eval::Inherited::Declines {
                return Ok(i.host().global("NotImplemented").unwrap_or(Value::None));
            }
            // A string or bytes formats with `%`: the values as they are,
            // the receiver itself when it is what is formatted.
            if op == B::Modulo {
                let (template, values) = if reflected {
                    (&value, receiver)
                } else {
                    (&own, &other)
                };
                match template {
                    Value::Str(t) => return crate::library::format::percent(i, t, values),
                    Value::Bytes(t) => return crate::library::format::percent_bytes(i, t, values),
                    _ => {}
                }
            }
            // Bytes take any buffer of one run of bytes after them, as
            // CPython's concatenation does (`b'a'.__add__(bytearray(b'b'))`).
            // What gives none, a view that steps over bytes or one that is
            // released among them, is refused by its type's name, as
            // CPython refuses it.
            if let (B::Add, false, Value::Bytes(left)) = (op, reflected, &own)
                && let Ok(Some(right)) = crate::library::bytes_methods::bytes_like(i, &other)
            {
                return Ok(Value::Bytes(
                    left.iter().chain(right.iter()).copied().collect(),
                ));
            }
        }
        if reflected {
            i.binary_of_values(op, &other, &own)
        } else {
            i.binary_of_values(op, &own, &other)
        }
    }))
}

/// Operators the evaluator leaves to Python.
pub(crate) fn binary(
    op: BinaryOp,
    left: &Value,
    right: &Value,
) -> Option<Result<Value, (ErrorKind, String)>> {
    if let Some(result) = set_methods::binary(op, left, right) {
        return Some(result);
    }
    // `a | b` of two dicts: a new one with the entries of both, and the
    // right one's value for a key both have.
    if let (BinaryOp::BitOr, Value::Map(a), Value::Map(b)) = (op, left, right) {
        // By the keys the entries have in each: the evaluator has made
        // equal keys of the two the same key before asking
        // (`Interpreter::reconcile_maps`), an object's and a value's too.
        let mut merged = a.borrow().entries_copy();
        merged.extend_keyed(&b.borrow());
        return Some(Ok(Value::map(merged)));
    }
    match (op, right) {
        (BinaryOp::In | BinaryOp::NotIn, Value::Opaque(_)) => {
            let elements = iterate(right)?;
            let found = elements.iter().any(|e| uast_eval::equal(e, left));
            Some(Ok(Value::Bool(found == (op == BinaryOp::In))))
        }
        _ => None,
    }
}

/// The elements of the library's own iterable values.
pub(crate) fn iterate(value: &Value) -> Option<Vec<Value>> {
    if let Some(set) = value.opaque::<PySet>() {
        return Some(crate::library::set_order::ordered(set));
    }
    if let Some(records) = value.opaque::<StructIter>() {
        return Some(std::iter::from_fn(|| records.next_record()).collect());
    }
    if let Some(file) = value.opaque::<PyFile>() {
        let mut lines = vec![];
        while let Some(line) = file.next_line() {
            lines.push(file.read_value(line));
        }
        return Some(lines);
    }
    None
}

/// The member a class keeps its metaclass in, when it has one other than
/// `type`: one a program cannot name, so that a `__metaclass__` a class
/// body defines is an attribute like any other, as in Python 3.
pub(crate) const METACLASS: &str = "$metaclass";

/// The members the host keeps in classes of its own beside those Python
/// gives them: what marks the first of the exceptions, the built-in a
/// class stands for, and its metaclass.
const KEPT: [&str; 4] = [
    ExceptionFamily::MARK,
    "$builtin",
    crate::library::type_name::TYPE_NAME,
    METACLASS,
];

/// A class's own members as a dict (`vars(Class)`, `Class.__dict__`),
/// without those the host keeps beside them.
pub(crate) fn class_dict(class: &Class) -> Value {
    let mut members = class.members.borrow().entries_copy();
    for name in KEPT {
        // A string is a key, so removing it cannot fail.
        let _ = members.remove(&Value::str(name));
    }
    Value::map(members)
}

/// Takes from a class just made from its body the variables the body's
/// statements were lowered with (`$target3`, `$unpack4`): they start with
/// `$`, as no name a class body binds does. What a program gives a class
/// later under such a name (`setattr`, a namespace given to `type`) stays.
pub(crate) fn drop_held(class: &Class) {
    let mut members = class.members.borrow_mut();
    for key in members.keys() {
        if matches!(&key, Value::Str(name) if name.starts_with('$')) {
            // A string is a key, so removing it cannot fail.
            let _ = members.remove(&key);
        }
    }
}

/// The member a class defines a binary operator with, as Python names it.
pub(crate) fn operator_method(op: BinaryOp, reflected: bool) -> Option<&'static str> {
    use BinaryOp as B;
    Some(match (op, reflected) {
        (B::Add, false) => "__add__",
        (B::Add, true) => "__radd__",
        (B::Subtract, false) => "__sub__",
        (B::Subtract, true) => "__rsub__",
        (B::Multiply, false) => "__mul__",
        (B::Multiply, true) => "__rmul__",
        (B::Divide, false) => "__truediv__",
        (B::Divide, true) => "__rtruediv__",
        (B::FloorDivide, false) => "__floordiv__",
        (B::FloorDivide, true) => "__rfloordiv__",
        (B::Modulo | B::Remainder, false) => "__mod__",
        (B::Modulo | B::Remainder, true) => "__rmod__",
        (B::Power, false) => "__pow__",
        (B::Power, true) => "__rpow__",
        (B::ShiftLeft, false) => "__lshift__",
        (B::ShiftLeft, true) => "__rlshift__",
        (B::ShiftRight, false) => "__rshift__",
        (B::ShiftRight, true) => "__rrshift__",
        (B::BitAnd, false) => "__and__",
        (B::BitAnd, true) => "__rand__",
        (B::BitOr, false) => "__or__",
        (B::BitOr, true) => "__ror__",
        (B::BitXor, false) => "__xor__",
        (B::BitXor, true) => "__rxor__",
        (B::Equal, _) => "__eq__",
        (B::NotEqual, _) => "__ne__",
        // Reflected comparisons swap: `a < b` is `b > a`.
        (B::Less, false) | (B::Greater, true) => "__lt__",
        (B::Greater, false) | (B::Less, true) => "__gt__",
        (B::LessEqual, false) | (B::GreaterEqual, true) => "__le__",
        (B::GreaterEqual, false) | (B::LessEqual, true) => "__ge__",
        (B::In, _) => "__contains__",
        _ => return None,
    })
}

/// The byte order an `int.to_bytes`/`from_bytes` call asks for: little
/// unless it says `"big"`, as Python defaults to `"big"`.
fn little_endian(
    i: &mut uast_eval::Interpreter,
    a: &uast_eval::Arguments,
    at: usize,
) -> Result<bool, uast_eval::Exception> {
    match a.get(at, "byteorder") {
        None => Ok(false),
        Some(v) => match crate::library::helpers::text(i, &v.clone())?.as_ref() {
            "little" => Ok(true),
            "big" => Ok(false),
            _ => Err(crate::library::helpers::fail(
                i,
                ErrorKind::Value,
                "byteorder must be either 'little' or 'big'",
            )),
        },
    }
}

fn int_to_bytes(
    i: &mut uast_eval::Interpreter,
    n: i128,
    a: &uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let length = match a.get(0, "length") {
        Some(v) => crate::library::helpers::integer(i, &v.clone())?,
        None => 1,
    };
    let little = little_endian(i, a, 1)?;
    let signed = a.keyword("signed").is_some_and(Value::truthy);
    let length = usize::try_from(length).unwrap_or(0);
    let fits = if signed {
        length >= 16 || {
            let bits = length as u32 * 8;
            bits > 0 && n >= -(1i128 << (bits - 1)) && n < (1i128 << (bits - 1))
        }
    } else {
        n >= 0 && (length >= 16 || n < (1i128 << (length as u32 * 8)))
    };
    if !fits {
        let message = if !signed && n < 0 {
            "can't convert negative int to unsigned"
        } else {
            "int too big to convert"
        };
        return Err(crate::library::helpers::fail(
            i,
            ErrorKind::Overflow,
            message,
        ));
    }
    let raw = n.to_le_bytes();
    let fill = if n < 0 { 0xff } else { 0 };
    let mut out: Vec<u8> = (0..length)
        .map(|k| raw.get(k).copied().unwrap_or(fill))
        .collect();
    if !little {
        out.reverse();
    }
    Ok(Value::bytes(out))
}

fn int_from_bytes(
    i: &mut uast_eval::Interpreter,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    // The bytes `bytes()` makes of what is given: bytes, a buffer of
    // them, what an object says it is, or an iterable of their values.
    // Text and a number are neither.
    let data = crate::library::helpers::arg(i, &a, 0, "bytes")?;
    let neither = crate::library::helpers::text(i, &data).is_ok()
        || crate::library::helpers::int_value(i, &data).is_some()
        || matches!(data, Value::None | Value::Float(_));
    let made = match neither {
        true => None,
        false => Some(crate::library::bytes_methods::construct(
            i,
            uast_eval::Arguments::new(vec![data.clone()]),
        )?),
    };
    let Some(Value::Bytes(made)) = made else {
        let class = crate::library::sys_module::class_name(i, &data);
        return Err(crate::library::helpers::fail(
            i,
            ErrorKind::Type,
            format!("cannot convert '{class}' object to bytes"),
        ));
    };
    let mut data = made.to_vec();
    if !little_endian(i, &a, 1)? {
        data.reverse();
    }
    let signed = a.keyword("signed").is_some_and(Value::truthy);
    if data.len() > 16 {
        return Err(crate::library::helpers::fail(
            i,
            ErrorKind::Overflow,
            "int too big to convert",
        ));
    }
    let mut raw = [0u8; 16];
    raw[..data.len()].copy_from_slice(&data);
    let negative = signed && data.last().is_some_and(|b| b & 0x80 != 0);
    if negative {
        raw[data.len()..].fill(0xff);
    }
    Ok(Value::Int(i128::from_le_bytes(raw)))
}

/// The members of a `property` (`value`): its functions, what a
/// descriptor has (`__get__`, `__set__` and `__delete__`, which call them)
/// and `getter`, `setter` and `deleter`, each a copy with that function
/// replaced.
fn accessor_member(value: &Value, accessor: &uast_eval::Accessor, name: &str) -> Option<Value> {
    let or_none = |v: &Option<Value>| v.clone().unwrap_or(Value::None);
    match name {
        "fget" => Some(or_none(&accessor.get)),
        "fset" => Some(or_none(&accessor.set)),
        "fdel" => Some(or_none(&accessor.delete)),
        "__doc__" => Some(accessor.doc.clone()),
        "__get__" | "__set__" | "__delete__" | "getter" | "setter" | "deleter" => {
            let access = match name {
                "__get__" | "getter" => Access::Read,
                "__set__" | "setter" => Access::Set,
                _ => Access::Remove,
            };
            let copies = !name.starts_with("__");
            Some(crate::library::helpers::method(
                name,
                value,
                move |i, property, a| match property.opaque::<uast_eval::Accessor>() {
                    Some(accessor) if copies => replaced(i, access, accessor, a),
                    Some(accessor) => described(i, access, property, accessor, a),
                    None => Err(crate::library::helpers::fail(
                        i,
                        ErrorKind::Type,
                        "expected a property",
                    )),
                },
            ))
        }
        _ => None,
    }
}

/// `property.getter(f)`, `setter(f)` or `deleter(f)` (`access`): a copy
/// of the property with that function replaced. A docstring taken from
/// the getter is taken again from the copy's, as CPython's does.
fn replaced(
    i: &mut uast_eval::Interpreter,
    access: Access,
    accessor: &uast_eval::Accessor,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let f = crate::library::helpers::arg(i, &a, 0, "function")?;
    let f = (!matches!(f, Value::None)).then_some(f);
    let (mut get, mut set, mut delete) = (
        accessor.get.clone(),
        accessor.set.clone(),
        accessor.delete.clone(),
    );
    match access {
        Access::Read => get = f,
        Access::Set => set = f,
        Access::Remove => delete = f,
    }
    let doc = if accessor.doc_of_get && get.is_some() {
        None
    } else {
        Some(accessor.doc.clone())
    };
    Ok(crate::library::builtins::property_of(
        i, get, set, delete, doc,
    ))
}

/// `property.__get__(instance, owner)`, `__set__(instance, value)` or
/// `__delete__(instance)` (`which`): the property's function for it,
/// called with the instance, as CPython's `property` does. Read from no
/// instance, the property is itself.
fn described(
    i: &mut uast_eval::Interpreter,
    access: Access,
    property: &Value,
    accessor: &uast_eval::Accessor,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    use crate::library::helpers::fail;
    let (which, least, most) = match access {
        Access::Read => ("__get__", 1, 2),
        Access::Set => ("__set__", 2, 2),
        Access::Remove => ("__delete__", 1, 1),
    };
    let given = a.positional.len();
    if !a.keywords.is_empty() {
        return Err(fail(
            i,
            ErrorKind::Type,
            format!("{which}() takes no keyword arguments"),
        ));
    }
    if given < least || given > most {
        // CPython's wrappers of `__get__` and `__set__` name no function
        // before what they say, and keep the space after where it would be.
        let message = match (least == most, given < least) {
            (true, _) if access == Access::Remove => format!("expected 1 argument, got {given}"),
            (true, _) => format!(" expected {least} argument{}, got {given}", plural(least)),
            (false, true) => format!(" expected at least {least} argument, got {given}"),
            (false, false) => format!(" expected at most {most} arguments, got {given}"),
        };
        return Err(fail(i, ErrorKind::Type, message));
    }
    let instance = a.positional[0].clone();
    let (function, way) = match access {
        Access::Read => {
            if matches!(instance, Value::None) {
                if matches!(a.positional.get(1), None | Some(Value::None)) {
                    let message = "__get__(None, None) is invalid";
                    return Err(fail(i, ErrorKind::Type, message));
                }
                return Ok(property.clone());
            }
            (&accessor.get, "getter")
        }
        Access::Set => (&accessor.set, "setter"),
        Access::Remove => (&accessor.delete, "deleter"),
    };
    let Some(function) = function.clone() else {
        let kind = crate::library::sys_module::class_name(i, &instance);
        let message = match property_name(i, &instance, property, accessor) {
            Some(name) => format!("property '{name}' of '{kind}' object has no {way}"),
            None => format!("property of '{kind}' object has no {way}"),
        };
        return Err(fail(i, ErrorKind::Attribute, message));
    };
    let mut given = vec![instance];
    if access == Access::Set {
        given.push(a.positional[1].clone());
    }
    let result = i.call(&function, uast_eval::Arguments::new(given))?;
    Ok(if access == Access::Read {
        result
    } else {
        Value::None
    })
}

/// The name CPython's `property` goes by: the last one it was given in
/// the class that holds it (here the first class of `instance`'s that
/// holds it), or else its getter's.
fn property_name(
    i: &mut uast_eval::Interpreter,
    instance: &Value,
    property: &Value,
    accessor: &uast_eval::Accessor,
) -> Option<String> {
    if let Value::Object(object) = instance {
        for class in order(&object.class) {
            let held = class
                .members
                .borrow()
                .iter()
                .filter(|(_, member)| member.same(property))
                .filter_map(|(name, _)| match name {
                    Value::Str(name) => Some(name.to_string()),
                    _ => None,
                })
                .last();
            if held.is_some() {
                return held;
            }
        }
    }
    let get = accessor.get.clone()?;
    match i.member(&get, "__name__") {
        Ok(Value::Str(name)) => Some(name.to_string()),
        _ => None,
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// `dict.fromkeys(keys, value=None)`: a dict with each of `keys` mapped to
/// `value`.
fn dict_fromkeys(
    i: &mut uast_eval::Interpreter,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let keys = crate::library::helpers::arg(i, &a, 0, "iterable")?;
    let value = crate::library::helpers::opt(&a, 1, "value").unwrap_or(Value::None);
    let mut out = uast_eval::Map::data();
    let mut steps = i.steps(&keys)?;
    while let Some(key) = i.step(&mut steps)? {
        let key = i.key_for(&key, &out)?;
        if out.insert(key.clone(), value.clone()).is_err() {
            return Err(i.fault(uast_eval::Fault::NoKey { key }));
        }
    }
    Ok(Value::map(out))
}

/// `bytes.fromhex(text)`: the bytes two hexadecimal digits each stand for,
/// whitespace between pairs ignored. What is no digit is named by its
/// place in the text, which for a digit missing at the end is the end.
fn bytes_fromhex(
    i: &mut uast_eval::Interpreter,
    a: uast_eval::Arguments,
) -> crate::library::helpers::Outcome {
    let given = crate::library::helpers::arg(i, &a, 0, "string")?;
    let Ok(text) = crate::library::helpers::text(i, &given) else {
        let class = crate::library::sys_module::class_name(i, &given);
        return Err(crate::library::helpers::fail(
            i,
            ErrorKind::Type,
            format!("fromhex() argument must be str, not {class}"),
        ));
    };
    // Whitespace may come before each pair of digits, not inside one.
    let mut out = vec![];
    let length = text.chars().count();
    let mut chars = text.chars().enumerate().peekable();
    loop {
        while chars.next_if(|(_, c)| c.is_ascii_whitespace()).is_some() {}
        let Some((at, high)) = chars.next() else {
            break;
        };
        let digit = |at: usize, c: Option<char>| c.and_then(|c| c.to_digit(16)).ok_or(at);
        let low = chars.next();
        let byte = digit(at, Some(high)).and_then(|high| {
            let low = digit(low.map_or(length, |(at, _)| at), low.map(|(_, c)| c))?;
            Ok((high * 16 + low) as u8)
        });
        match byte {
            Ok(byte) => out.push(byte),
            Err(at) => {
                return Err(crate::library::helpers::fail(
                    i,
                    ErrorKind::Value,
                    format!("non-hexadecimal number found in fromhex() arg at position {at}"),
                ));
            }
        }
    }
    Ok(Value::bytes(out))
}

/// The members of a slice: its bounds, and `indices(length)`.
fn slice_member(value: &Value, bounds: &uast_eval::SliceValue, name: &str) -> Option<Value> {
    match name {
        "start" => Some(bounds.start.clone()),
        "stop" => Some(bounds.stop.clone()),
        "step" => Some(bounds.step.clone()),
        "indices" => Some(method(name, value, |i, r, a| {
            let Some(bounds) = r.opaque::<uast_eval::SliceValue>() else {
                unreachable!()
            };
            let length = crate::library::helpers::only(i, &a, "slice.indices")?;
            let length = crate::library::sys_module::index(i, &length)?;
            if length < 0 {
                return Err(crate::library::helpers::fail(
                    i,
                    ErrorKind::Value,
                    "length should not be negative",
                ));
            }
            // Only `None` is a bound left out; anything else must be a
            // whole number, as an index is one. The step is read first
            // and refused if it is zero, then the start, then the stop.
            let step = crate::library::helpers::slice_bound(i, &bounds.step)?.unwrap_or(1);
            if step == 0 {
                return Err(crate::library::helpers::fail(
                    i,
                    ErrorKind::Value,
                    "slice step cannot be zero",
                ));
            }
            let start_given = crate::library::helpers::slice_bound(i, &bounds.start)?;
            let stop_given = crate::library::helpers::slice_bound(i, &bounds.stop)?;
            let (low, high) = if step < 0 {
                (-1, length - 1)
            } else {
                (0, length)
            };
            let fix = |v: Option<i128>, default: i128| match v {
                None => default,
                Some(n) if n < 0 => (n + length).max(low),
                Some(n) => n.min(high),
            };
            let start = fix(start_given, if step < 0 { high } else { low });
            let stop = fix(stop_given, if step < 0 { low } else { high });
            Ok(Value::tuple(vec![
                Value::Int(start),
                Value::Int(stop),
                Value::Int(step),
            ]))
        })),
        _ => None,
    }
}

/// The qualified name of a function the lowering named: lowered names are
/// `$<path>#<n>`, where the path is the qualified name and its last part
/// the name.
pub(crate) fn qualified(lowered: &str) -> &str {
    let full = lowered.trim_start_matches('$');
    full.rsplit_once('#').map_or(full, |(path, _)| path)
}
