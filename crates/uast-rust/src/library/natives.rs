//! The bodies of the [`Intrinsic`]s, the functions the lowering calls by
//! `$name` (and the prelude by `__rt_name`): what Rust's syntax means where
//! the semantic layer has no construct of its own for it.

use crate::class_kind::ClassKind;
use crate::intrinsic::Intrinsic;
use crate::library::bit_op::BitOp;
use crate::library::collections;
use crate::library::compare::{compare, equal};
use crate::library::helpers::*;
use crate::library::values::*;
use crate::library::{format, iterators, numbers, types};
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Native, Value};

type Body = fn(&mut Interpreter, Arguments) -> Outcome;

/// The native that runs `which`.
pub(crate) fn native(which: Intrinsic) -> Value {
    let body: Body = match which {
        Intrinsic::StructType => types::struct_type,
        Intrinsic::EnumType => types::enum_type,
        Intrinsic::Impl => types::implement,
        Intrinsic::Trait => types::declare_trait,
        Intrinsic::Struct => types::make_struct,
        Intrinsic::Is => types::is,
        Intrinsic::IsTuple => is_tuple,
        Intrinsic::PatternEqual => pattern_equal,
        Intrinsic::FieldFromEnd => field_from_end,
        Intrinsic::FromEnd => from_end,
        Intrinsic::Middle => middle,
        Intrinsic::Length => |_, a| Ok(Value::Int(collections::length(&arg(&a, 0)) as i128)),
        Intrinsic::Index => collections::index,
        Intrinsic::SliceMethod => collections::slice_method,
        Intrinsic::StdItem => |i, a| {
            // What a path through the standard library names, or nothing.
            let Some(mut value) = crate::library::globals::global(host(i), "std") else {
                return Ok(Value::None);
            };
            for segment in elements(&arg(&a, 0)) {
                let segment = text(&segment).unwrap_or_default();
                match i.member(&value, &segment) {
                    Ok(v) => value = v,
                    Err(_) => return Ok(Value::None),
                }
            }
            Ok(value)
        },
        Intrinsic::MembersOrNone => |i, a| {
            // The members of a value, one through another, or nothing.
            let mut value = arg(&a, 0);
            for segment in elements(&arg(&a, 1)) {
                if matches!(value, Value::None) {
                    break;
                }
                let segment = text(&segment).unwrap_or_default();
                match i.member(&value, &segment) {
                    Ok(v) => value = v,
                    Err(_) => return Ok(Value::None),
                }
            }
            Ok(value)
        },
        Intrinsic::SetIndex => collections::set_index,
        Intrinsic::Repeat => collections::repeat,
        Intrinsic::Range => collections::range,
        Intrinsic::Array => |_, a| Ok(deref(&arg(&a, 0))),
        // A value as it is: what a field holds, read as a value rather
        // than as the method a call of the field's name would be.
        Intrinsic::Held => |_, a| Ok(arg(&a, 0)),
        Intrinsic::SetField => |i, a| {
            set_field(
                i,
                &arg(&a, 0),
                &text(&arg(&a, 1)).unwrap_or_default(),
                arg(&a, 2),
            )?;
            Ok(Value::None)
        },
        Intrinsic::Ref => reference,
        Intrinsic::Previous => |_, a| {
            let name = text(&arg(&a, 0)).unwrap_or_default();
            Ok(match arg(&a, 1) {
                Value::Function(marker) => marker.scope().lookup(&name).unwrap_or(Value::None),
                _ => Value::None,
            })
        },
        Intrinsic::ModuleItems => |i, a| {
            let Value::Function(marker) = arg(&a, 0) else {
                return Err(wrong(i, "a module without its scope"));
            };
            let mut items = uast_eval::Map::namespace();
            for (name, value) in marker.scope().bindings() {
                if !name.starts_with('$') {
                    items.insert_str(&name, value);
                }
            }
            Ok(Value::map(items))
        },
        Intrinsic::RefField => |_, a| {
            let object = arg(&a, 0);
            let field = text(&arg(&a, 1)).unwrap_or_default();
            Ok(Value::Opaque(Rc::new(Reference::Field(object, field))))
        },
        Intrinsic::RefIndex => |_, a| {
            let container = deref(&arg(&a, 0));
            Ok(Value::Opaque(Rc::new(Reference::Element(
                container,
                deref(&arg(&a, 1)),
            ))))
        },
        Intrinsic::Deref => deref_value,
        Intrinsic::DerefSet => |i, a| {
            let target = arg(&a, 0);
            write_through(i, &target, arg(&a, 1))?;
            Ok(Value::None)
        },
        Intrinsic::Char => |_, a| Ok(deref(&arg(&a, 0))),
        // `c"..."`: its bytes, the NUL the literal ends with left off.
        Intrinsic::Cstr => |i, a| match bytes_of(&arg(&a, 0)) {
            Some(b) => Ok(crate::library::c_strings::c_str(&b)),
            None => Err(wrong(i, "a C string of no bytes")),
        },
        Intrinsic::Cast => numbers::cast,
        Intrinsic::Compare => compare_values,
        Intrinsic::Add => numbers::add,
        Intrinsic::AddAssign => numbers::add_assign,
        Intrinsic::Div => numbers::divide,
        Intrinsic::BitAnd => |i, a| numbers::bits(i, BitOp::And, a),
        Intrinsic::BitOr => |i, a| numbers::bits(i, BitOp::Or, a),
        Intrinsic::BitXor => |i, a| numbers::bits(i, BitOp::Xor, a),
        Intrinsic::Not => numbers::not,
        Intrinsic::IntoIter => |i, a| iterators::into_iter(i, &arg(&a, 0)),
        Intrinsic::IsNone => |_, a| Ok(Value::Bool(matches!(option_of(&arg(&a, 0)), Some(None)))),
        Intrinsic::IsBreak => is_break,
        Intrinsic::Residual => residual,
        Intrinsic::Output => |_, a| Ok(read_field(&arg(&a, 0), "0").unwrap_or(Value::None)),
        Intrinsic::Default => |i, a| {
            let ty = text(&arg(&a, 0)).unwrap_or_default();
            numbers::default_of(i, &ty)
        },
        Intrinsic::OptionIter => |i, a| {
            let items = match option_of(&arg(&a, 0)) {
                Some(Some(v)) => vec![v],
                _ => vec![],
            };
            Ok(iterators::iter_of(i, items))
        },
        Intrinsic::OptionMethod => option_method,
        Intrinsic::ContextError => |_, a| {
            Ok(Value::Opaque(Rc::new(ContextError {
                context: arg(&a, 1),
                cause: arg(&a, 0),
            })))
        },
        Intrinsic::Panic => |i, a| {
            let message = format::display(i, &arg(&a, 0))?;
            Err(panic_at(message, text(&arg(&a, 1))))
        },
        Intrinsic::Print => print,
        Intrinsic::Format => format::format,
        Intrinsic::AsStr => |_, a| Ok(Value::str(text(&arg(&a, 0)).unwrap_or_default())),
        Intrinsic::AssertEqual => assert_equal,
        Intrinsic::Cfg => |i, a| {
            let predicate = text(&arg(&a, 0)).unwrap_or_default();
            Ok(Value::Bool(host(i).cfg_holds(&predicate)))
        },
        Intrinsic::CompileEnv => compile_env,
        Intrinsic::Concat => |i, a| {
            let mut out = String::new();
            for v in &a.positional {
                out.push_str(&format::display(i, v)?);
            }
            Ok(Value::str(out))
        },
        Intrinsic::Include => include,
        Intrinsic::Dbg => |i, a| {
            let v = arg(&a, 0);
            let shown = format::debug(i, &v, true, 0)?;
            let line = format!(
                "[{}] {} = {shown}\n",
                "src",
                text(&arg(&a, 1)).unwrap_or_default()
            );
            host(i).out(true, line.as_bytes());
            Ok(v)
        },
    };
    Native::value(&which.to_string(), body)
}

