//! The names a Rust program does not bind itself: the prelude's, the
//! standard library's paths (`std::env::var`), its types (`String::new`)
//! and the runtime's `$` functions.

use crate::intrinsic::Intrinsic;
use crate::intrinsic_keyword::IntrinsicKeyword;
use crate::library::collections::new_map;
use crate::library::helpers::*;
use crate::library::values::*;
use crate::library::{RustHost, iterators, natives, numbers, os};
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, Exception, Interpreter, Native, Value};
mod type_name;
pub use type_name::TypeName;
mod module;
pub use module::Module;

const TYPES: &[&str] = &[
    "String",
    "Vec",
    "Box",
    "Rc",
    "Arc",
    "Weak",
    "RefCell",
    "Cell",
    "Mutex",
    "RwLock",
    "OnceCell",
    "OnceLock",
    "HashMap",
    "HashSet",
    "BTreeMap",
    "BTreeSet",
    "VecDeque",
    "BinaryHeap",
    "PathBuf",
    "Path",
    "OsString",
    "OsStr",
    "CString",
    "CStr",
    "Command",
    "Stdio",
    "File",
    "OpenOptions",
    "str",
    "char",
    "bool",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
    "Default",
    "ToString",
    "Iterator",
    "IntoIterator",
    "DoubleEndedIterator",
    "ExactSizeIterator",
    "Extend",
    "FromIterator",
    "From",
    "Into",
    "TryFrom",
    "TryInto",
    "ToOwned",
    "Clone",
    "Copy",
    "PartialEq",
    "PartialOrd",
    "Ord",
    "Eq",
    "Hash",
    "AsRef",
    "AsMut",
    "Borrow",
    "BorrowMut",
    "FromStr",
    "Display",
    "Debug",
    "Formatter",
    "Write",
    "Read",
    "BufRead",
    "Seek",
    "Cow",
    "Reverse",
    "Error",
    "ErrorKind",
    "VarError",
    "ExitStatus",
    "Output",
    "Infallible",
    "Deref",
    "DerefMut",
    "Drop",
    "Fn",
    "FnMut",
    "FnOnce",
    "Send",
    "Sync",
    "Sized",
    "Any",
    "BufReader",
    "BufWriter",
    "Wrapping",
    "PhantomData",
    "ParseIntError",
    "Utf8Error",
    "FromUtf8Error",
    "Duration",
    "Instant",
    "SystemTime",
];

pub(crate) fn global(h: &mut RustHost, name: &str) -> Option<Value> {
    if let Some(v) = h.globals.get(name) {
        return Some(v.clone());
    }
    let made = if let Some(which) = Intrinsic::from_global(name) {
        Some(natives::native(which))
    } else {
        match name {
            // The prelude's own names, once it has run.
            "Some" | "None" | "Ok" | "Err" | "Option" | "Result" | "Duration" => {
                return h.prelude_value(name);
            }
            "std" => Some(module("std")),
            "drop" => Some(Native::value("drop", |_, _| Ok(Value::None))),
            _ if TYPES.contains(&name) => Some(type_name(name)),
            _ => None,
        }
    }?;
    h.globals.insert(name.to_string(), made.clone());
    Some(made)
}

pub(crate) fn module(path: &str) -> Value {
    Value::Opaque(Rc::new(Module(path.to_string())))
}

pub(crate) fn type_name(name: &str) -> Value {
    Value::Opaque(Rc::new(TypeName(name.to_string())))
}

const MODULES: &[&str] = &[
    "env",
    "process",
    "fs",
    "path",
    "io",
    "mem",
    "panic",
    "pin",
    "cmp",
    "iter",
    "str",
    "char",
    "collections",
    "fmt",
    "ffi",
    "error",
    "rc",
    "cell",
    "sync",
    "boxed",
    "string",
    "vec",
    "option",
    "result",
    "convert",
    "num",
    "ops",
    "hash",
    "borrow",
    "marker",
    "default",
    "slice",
    "time",
    "thread",
    "any",
    "ptr",
    "prelude",
    "consts",
    "hash_map",
    "btree_map",
    "atomic",
    "array",
    "clone",
    "primitive",
    "os",
    "unix",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "usize",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "isize",
    "f32",
    "f64",
    "v1",
    "rust_2015",
    "rust_2018",
    "rust_2021",
    "rust_2024",
];

