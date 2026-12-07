//! `_pickle`: the pickle format in Rust, under lib/pickle.py.
//!
//! A pickle goes through its tree in the UAST both ways: `dumps` lowers the
//! value to a pickle graph and writes the graph's tree with uast-pickle's
//! writer, and `loads` reads the bytes into a tree with uast-pickle's
//! reader and makes the values the tree holds. The program is called back
//! only for what a class decides (`__reduce_ex__`, `__setstate__`,
//! `find_class` and the other hooks).

use crate::library::builtins::raise;
use crate::library::dump_hooks::DumpHooks;
use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::{Outcome, arg, native, opt};
use crate::library::load_hooks::LoadHooks;
use crate::library::modules::module_of;
use crate::library::pickle_lowering::{PickleLowering, pickling_error};
use crate::library::pickle_raising::{PickleRaising, unpickling};
use uast_eval::{Interpreter, Map, Value};
use uast_pickle::{PickleError, PickleParser, PickleWriter, Protocol};

pub(crate) fn module() -> Map {
    module_of(
        "_pickle",
        vec![
            (
                "dumps",
                native("dumps", |i, a| {
                    let obj = arg(i, &a, 0, "obj")?;
                    let protocol = match arg(i, &a, 1, "protocol")? {
                        Value::Int(n) => n,
                        _ => return Err(pickling_error(i, "the protocol is not an integer")),
                    };
                    dumps(
                        i,
                        &obj,
                        protocol,
                        opt(&a, 2, "persistent_id"),
                        opt(&a, 3, "reducer_override"),
                        // None is a table too, one that cannot be indexed.
                        a.get(4, "dispatch_table").cloned(),
                        opt(&a, 5, "extension_code"),
                    )
                }),
            ),
            // An object's own attributes as its instance holds them, shared,
            // whatever its class says `__dict__` is: what partial's
            // `__setstate__` restores, as CPython's sets the partial's own
            // dictionary.
            (
                "own_fields",
                native("own_fields", |i, a| match arg(i, &a, 0, "obj")? {
                    Value::Object(object) => {
                        object.fields.borrow_mut().make_data();
                        Ok(Value::Map(object.fields.clone()))
                    }
                    other => {
                        let kind = crate::library::sys_module::class_name(i, &other);
                        let message = format!("'{kind}' object has no instance attributes");
                        Err(crate::library::helpers::fail(
                            i,
                            uast_eval::ErrorKind::Type,
                            message,
                        ))
                    }
                }),
            ),
            (
                "python3_global",
                native("python3_global", |i, a| {
                    let module = arg(i, &a, 0, "module")?;
                    let name = arg(i, &a, 1, "name")?;
                    let (Value::Str(module), Value::Str(name)) = (&module, &name) else {
                        return Err(unpickling(i, "a global's module and name are str"));
                    };
                    let (module, name) = uast_pickle::python3_global(module, name);
                    Ok(Value::tuple(vec![Value::str(module), Value::str(name)]))
                }),
            ),
            (
                "loads",
                native("loads", |i, a| {
                    let data = arg(i, &a, 0, "data")?;
                    let find_class = arg(i, &a, 1, "find_class")?;
                    let as_written = opt(&a, 3, "as_written").is_some_and(|v| v.truthy());
                    loads(
                        i,
                        &data,
                        find_class,
                        opt(&a, 2, "persistent_load"),
                        as_written,
                    )
                }),
            ),
        ],
    )
}

/// `pickle.<name>`, of lib/pickle.py.
pub(crate) fn pickle_member(i: &mut Interpreter, name: &str) -> Outcome {
    let pickle = i.import("pickle")?;
    i.member(&pickle, name)
}

/// The built-in `name`, as a program names it.
fn builtin(i: &mut Interpreter, name: &str) -> Outcome {
    if let Some(value) = i.host().global(name) {
        return Ok(value);
    }
    // A built-in written in Python (`bytearray`) is in the module that
    // defines it.
    match i.host().global_module(name) {
        Some(module) => {
            let module = i.import(&module)?;
            i.member(&module, name)
        }
        None => Err(raise(
            i,
            ExceptionClass::NameError,
            vec![Value::str(format!("name '{name}' is not defined"))],
        )),
    }
}

fn dumps(
    i: &mut Interpreter,
    obj: &Value,
    protocol: i128,
    persistent_id: Option<Value>,
    reducer_override: Option<Value>,
    dispatch_table: Option<Value>,
    extension_code: Option<Value>,
) -> Outcome {
    let protocol = i64::try_from(protocol)
        .ok()
        .and_then(|n| Protocol::new(n).ok())
        .ok_or_else(|| pickling_error(i, "pickle protocol must be <= 5"))?;
    let hooks = DumpHooks {
        persistent_id,
        reducer_override,
        dispatch_table,
        extension_code,
        reduction: pickle_member(i, "_reduction")?,
        module_of: pickle_member(i, "_module_of")?,
        kind: builtin(i, "type")?,
        bytearray: builtin(i, "bytearray")?,
        batch: pickle_member(i, "_batch")?,
    };
    let mut lowering = PickleLowering::new(hooks, i64::from(protocol.number()));
    let root = lowering.lower(i, obj)?;
    let tree = lowering
        .graph
        .into_tree(root, protocol)
        .map_err(|e| pickling_error(i, &e.to_string()))?;
    let bytes = PickleWriter::write(&tree, None).map_err(|e| pickling_error(i, &e.to_string()))?;
    Ok(Value::bytes(bytes))
}

/// The value of the pickle at the start of `data`, and where it ends.
fn loads(
    i: &mut Interpreter,
    data: &Value,
    find_class: Value,
    persistent_load: Option<Value>,
    as_written: bool,
) -> Outcome {
    let Value::Bytes(bytes) = data else {
        return Err(unpickling(i, "a pickle is read from bytes"));
    };
    // An unpickler with its own `find_class` sees every global the pickle
    // names, including those of a call that spells a plain value.
    let read = if as_written {
        PickleParser::read_as_written(bytes)
    } else {
        PickleParser::read(bytes)
    };
    let parsed = match read {
        Ok(parsed) => parsed,
        Err(PickleError::Truncated { .. }) if bytes.is_empty() => {
            return Err(raise(
                i,
                ExceptionClass::EOFError,
                vec![Value::str("Ran out of input")],
            ));
        }
        Err(PickleError::Truncated { .. }) => {
            return Err(unpickling(i, "pickle data was truncated"));
        }
        Err(e) => return Err(unpickling(i, &e.to_string())),
    };
    let hooks = LoadHooks {
        find_class,
        persistent_load,
        build: pickle_member(i, "_build")?,
        instantiate: pickle_member(i, "_instantiate")?,
        extension: pickle_member(i, "_extension")?,
        set: builtin(i, "set")?,
        frozenset: builtin(i, "frozenset")?,
        bytearray: builtin(i, "bytearray")?,
    };
    let value = PickleRaising::new(&parsed.tree, hooks).pickled(i)?;
    let end = Value::Int(parsed.end as i128);
    Ok(Value::tuple(vec![value, end]))
}