fn is_tuple(_: &mut Interpreter, a: Arguments) -> Outcome {
    let n = int_of(&arg(&a, 1)).unwrap_or(-1);
    Ok(Value::Bool(match deref(&arg(&a, 0)) {
        Value::Tuple(t) => t.len() as i128 == n,
        Value::List(l) => l.borrow().len() as i128 == n,
        _ => false,
    }))
}

/// Whether a value matches a pattern that is a path or a literal: a unit
/// struct or variant, a constant, a number, string or character.
fn pattern_equal(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = deref(&arg(&a, 0));
    let p = deref(&arg(&a, 1));
    Ok(Value::Bool(match (&v, &p) {
        (Value::Object(o), Value::Class(c)) => o.class.derives(c),
        (Value::Object(o), Value::Object(q)) if !Rc::ptr_eq(&o.class, &q.class) => false,
        // A unit variant or struct: its class says all.
        (Value::Object(_), Value::Object(q))
            if ClassKind::of(&q.class) == Some(ClassKind::Unit) =>
        {
            true
        }
        (_, Value::Class(_)) => false,
        _ => equal(i, &v, &p)?,
    }))
}

/// The fields of a tuple struct or variant, or of a tuple, in order.
fn positional_fields(v: &Value) -> Vec<Value> {
    match deref(v) {
        Value::Tuple(t) => t.to_vec(),
        Value::Object(o) => {
            let fields = o.fields.borrow();
            (0..)
                .map_while(|at: usize| fields.get_str(&at.to_string()))
                .collect()
        }
        _ => vec![],
    }
}