/// The item `name` of the module at `path`.
pub(crate) fn module_member(h: &mut RustHost, path: &str, name: &str) -> Option<Value> {
    let last = path.rsplit("::").next().unwrap_or(path);
    let found = match last {
        "env" => os::env(name),
        "consts" if path.ends_with("env::consts") => os::env_const(name),
        "consts" => float_const(name),
        "process" => os::process(name),
        "fs" => os::fs(name),
        "io" => os::io(name),
        "mem" => mem(name),
        "panic" => panic_function(name),
        "cmp" => match name {
            "Ordering" => h.prelude_value("Ordering"),
            "max" | "min" => Some(Native::value(name, {
                let max = name == "max";
                move |i, a| {
                    let (x, y) = (arg(&a, 0), arg(&a, 1));
                    let o = crate::library::compare::compare(i, &x, &y)?;
                    Ok(if o.is_gt() == max && !o.is_eq() {
                        x
                    } else if o.is_eq() {
                        if max { y } else { x }
                    } else {
                        y
                    })
                }
            })),
            _ => None,
        },
        "iter" => iter_function(name),
        "str" => match name {
            "from_utf8" => Some(Native::value(name, |i, a| {
                let bytes = bytes_of(&arg(&a, 0)).unwrap_or_default();
                Ok(match String::from_utf8(bytes) {
                    Ok(s) => ok(i, Value::str(s)),
                    Err(e) => err(i, Value::str(e.to_string())),
                })
            })),
            _ => None,
        },
        "atomic" if name == "Ordering" => Some(type_name("atomic::Ordering")),
        "any" if name == "type_name" => Some(Native::value(name, |_, a| {
            Ok(Value::str(wanted(&a).unwrap_or_default()))
        })),
        _ => None,
    };
    if found.is_some() {
        return found;
    }
    if let Some(v) = numbers::type_namespace(last)
        && let Value::Map(m) = &v
        && let Some(found) = m.borrow().get_str(name)
    {
        return Some(found);
    }
    if MODULES.contains(&name) {
        return Some(module(&format!("{path}::{name}")));
    }
    if last == "thread" && name == "sleep" {
        return Some(Native::value(name, |_, a| {
            let d = arg(&a, 0);
            let field = |n: &str| match crate::library::helpers::read_field(&d, n) {
                Some(Value::Int(x)) => x,
                _ => 0,
            };
            let (secs, nanos) = (field("secs"), field("nanos"));
            std::thread::sleep(std::time::Duration::new(
                u64::try_from(secs).unwrap_or(0),
                u32::try_from(nanos).unwrap_or(0),
            ));
            Ok(Value::None)
        }));
    }
    if name == "Ordering"
        || (name == "VarError" && last == "env")
        || (name == "Duration" && last == "time")
        || (name == "Once" && last == "sync")
        || (matches!(name, "PanicHookInfo" | "PanicInfo" | "Location") && last == "panic")
    {
        return h.prelude_value(name);
    }
    if matches!(name, "Option" | "Result" | "Some" | "None" | "Ok" | "Err") {
        return h.prelude_value(name);
    }
    if TYPES.contains(&name) || name.chars().next().is_some_and(char::is_uppercase) {
        // `io::Error` is not `std::error::Error`.
        let n = if name == "Error" && last == "io" {
            "io::Error"
        } else {
            name
        };
        return Some(type_name(n));
    }
    None
}

fn float_const(name: &str) -> Option<Value> {
    use std::f64::consts::*;
    Some(Value::Float(match name {
        "PI" => PI,
        "E" => E,
        "TAU" => TAU,
        "SQRT_2" => SQRT_2,
        "LN_2" => LN_2,
        "LN_10" => LN_10,
        _ => return None,
    }))
}

fn mem(name: &str) -> Option<Value> {
    Some(match name {
        "take" => Native::value(name, |i, a| {
            let place = arg(&a, 0);
            let old = deref(&place);
            let fresh = empty_like(i, &old)?;
            write_through(i, &place, fresh)?;
            Ok(old)
        }),
        "replace" => Native::value(name, |i, a| {
            let place = arg(&a, 0);
            let old = deref(&place);
            write_through(i, &place, arg(&a, 1))?;
            Ok(old)
        }),
        "swap" => Native::value(name, |i, a| {
            let (x, y) = (arg(&a, 0), arg(&a, 1));
            let (vx, vy) = (deref(&x), deref(&y));
            write_through(i, &x, vy)?;
            write_through(i, &y, vx)?;
            Ok(Value::None)
        }),
        "drop" | "forget" => Native::value(name, |_, _| Ok(Value::None)),
        "transmute" => Native::value(name, transmute),
        "size_of" | "align_of" => Native::value(name, |i, a| {
            let ty = wanted(&a).unwrap_or_default();
            match size_of(&ty) {
                Some(n) => Ok(Value::Int(n)),
                None => Err(wrong(i, format!("the size of {ty} is not known here"))),
            }
        }),
        _ => return None,
    })
}

/// `mem::transmute::<_, T>(v)`: `v`'s bits read as a `T`, for the values
/// whose bits the evaluator knows: an integer as another integer type,
/// as a float of its width, or as the variant of a fieldless enum of the
/// program's with that discriminant; a float as an integer of its width.
fn transmute(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = deref(&arg(&a, 0));
    let ty = wanted(&a).unwrap_or_default();
    let ty = ty.trim();
    match (&v, ty) {
        (Value::Int(n), _) if numbers::int_type(ty).is_some() => {
            let (bits, signed) = numbers::int_type(ty).expect("checked");
            return Ok(Value::Int(numbers::wrap(*n, bits, signed)));
        }
        (Value::Int(n), "f64") => return Ok(Value::Float(f64::from_bits(*n as u64))),
        (Value::Int(n), "f32") => {
            return Ok(Value::Float(f64::from(f32::from_bits(*n as u32))));
        }
        (Value::Float(f), _) if numbers::int_type(ty).is_some_and(|(bits, _)| bits == 64) => {
            let (bits, signed) = numbers::int_type(ty).expect("checked");
            return Ok(Value::Int(numbers::wrap(f.to_bits() as i128, bits, signed)));
        }
        (Value::Float(f), _) if numbers::int_type(ty).is_some_and(|(bits, _)| bits == 32) => {
            let (bits, signed) = numbers::int_type(ty).expect("checked");
            let bits32 = (*f as f32).to_bits();
            return Ok(Value::Int(numbers::wrap(i128::from(bits32), bits, signed)));
        }
        _ => {}
    }
    if let (Value::Int(n), Some(Value::Class(e))) =
        (&v, a.keyword(IntrinsicKeyword::Class.as_str()))
        && let Some(Value::Tuple(variants)) = e.member("$variants")
    {
        for variant in variants.iter() {
            let Some(name) = text(variant) else { continue };
            let Some(value) = e.member(&name) else {
                continue;
            };
            let discriminant = match &value {
                Value::Object(o) => o.class.member("$discriminant"),
                _ => None,
            };
            if matches!(discriminant, Some(Value::Int(d)) if d == *n) {
                return Ok(value);
            }
        }
        return Err(wrong(i, format!("{n} is no discriminant of {ty}")));
    }
    Err(wrong(
        i,
        format!("mem::transmute of a {} to {ty}", v.kind_name()),
    ))
}

/// `std::panic`'s hooks: what runs when a panic leaves the program, in
/// place of the message the default hook prints.
fn panic_function(name: &str) -> Option<Value> {
    Some(match name {
        "set_hook" => Native::value(name, |i, a| {
            host(i).panic_hook = Some(deref(&arg(&a, 0)));
            Ok(Value::None)
        }),
        "take_hook" => Native::value(name, |i, _| {
            Ok(match host(i).panic_hook.take() {
                Some(hook) => hook,
                None => default_panic_hook(),
            })
        }),
        _ => return None,
    })
}

/// The hook a program has before it sets one: it writes
/// `thread 'main' panicked at ...` to the standard error.
pub(crate) fn default_panic_hook() -> Value {
    Native::value("default_hook", |i, a| {
        let info = crate::library::format::display(i, &arg(&a, 0))?;
        host(i).out(true, format!("thread 'main' {info}\n").as_bytes());
        Ok(Value::None)
    })
}

fn size_of(ty: &str) -> Option<i128> {
    let t = ty.trim();
    if let Some((bits, _)) = numbers::int_type(t) {
        return Some(bits as i128 / 8);
    }
    Some(match t {
        "f32" | "char" => 4,
        "f64" => 8,
        "bool" | "()" => 1,
        _ if t.starts_with('&') || t.starts_with("*") || t.starts_with("Box") => {
            (usize::BITS / 8) as i128
        }
        _ => return None,
    })
}