fn field_from_end(i: &mut Interpreter, a: Arguments) -> Outcome {
    let fields = positional_fields(&arg(&a, 0));
    let back = int_of(&arg(&a, 1)).unwrap_or(0) as usize;
    match fields.len().checked_sub(back + 1) {
        Some(at) => Ok(fields[at].clone()),
        None => Err(wrong(i, "a pattern with more fields than its value")),
    }
}

fn elements(v: &Value) -> Vec<Value> {
    match deref(v) {
        Value::List(l) => l.borrow().clone(),
        Value::Tuple(t) => t.to_vec(),
        Value::Bytes(b) => b.iter().map(|x| Value::Int(*x as i128)).collect(),
        other => match text(&other) {
            Some(s) => s.chars().map(|c| Value::str(c.to_string())).collect(),
            None => vec![],
        },
    }
}

fn from_end(i: &mut Interpreter, a: Arguments) -> Outcome {
    let items = elements(&arg(&a, 0));
    let back = int_of(&arg(&a, 1)).unwrap_or(0) as usize;
    match items.len().checked_sub(back) {
        Some(at) if at < items.len() => Ok(items[at].clone()),
        _ => Err(wrong(i, "a pattern with more elements than its value")),
    }
}

/// `value[start..len - end]`: what a `rest @ ..` in a slice pattern binds.
fn middle(_: &mut Interpreter, a: Arguments) -> Outcome {
    let items = elements(&arg(&a, 0));
    let start = int_of(&arg(&a, 1)).unwrap_or(0) as usize;
    let end = items
        .len()
        .saturating_sub(int_of(&arg(&a, 2)).unwrap_or(0) as usize);
    Ok(Value::list(
        items
            .get(start..end.max(start))
            .map(<[Value]>::to_vec)
            .unwrap_or_default(),
    ))
}

/// `&mut name`: a reference to the variable, found from the scope the
/// marker function was made in.
fn reference(i: &mut Interpreter, a: Arguments) -> Outcome {
    let name = text(&arg(&a, 0)).unwrap_or_default();
    let scope = match &arg(&a, 1) {
        Value::Function(closure) => closure.scope().clone(),
        _ => match i.current_scope() {
            Some(scope) => scope,
            None => return Err(wrong(i, "a reference outside any scope")),
        },
    };
    let current = scope.lookup(&name).unwrap_or(Value::None);
    // A reference to a variable holding a reference is that reference.
    if current.opaque::<Reference>().is_some() {
        return Ok(current);
    }
    Ok(Value::Opaque(Rc::new(Reference::Variable(scope, name))))
}