/// `Default::default()` of the type of `v`, for `mem::take`.
fn empty_like(i: &mut Interpreter, v: &Value) -> Result<Value, Exception> {
    if option_of(v).is_some() {
        return Ok(nothing(i));
    }
    Ok(match v {
        Value::List(_) => Value::list(vec![]),
        Value::Int(_) => Value::Int(0),
        Value::Float(_) => Value::Float(0.0),
        Value::Bool(_) => Value::Bool(false),
        Value::Str(_) => Value::str(""),
        Value::Opaque(o) if o.is::<RustString>() => string(""),
        Value::Opaque(o) if o.is::<PathValue>() => path_value(""),
        Value::Opaque(o) if o.is::<crate::library::collections::RustMap>() => {
            let m = o
                .downcast_ref::<crate::library::collections::RustMap>()
                .expect("checked");
            new_map(m.set, m.ordered)
        }
        Value::Object(_) => {
            let d = i.member(v, "default")?;
            i.call(&d, Arguments::default())?
        }
        other => return Err(wrong(i, format!("mem::take of a {}", other.kind_name()))),
    })
}

fn iter_function(name: &str) -> Option<Value> {
    Some(match name {
        "once" => Native::value(name, |_, a| Ok(iterators::once(arg(&a, 0)))),
        "repeat" => Native::value(name, |_, a| Ok(iterators::repeat(arg(&a, 0)))),
        "from_fn" => Native::value(name, |_, a| Ok(iterators::from_fn(arg(&a, 0)))),
        "successors" => Native::value(name, |_, a| {
            let first = option_of(&arg(&a, 0)).flatten();
            Ok(iterators::successors(first, arg(&a, 1)))
        }),
        "empty" => Native::value(name, |_, _| Ok(iterators::empty())),
        "zip" => Native::value(name, |i, a| {
            let first = iterators::into_iter(i, &arg(&a, 0))?;
            let f = i.member(&first, "zip")?;
            i.call(&f, Arguments::new(vec![arg(&a, 1)]))
        }),
        _ => return None,
    })
}

/// The associated function `name` of the type `ty`, or of the trait.
pub(crate) fn type_member(h: &mut RustHost, ty: &str, name: &str) -> Option<Value> {
    // The program's own impls on the standard library's types.
    if let Some(found) = h.impls.get(ty).and_then(|m| m.get_str(name)) {
        return Some(found);
    }
    if let Some(Value::Map(m)) = numbers::type_namespace(ty)
        && let Some(found) = m.borrow().get_str(name)
    {
        return Some(found);
    }
    if ty == "io::Error"
        && let Some(f) = os::io_error_function(name)
    {
        return Some(f);
    }
    if let Some(family) = crate::library::values::StdEnum::from_path(ty) {
        return Some(Value::Opaque(Rc::new(crate::library::values::StdVariant {
            family,
            name: name.to_string(),
        })));
    }
    if ty == "Stdio" {
        let kind = name.to_string();
        return Some(Native::value(name, move |_, _| Ok(Value::str(&kind))));
    }
    if ty == "File"
        && let Some(f) = os::file(name)
    {
        return Some(f);
    }
    let ty_owned = ty.to_string();
    let constructor: Option<fn(&mut Interpreter, &str, Arguments) -> Outcome> = match (ty, name) {
        ("String" | "OsString", "new" | "with_capacity" | "default") => {
            Some(|_, _, _| Ok(string("")))
        }
        ("CString", "new") => Some(|i, _, a| crate::library::c_strings::new(i, &a)),
        ("CString", "default") => Some(|_, _, _| Ok(crate::library::c_strings::c_str(&[]))),
        ("CStr", "from_bytes_with_nul") => {
            Some(|i, _, a| crate::library::c_strings::from_bytes_with_nul(i, &a))
        }
        ("CStr", "from_bytes_until_nul") => {
            Some(|i, _, a| crate::library::c_strings::from_bytes_until_nul(i, &a))
        }
        ("String" | "OsString", "from") => Some(|i, _, a| {
            let v = arg(&a, 0);
            let t = crate::library::format::display(i, &v)?;
            Ok(string(t))
        }),
        // `FromStr` of a string cannot fail, and still gives a `Result`.
        ("String" | "OsString" | "PathBuf", "from_str") => Some(|i, ty, a| {
            let v = arg(&a, 0);
            let t = crate::library::format::display(i, &v)?;
            let made = if ty == "PathBuf" {
                path_value(&t)
            } else {
                string(t)
            };
            Ok(ok(i, made))
        }),
        ("String", "from_utf8") => Some(|i, _, a| {
            let bytes = bytes_of(&arg(&a, 0)).unwrap_or_default();
            Ok(match String::from_utf8(bytes) {
                Ok(s) => ok(i, string(s)),
                Err(e) => err(i, Value::str(e.to_string())),
            })
        }),
        ("String", "from_utf8_lossy") => Some(|_, _, a| {
            let bytes = bytes_of(&arg(&a, 0)).unwrap_or_default();
            Ok(string(String::from_utf8_lossy(&bytes).into_owned()))
        }),
        ("Vec" | "VecDeque" | "BinaryHeap", "new" | "with_capacity" | "default") => {
            Some(|_, _, _| Ok(Value::list(vec![])))
        }
        ("Vec" | "VecDeque" | "BinaryHeap", "from" | "from_iter") => Some(|i, _, a| {
            let items = iterators::collect_all(i, &arg(&a, 0))?;
            Ok(Value::list(items))
        }),
        ("HashMap" | "HashSet" | "BTreeMap" | "BTreeSet", "new" | "with_capacity" | "default") => {
            Some(|_, ty, _| Ok(new_map(ty.ends_with("Set"), ty.starts_with("BTree"))))
        }
        ("HashMap" | "HashSet" | "BTreeMap" | "BTreeSet", "from" | "from_iter") => {
            Some(|i, ty, a| {
                let it = iterators::into_iter(i, &arg(&a, 0))?;
                iterators::collect(i, &it, Some(ty))
            })
        }
        ("Box" | "Rc" | "Arc", "new" | "from" | "pin") => Some(|_, ty, a| {
            let v = arg(&a, 0);
            Ok(if ty == "Box" {
                v
            } else {
                Value::Opaque(Rc::new(Shared(v)))
            })
        }),
        ("Rc" | "Arc", "clone") => Some(|_, _, a| Ok(deref_reference(&arg(&a, 0)))),
        ("Rc" | "Arc", "ptr_eq") => Some(|_, _, a| Ok(Value::Bool(arg(&a, 0).same(&arg(&a, 1))))),
        (
            "RefCell" | "Cell" | "Mutex" | "RwLock" | "OnceCell" | "OnceLock" | "AtomicBool"
            | "AtomicUsize" | "AtomicIsize" | "AtomicU8" | "AtomicU16" | "AtomicU32" | "AtomicU64"
            | "AtomicI8" | "AtomicI16" | "AtomicI32" | "AtomicI64" | "AtomicPtr",
            "new" | "from",
        ) => Some(|_, ty, a| {
            let v = if ty.starts_with("Once") && a.positional.is_empty() {
                Value::None
            } else {
                arg(&a, 0)
            };
            Ok(Value::Opaque(Rc::new(Cell(RefCell::new(v)))))
        }),
        ("PathBuf" | "Path", "new" | "from") => {
            Some(|_, _, a| Ok(path_value(text(&arg(&a, 0)).unwrap_or_default())))
        }
        ("PathBuf", "default") => Some(|_, _, _| Ok(path_value(""))),
        ("Command", "new") => {
            Some(|_, _, a| Ok(os::command(text(&arg(&a, 0)).unwrap_or_default())))
        }
        ("char", "from_u32") => Some(|i, _, a| {
            let c = int_of(&arg(&a, 0))
                .and_then(|n| char::from_u32(n as u32))
                .map(|c| Value::str(c.to_string()));
            Ok(option(i, c))
        }),
        ("char", "from_digit") => Some(|i, _, a| {
            let n = int_of(&arg(&a, 0)).unwrap_or(0) as u32;
            let radix = int_of(&arg(&a, 1)).unwrap_or(10) as u32;
            let c = char::from_digit(n, radix).map(|c| Value::str(c.to_string()));
            Ok(option(i, c))
        }),
        ("char", "from") => Some(|_, _, a| {
            let v = deref(&arg(&a, 0));
            Ok(match int_of(&v) {
                Some(n) => Value::str(char::from_u32(n as u32).unwrap_or('\u{fffd}').to_string()),
                None => v,
            })
        }),
        (_, "default") => Some(|i, ty, a| {
            let ty = wanted(&a).unwrap_or_else(|| ty.to_string());
            numbers::default_of(i, &ty)
        }),
        (_, "from" | "into") => Some(|i, ty, a| {
            let target = wanted(&a).unwrap_or_else(|| ty.to_string());
            convert(i, &arg(&a, 0), &target)
        }),
        (_, "try_from" | "try_into") => Some(|i, ty, a| {
            let target = wanted(&a).unwrap_or_else(|| ty.to_string());
            try_convert(i, &arg(&a, 0), &target)
        }),
        _ => None,
    };
    if let Some(body) = constructor {
        return Some(Native::value(name, move |i, a| body(i, &ty_owned, a)));
    }
    // A method called through its type or trait: `str::len(s)`,
    // `Iterator::next(&mut it)`, `ToString::to_string(&x)`.
    let method = name.to_string();
    Some(Native::value(name, move |i, a| {
        let mut rest = a.positional.clone();
        if rest.is_empty() {
            return Err(wrong(
                i,
                format!("{ty_owned}::{method} called without its receiver"),
            ));
        }
        let receiver = rest.remove(0);
        // The trait's own method of the value (`Debug::fmt`), before any
        // other of that name.
        let target = deref(&receiver);
        let qualified = format!("{ty_owned}::{method}");
        let own = match &target {
            Value::Object(o) if o.class.member(&qualified).is_some() => {
                Some(i.member(&target, &qualified)?)
            }
            _ => None,
        };
        if own.is_none() && ty_owned == "Debug" && method == "fmt" {
            let shown = crate::library::format::debug(i, &target, false, 0)?;
            if let Some(f) = rest.first().map(deref)
                && let Some(fm) = f.opaque::<crate::library::format::Formatter>()
            {
                fm.buffer.borrow_mut().push_str(&shown);
            }
            return Ok(ok(i, Value::None));
        }
        let f = match own {
            Some(f) => f,
            None => i.member(&receiver, &method)?,
        };
        let mut arguments = Arguments::new(rest);
        arguments.keywords = a.keywords.clone();
        i.call(&f, arguments)
    }))
}