/// `*value`.
fn deref_value(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = arg(&a, 0);
    if v.opaque::<Reference>().is_some() || v.opaque::<Shared>().is_some() {
        return Ok(deref(&v));
    }
    if let Value::Object(o) = &v
        && o.class.member("deref").is_some()
    {
        let f = i.member(&v, "deref")?;
        return i.call(&f, Arguments::default());
    }
    Ok(v)
}

fn compare_values(i: &mut Interpreter, a: Arguments) -> Outcome {
    let op = text(&arg(&a, 0)).unwrap_or_default();
    let (x, y) = (arg(&a, 1), arg(&a, 2));
    Ok(Value::Bool(match op.as_str() {
        "==" => equal(i, &x, &y)?,
        "!=" => !equal(i, &x, &y)?,
        "<" => compare(i, &x, &y)?.is_lt(),
        "<=" => compare(i, &x, &y)?.is_le(),
        ">" => compare(i, &x, &y)?.is_gt(),
        ">=" => compare(i, &x, &y)?.is_ge(),
        other => return Err(wrong(i, format!("the comparison {other}"))),
    }))
}

/// Whether `?` returns early on this value: `None`, or `Err`.
fn is_break(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = arg(&a, 0);
    if let Some(o) = option_of(&v) {
        return Ok(Value::Bool(o.is_none()));
    }
    if let Some(r) = result_of(&v) {
        return Ok(Value::Bool(r.is_err()));
    }
    Err(wrong(i, "`?` on a value that is no Option or Result"))
}

/// What `?` returns early with: `None`, or the error, converted into the
/// function's error type as `From` does.
fn residual(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = arg(&a, 0);
    if option_of(&v).is_some() {
        return Ok(nothing(i));
    }
    match result_of(&v) {
        Some(Err(e)) => {
            let returns = text(&arg(&a, 1)).unwrap_or_default();
            let e = convert_error(i, e, &returns)?;
            Ok(err(i, e))
        }
        _ => Ok(v),
    }
}

/// `From::from(e)` into the error type of `returns` (`Result<T, E>`),
/// when the program implements it for `E`.
fn convert_error(i: &mut Interpreter, e: Value, returns: &str) -> Result<Value, Exception> {
    let inner = returns
        .trim()
        .strip_suffix('>')
        .and_then(|r| r.split_once('<'))
        .map(|(_, args)| numbers::split_top(args))
        .unwrap_or_default();
    let Some(error_type) = inner.get(1) else {
        return Ok(e);
    };
    let name = types::registered_name(error_type);
    let Some(Value::Class(class)) = i.current_scope().and_then(|s| s.lookup(&name)) else {
        return Ok(e);
    };
    // Already of that type.
    if let Value::Object(o) = deref(&e)
        && o.class.derives(&class)
    {
        return Ok(e);
    }
    match class.member("from") {
        Some(from) => i.call(&from, Arguments::new(vec![e])),
        None => Ok(e),
    }
}