fn deref_reference(v: &Value) -> Value {
    match v.opaque::<Reference>() {
        Some(_) => deref(v),
        None => v.clone(),
    }
}

/// `From::from(v)` (and `into`) for the type written `target`.
pub(crate) fn convert(i: &mut Interpreter, v: &Value, target: &str) -> Outcome {
    let head = crate::library::types::registered_name(target);
    let v = deref(v);
    Ok(match head.as_str() {
        "String" | "OsString" | "Box<str>" => string(crate::library::format::display(i, &v)?),
        "PathBuf" => path_value(text(&v).unwrap_or_default()),
        "Vec" => match &v {
            Value::List(_) => v,
            _ => match text(&v) {
                Some(s) if target.contains("u8") => byte_list(s.as_bytes()),
                _ => Value::list(iterators::collect_all(i, &v)?),
            },
        },
        "Rc" | "Arc" => Value::Opaque(Rc::new(Shared(v))),
        "f32" | "f64" => Value::Float(float_of(&v).unwrap_or(0.0)),
        _ if numbers::int_type(&head).is_some() => match int_of(&v) {
            Some(_) => {
                let (bits, signed) = numbers::int_type(&head).expect("checked");
                let n = int_of(&v).expect("checked");
                let (low, high) = numbers::bounds(bits, signed);
                if (low..=high).contains(&n) {
                    Value::Int(n)
                } else {
                    return Err(wrong(i, format!("{n} does not fit in {head}")));
                }
            }
            None => numbers::cast(i, Arguments::new(vec![v.clone(), Value::str(&head)]))?,
        },
        _ => {
            // The program's own type, with its own `from`.
            let found = i.current_scope().and_then(|s| s.lookup(&head));
            match found {
                Some(class @ Value::Class(_)) => {
                    if let Value::Object(o) = &v
                        && let Value::Class(c) = &class
                        && o.class.derives(c)
                    {
                        return Ok(v);
                    }
                    let from = i.member(&class, "from")?;
                    i.call(&from, Arguments::new(vec![v]))?
                }
                _ => v,
            }
        }
    })
}

/// `TryFrom::try_from(v)`: `Ok` of the value converted, or `Err`.
pub(crate) fn try_convert(i: &mut Interpreter, v: &Value, target: &str) -> Outcome {
    // `Result<T, E>` wanted of `try_into()?` names `T` first.
    let target = match target.trim().strip_prefix("Result<") {
        Some(rest) => numbers::split_top(rest.trim_end_matches('>'))
            .into_iter()
            .next()
            .unwrap_or_default(),
        None => target.to_string(),
    };
    match convert(i, v, &target) {
        Ok(made) => Ok(ok(i, made)),
        Err(e) => {
            let message = text(&e.value)
                .unwrap_or_else(|| "out of range integral type conversion attempted".into());
            if message.contains("does not fit") {
                let e = Value::str("out of range integral type conversion attempted");
                Ok(err(i, e))
            } else {
                Err(e)
            }
        }
    }
}