/// `place.take()` and the other `Option` methods that change the place
/// they are called on; on anything else, the plain method.
fn option_method(i: &mut Interpreter, a: Arguments) -> Outcome {
    let name = text(&arg(&a, 0)).unwrap_or_default();
    let place = arg(&a, 1);
    let rest: Vec<Value> = a.positional.iter().skip(2).cloned().collect();
    let current = deref(&place);
    let Some(held) = option_of(&current) else {
        let f = i.member(&current, &name)?;
        let mut arguments = Arguments::new(rest);
        arguments.keywords = a.keywords.clone();
        return i.call(&f, arguments);
    };
    let writable = place.opaque::<Reference>().is_some();
    let set = |i: &mut Interpreter, v: Value| -> Result<(), Exception> {
        if writable {
            write_through(i, &place, v)
        } else {
            Err(wrong(i, format!("`{name}` of an Option that is no place")))
        }
    };
    match name.as_str() {
        "take" => {
            let none = nothing(i);
            set(i, none)?;
            Ok(current)
        }
        "take_if" => {
            let Some(v) = held else {
                return Ok(current);
            };
            let take = i.call(&arg(&a, 2), Arguments::new(vec![v]))?;
            if take.truthy() {
                let none = nothing(i);
                set(i, none)?;
                Ok(current)
            } else {
                Ok(nothing(i))
            }
        }
        "replace" => {
            let new = some(i, arg(&a, 2));
            set(i, new)?;
            Ok(current)
        }
        "insert" => {
            let v = arg(&a, 2);
            let new = some(i, v.clone());
            set(i, new)?;
            Ok(v)
        }
        "get_or_insert" | "get_or_insert_with" => match held {
            Some(v) => Ok(v),
            None => {
                let v = if name == "get_or_insert" {
                    arg(&a, 2)
                } else {
                    i.call(&arg(&a, 2), Arguments::default())?
                };
                let new = some(i, v.clone());
                set(i, new)?;
                Ok(v)
            }
        },
        other => Err(wrong(i, format!("an Option has no method {other}"))),
    }
}

/// `print!`, `println!`, `eprint!`, `eprintln!`.
fn print(i: &mut Interpreter, a: Arguments) -> Outcome {
    let error = text(&arg(&a, 0)).as_deref() == Some("stderr");
    let mut line = text(&arg(&a, 1)).unwrap_or_default();
    if arg(&a, 2).truthy() {
        line.push('\n');
    }
    host(i).out(error, line.as_bytes());
    Ok(Value::None)
}

fn assert_equal(i: &mut Interpreter, a: Arguments) -> Outcome {
    let (left, right) = (arg(&a, 0), arg(&a, 1));
    let want_equal = arg(&a, 2).truthy();
    if equal(i, &left, &right)? == want_equal {
        return Ok(Value::None);
    }
    let l = format::debug(i, &left, false, 0)?;
    let r = format::debug(i, &right, false, 0)?;
    let op = if want_equal { "==" } else { "!=" };
    let mut message = format!("assertion `left {op} right` failed");
    if let Some(m) = text(&arg(&a, 3)) {
        message.push_str(": ");
        message.push_str(&m);
    }
    Err(panic(format!("{message}\n  left: {l}\n right: {r}")))
}

/// `env!` and `option_env!`: the environment the program was built with,
/// which for a program built and run in one step is the one it runs with.
fn compile_env(i: &mut Interpreter, a: Arguments) -> Outcome {
    let key = text(&arg(&a, 0)).unwrap_or_default();
    let required = arg(&a, 1).truthy();
    let found = host(i).variable(&key);
    if required {
        return match found {
            Some(v) => Ok(Value::str(v)),
            None => Err(wrong(
                i,
                format!("environment variable `{key}` not defined at compile time"),
            )),
        };
    }
    let found = found.map(Value::str);
    Ok(option(i, found))
}

/// `include_str!` and `include_bytes!`, from the directory of the file
/// that names them.
fn include(i: &mut Interpreter, a: Arguments) -> Outcome {
    let path = text(&arg(&a, 0)).unwrap_or_default();
    let file = text(&arg(&a, 1)).unwrap_or_default();
    let bytes = arg(&a, 2).truthy();
    let base = std::path::Path::new(&file)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let full = host(i).resolve(&base.join(&path).to_string_lossy());
    let contents = match host(i).system.read(&full) {
        Ok(c) => c,
        Err(e) => return Err(wrong(i, format!("couldn't read {}: {e}", full.display()))),
    };
    if bytes {
        return Ok(Value::bytes(contents));
    }
    match String::from_utf8(contents) {
        Ok(s) => Ok(Value::str(s)),
        Err(_) => Err(wrong(i, format!("{} is not UTF-8", full.display()))),
    }
}
