//! Integers, floats and `bool`: parsing, casts, defaults, arithmetic that
//! differs from the evaluator's, and their methods.

use crate::library::globals::TypeName;
use crate::library::helpers::*;
use crate::library::values::*;
use uast_eval::{Arguments, Exception, Interpreter, Map, Native, Value};

/// The bits and signedness of an integer type's name.
pub(crate) fn int_type(name: &str) -> Option<(u32, bool)> {
    Some(match name.trim() {
        "u8" => (8, false),
        "u16" => (16, false),
        "u32" => (32, false),
        "u64" => (64, false),
        "u128" => (128, false),
        "usize" => (64, false),
        "i8" => (8, true),
        "i16" => (16, true),
        "i32" => (32, true),
        "i64" => (64, true),
        "i128" => (128, true),
        "isize" => (64, true),
        _ => return None,
    })
}

pub(crate) fn bounds(bits: u32, signed: bool) -> (i128, i128) {
    if signed {
        if bits == 128 {
            (i128::MIN, i128::MAX)
        } else {
            (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
        }
    } else if bits >= 127 {
        (0, i128::MAX)
    } else {
        (0, (1i128 << bits) - 1)
    }
}

/// `n` wrapped to `bits` bits, as `as` makes it.
pub(crate) fn wrap(n: i128, bits: u32, signed: bool) -> i128 {
    if bits >= 128 {
        return n;
    }
    let mask = (1i128 << bits) - 1;
    let v = n & mask;
    if signed && v >> (bits - 1) & 1 == 1 {
        v - (1i128 << bits)
    } else {
        v
    }
}

/// The standard type `str::parse` knows that the type written `ty` is,
/// by the last segment of its path.
fn scalar_named(ty: &str) -> Option<String> {
    let head = ty.split('<').next().unwrap_or(ty).trim();
    let head = head.rsplit("::").next().unwrap_or(head).trim();
    (int_type(head).is_some()
        || matches!(
            head,
            "f32" | "f64" | "bool" | "char" | "String" | "PathBuf" | "OsString"
        ))
    .then(|| head.to_string())
}

/// The scalar type named in a type written by the program, inside any
/// `Option`, `Result` or reference.
fn scalar(wanted: &str) -> Option<String> {
    let words: Vec<&str> = wanted
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .collect();
    words
        .into_iter()
        .find(|w| {
            int_type(w).is_some()
                || matches!(
                    *w,
                    "f32" | "f64" | "bool" | "char" | "String" | "PathBuf" | "OsString"
                )
        })
        .map(str::to_string)
}

/// `s.parse()`: a number, `bool` or character as `wanted` names; without
/// one, an integer, else a float.
/// What `str::parse` gives for `s`: a `Result` of the type wanted. The
/// type is the one the type written `wanted` holds (`T` of a
/// `Result<T, E>` or an `Option<T>`), or what `class` says it is: the
/// value that type's name stands for where the call is written, and the
/// name the type was declared under. A type of the program's own parses
/// through its `from_str`.
pub(crate) fn parse(
    i: &mut Interpreter,
    s: &str,
    wanted: Option<&str>,
    class: Option<(&Value, &str)>,
) -> Outcome {
    let target = wanted.map(crate::held_type::held_type);
    // A type of the program's own comes first: it may have the name of a
    // standard one.
    if let Some((value, named)) = class
        && let Some(class) = program_type(value, named)
        && let Some(parsed) = parsed_by_program(i, s, &class)?
    {
        return Ok(parsed);
    }
    let mut kind = match class.and_then(|(value, _)| value.opaque::<TypeName>()) {
        // The standard type an alias names.
        Some(named) => scalar_named(&named.0),
        None => None,
    };
    if kind.is_none() {
        kind = target.and_then(scalar_named);
    }
    if kind.is_none() {
        // A type the lowering did not resolve, by its name where the
        // call runs.
        if class.is_none()
            && let Some(class) = named_here(i, target)
            && let Some(parsed) = parsed_by_program(i, s, &class)?
        {
            return Ok(parsed);
        }
        // A type wanted of something around the call (`Vec<u32>` of a
        // `collect`) names the type somewhere in it.
        kind = wanted.and_then(scalar);
    }
    let parsed: Result<Value, String> = match kind.as_deref() {
        Some(t) if int_type(t).is_some() => {
            let (bits, signed) = int_type(t).unwrap_or((64, true));
            let (low, high) = bounds(bits, signed);
            let digits = s.strip_prefix('+').unwrap_or(s);
            match digits.parse::<i128>() {
                Ok(n) if n >= low && n <= high && !(digits.starts_with('-') && !signed) => {
                    Ok(Value::Int(n))
                }
                Ok(_) => Err("number too large or too small to fit in target type".into()),
                Err(e) => Err(if s.is_empty() {
                    "cannot parse integer from empty string".into()
                } else {
                    let _ = e;
                    "invalid digit found in string".into()
                }),
            }
        }
        Some("f32" | "f64") => s
            .parse::<f64>()
            .map(Value::Float)
            .map_err(|_| "invalid float literal".into()),
        Some("bool") => s
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| "provided string was not `true` or `false`".into()),
        Some("char") => {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Ok(Value::str(c.to_string())),
                _ => Err("too many characters in string".into()),
            }
        }
        Some("String" | "OsString") => Ok(string(s)),
        Some("PathBuf") => Ok(path_value(s)),
        _ => match s.parse::<i128>() {
            Ok(n) => Ok(Value::Int(n)),
            Err(_) => s
                .parse::<f64>()
                .map(Value::Float)
                .map_err(|_| "invalid digit found in string".into()),
        },
    };
    Ok(match parsed {
        Ok(v) => ok(i, v),
        Err(message) => {
            let e = string(message);
            err(i, e)
        }
    })
}

/// The program's own type declared as `named` that `value` is, as its
/// class: a struct or an enum, or a unit struct, whose name stands for
/// its one value. Any other object is a variable that has the type's
/// name, not the type.
fn program_type(value: &Value, named: &str) -> Option<std::rc::Rc<uast_eval::Class>> {
    match value {
        Value::Class(class) => Some(class.clone()),
        Value::Object(object) if &*object.class.name == named => Some(object.class.clone()),
        _ => None,
    }
}

/// The program's own type the type written `target` names where the call
/// runs, when it is written as one name.
fn named_here(i: &mut Interpreter, target: Option<&str>) -> Option<std::rc::Rc<uast_eval::Class>> {
    let path = target.map(crate::held_type::type_path)?;
    let [named] = path.as_slice() else {
        return None;
    };
    let scope = i.current_scope()?;
    let found = scope.lookup(named).or_else(|| i.host().global(named))?;
    program_type(&found, named)
}

/// What the `FromStr` of the program's own type `class` gives for `s`,
/// when the type has one.
fn parsed_by_program(
    i: &mut Interpreter,
    s: &str,
    class: &std::rc::Rc<uast_eval::Class>,
) -> Result<Option<Value>, Exception> {
    let Some(from_str) = class.member("from_str") else {
        return Ok(None);
    };
    i.call(&from_str, Arguments::new(vec![string(s)])).map(Some)
}

/// `Default::default()` of the type written `ty`.
pub(crate) fn default_of(i: &mut Interpreter, ty: &str) -> Outcome {
    let t = ty.trim().trim_start_matches('&').trim();
    let head = t.split('<').next().unwrap_or(t).trim();
    let head = head.rsplit("::").next().unwrap_or(head);
    Ok(match head {
        _ if int_type(head).is_some() => Value::Int(0),
        "f32" | "f64" => Value::Float(0.0),
        "bool" => Value::Bool(false),
        "char" => Value::str("\0"),
        "String" | "OsString" | "str" => string(""),
        "PathBuf" => path_value(""),
        "Vec" | "VecDeque" => Value::list(vec![]),
        "HashMap" | "BTreeMap" | "HashSet" | "BTreeSet" | "IndexMap" => {
            crate::library::collections::new_map(head.ends_with("Set"), head.starts_with("BTree"))
        }
        "Option" => nothing(i),
        "()" | "" => Value::None,
        _ if t.starts_with('(') => {
            let inner = &t[1..t.len().saturating_sub(1)];
            let mut out = vec![];
            for part in split_top(inner) {
                out.push(default_of(i, &part)?);
            }
            Value::tuple(out)
        }
        "Box" | "Rc" | "Arc" | "RefCell" | "Cell" | "Mutex" => {
            let inner = t[t.find('<').map_or(t.len(), |a| a + 1)..].trim_end_matches('>');
            let v = default_of(i, inner)?;
            if matches!(head, "RefCell" | "Cell" | "Mutex") {
                Value::Opaque(std::rc::Rc::new(Cell(std::cell::RefCell::new(v))))
            } else {
                v
            }
        }
        _ => {
            // The program's own type: its `default`.
            let Some(scope) = i.current_scope() else {
                return Err(wrong(i, format!("no default for {ty}")));
            };
            let found = scope.lookup(head).or_else(|| i.host().global(head));
            match found {
                Some(v @ (Value::Class(_) | Value::Object(_))) => {
                    let d = i.member(&v, "default")?;
                    i.call(&d, Arguments::default())?
                }
                _ => return Err(wrong(i, format!("cannot tell the default of {ty}"))),
            }
        }
    })
}

/// Splits `text` at the commas outside brackets.
pub(crate) fn split_top(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0i32;
    let mut current = String::new();
    for c in text.chars() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                if !current.trim().is_empty() {
                    out.push(current.trim().to_string());
                }
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

/// `value as ty`.
pub(crate) fn cast(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = deref(&arg(&a, 0));
    let ty = text(&arg(&a, 1)).unwrap_or_default();
    let ty = ty.trim();
    if let Some((bits, signed)) = int_type(ty) {
        let n = match &v {
            Value::Int(n) => *n,
            Value::Bool(b) => *b as i128,
            Value::Float(f) => {
                let (low, high) = bounds(bits, signed);
                if f.is_nan() {
                    0
                } else {
                    (f.trunc().max(low as f64).min(high as f64)) as i128
                }
            }
            other => match text(other).and_then(|s| {
                let mut c = s.chars();
                let first = c.next()?;
                c.next().is_none().then_some(first)
            }) {
                Some(c) => c as i128,
                None => match class_discriminant(other) {
                    Some(d) => d,
                    None => {
                        return Err(wrong(
                            i,
                            format!("cannot cast a {} to {ty}", other.kind_name()),
                        ));
                    }
                },
            },
        };
        return Ok(Value::Int(wrap(n, bits, signed)));
    }
    Ok(match ty {
        "f32" | "f64" => Value::Float(float_of(&v).unwrap_or(0.0)),
        "char" => {
            let n = int_of(&v).unwrap_or(0);
            Value::str(char::from_u32(n as u32).unwrap_or('\u{fffd}').to_string())
        }
        "bool" => v,
        _ => v,
    })
}

fn class_discriminant(v: &Value) -> Option<i128> {
    match v {
        Value::Object(o) => match o.class.member("$discriminant") {
            Some(Value::Int(n)) => Some(n),
            _ => None,
        },
        _ => None,
    }
}

/// `a + b`: numbers, or a string with a string after it.
pub(crate) fn add(i: &mut Interpreter, a: Arguments) -> Outcome {
    let (x, y) = (deref(&arg(&a, 0)), deref(&arg(&a, 1)));
    if is_text(&x) {
        let mut s = text(&x).unwrap_or_default();
        s.push_str(&text(&y).unwrap_or_default());
        return Ok(string(s));
    }
    if let Value::Object(_) = &x {
        let f = i.member(&x, "add")?;
        return i.call(&f, Arguments::new(vec![y]));
    }
    i.binary(uast_semantic::BinaryOp::Add, &x, &y)
}

/// `a += b`: a `String` grows in place.
pub(crate) fn add_assign(i: &mut Interpreter, a: Arguments) -> Outcome {
    let x = deref(&arg(&a, 0));
    if let Some(s) = x.opaque::<RustString>() {
        s.0.borrow_mut()
            .push_str(&text(&arg(&a, 1)).unwrap_or_default());
        return Ok(x);
    }
    if let Value::Object(_) = &x
        && let Ok(f) = i.member(&x, "add_assign")
    {
        i.call(&f, Arguments::new(vec![arg(&a, 1)]))?;
        return Ok(x);
    }
    add(i, a)
}

/// `a / b`: an integer quotient rounds toward zero.
pub(crate) fn divide(i: &mut Interpreter, a: Arguments) -> Outcome {
    let (x, y) = (deref(&arg(&a, 0)), deref(&arg(&a, 1)));
    match (&x, &y) {
        (Value::Int(p), Value::Int(q)) => {
            if *q == 0 {
                return Err(panic("attempt to divide by zero"));
            }
            Ok(Value::Int(p / q))
        }
        (Value::Object(_), _) => {
            let f = i.member(&x, "div")?;
            i.call(&f, Arguments::new(vec![y]))
        }
        _ => i.binary(uast_semantic::BinaryOp::Divide, &x, &y),
    }
}

pub(crate) fn bits(i: &mut Interpreter, op: &str, a: Arguments) -> Outcome {
    let (x, y) = (deref(&arg(&a, 0)), deref(&arg(&a, 1)));
    Ok(match (&x, &y) {
        (Value::Bool(p), Value::Bool(q)) => Value::Bool(match op {
            "&" => *p & *q,
            "|" => *p | *q,
            _ => *p ^ *q,
        }),
        (Value::Int(p), Value::Int(q)) => Value::Int(match op {
            "&" => p & q,
            "|" => p | q,
            _ => p ^ q,
        }),
        (Value::Object(_), _) => {
            let name = match op {
                "&" => "bitand",
                "|" => "bitor",
                _ => "bitxor",
            };
            let f = i.member(&x, name)?;
            i.call(&f, Arguments::new(vec![y]))?
        }
        _ if crate::library::collections::is_set(&x) => {
            crate::library::collections::set_operator(i, op, &x, &y)?
        }
        _ => {
            return Err(wrong(
                i,
                format!("{op} of a {} and a {}", x.kind_name(), y.kind_name()),
            ));
        }
    })
}

/// `!value`: `bool`'s not, an integer's bits flipped.
pub(crate) fn not(i: &mut Interpreter, a: Arguments) -> Outcome {
    let v = deref(&arg(&a, 0));
    Ok(match &v {
        Value::Bool(b) => Value::Bool(!b),
        Value::Int(n) => Value::Int(!n),
        Value::Object(_) => {
            let f = i.member(&v, "not")?;
            i.call(&f, Arguments::default())?
        }
        other => return Err(wrong(i, format!("! of a {}", other.kind_name()))),
    })
}

/// The constants and functions of the type `name` (`u32::MAX`,
/// `u8::from_str_radix`, `f64::INFINITY`), for a path through it.
pub(crate) fn type_namespace(name: &str) -> Option<Value> {
    let mut m = Map::new();
    if let Some((bits, signed)) = int_type(name) {
        let (low, high) = bounds(bits, signed);
        m.insert_str("MAX", Value::Int(high));
        m.insert_str("MIN", Value::Int(low));
        m.insert_str("BITS", Value::Int(bits as i128));
        let ty = name.to_string();
        m.insert_str(
            "from_str_radix",
            Native::value("from_str_radix", move |i, a| {
                let s = text(&arg(&a, 0)).unwrap_or_default();
                let radix = int_of(&arg(&a, 1)).unwrap_or(10) as u32;
                let (low, high) = bounds(bits, signed);
                let _ = &ty;
                Ok(match i128::from_str_radix(&s, radix) {
                    Ok(n) if n >= low && n <= high => ok(i, Value::Int(n)),
                    _ => {
                        let e = string("invalid digit found in string");
                        err(i, e)
                    }
                })
            }),
        );
        for f in ["from", "try_from", "new"] {
            m.insert_str(
                f,
                Native::value(f, move |i, a| {
                    let v = int_of(&arg(&a, 0)).unwrap_or(0);
                    let (low, high) = bounds(bits, signed);
                    Ok(if f == "try_from" {
                        if v >= low && v <= high {
                            ok(i, Value::Int(v))
                        } else {
                            let e = string("out of range integral type conversion attempted");
                            err(i, e)
                        }
                    } else {
                        Value::Int(v)
                    })
                }),
            );
        }
        for f in ["to_le_bytes", "to_be_bytes", "to_ne_bytes"] {
            m.insert_str(
                f,
                Native::value(f, move |_, a| {
                    let v = int_of(&arg(&a, 0)).unwrap_or(0);
                    let mut b = v.to_le_bytes()[..(bits as usize / 8)].to_vec();
                    if f == "to_be_bytes" {
                        b.reverse();
                    }
                    Ok(byte_list(&b))
                }),
            );
        }
        for f in ["from_le_bytes", "from_be_bytes", "from_ne_bytes"] {
            m.insert_str(
                f,
                Native::value(f, move |_, a| {
                    let mut b = bytes_of(&arg(&a, 0)).unwrap_or_default();
                    if f == "from_be_bytes" {
                        b.reverse();
                    }
                    let mut n: i128 = 0;
                    for (at, byte) in b.iter().enumerate() {
                        n |= (*byte as i128) << (8 * at);
                    }
                    Ok(Value::Int(wrap(n, bits, signed)))
                }),
            );
        }
        add_shared(&mut m, name);
        return Some(Value::map(m));
    }
    match name {
        "f64" | "f32" => {
            m.insert_str("INFINITY", Value::Float(f64::INFINITY));
            m.insert_str("NEG_INFINITY", Value::Float(f64::NEG_INFINITY));
            m.insert_str("NAN", Value::Float(f64::NAN));
            m.insert_str(
                "MAX",
                Value::Float(if name == "f64" {
                    f64::MAX
                } else {
                    f32::MAX as f64
                }),
            );
            m.insert_str(
                "MIN",
                Value::Float(if name == "f64" {
                    f64::MIN
                } else {
                    f32::MIN as f64
                }),
            );
            m.insert_str(
                "EPSILON",
                Value::Float(if name == "f64" {
                    f64::EPSILON
                } else {
                    f32::EPSILON as f64
                }),
            );
            m.insert_str(
                "from",
                Native::value("from", |_, a| {
                    Ok(Value::Float(float_of(&arg(&a, 0)).unwrap_or(0.0)))
                }),
            );
        }
        "char" => {
            m.insert_str(
                "from_u32",
                Native::value("from_u32", |i, a| {
                    let c = char::from_u32(int_of(&arg(&a, 0)).unwrap_or(0) as u32);
                    Ok(option(i, c.map(|c| Value::str(c.to_string()))))
                }),
            );
            m.insert_str(
                "from_digit",
                Native::value("from_digit", |i, a| {
                    let c = char::from_digit(
                        int_of(&arg(&a, 0)).unwrap_or(0) as u32,
                        int_of(&arg(&a, 1)).unwrap_or(10) as u32,
                    );
                    Ok(option(i, c.map(|c| Value::str(c.to_string()))))
                }),
            );
            m.insert_str(
                "from",
                Native::value("from", |_, a| {
                    let v = deref(&arg(&a, 0));
                    Ok(match int_of(&v) {
                        Some(n) => {
                            Value::str(char::from_u32(n as u32).unwrap_or('\u{fffd}').to_string())
                        }
                        None => v,
                    })
                }),
            );
            m.insert_str("MAX", Value::str(char::MAX.to_string()));
        }
        "bool" => {}
        _ => return None,
    }
    add_shared(&mut m, name);
    Some(Value::map(m))
}

/// What every standard type's namespace has: its methods called by path
/// (`u32::max(a, b)`, `str::len(s)`), and `default`.
fn add_shared(m: &mut Map, name: &str) {
    let ty = name.to_string();
    m.insert_str(
        "default",
        Native::value("default", move |i, _| default_of(i, &ty)),
    );
    // `FromStr::from_str` by the type's path: what `str::parse` gives for
    // the type.
    let ty = name.to_string();
    m.insert_str(
        "from_str",
        Native::value("from_str", move |i, a| {
            let s = text(&arg(&a, 0)).unwrap_or_default();
            parse(i, &s, Some(&ty), None)
        }),
    );
}

/// Calls method `name` of a number or `bool`.
pub(crate) fn method(i: &mut Interpreter, receiver: &Value, name: &str, a: Arguments) -> Outcome {
    let v = deref(receiver);
    if let Value::Float(f) = v {
        return float_method(i, f, name, &a);
    }
    if let Value::Bool(b) = v {
        return Ok(match name {
            "then" => {
                if b {
                    let r = i.call(&arg(&a, 0), Arguments::default())?;
                    some(i, r)
                } else {
                    nothing(i)
                }
            }
            "then_some" => {
                if b {
                    some(i, arg(&a, 0))
                } else {
                    nothing(i)
                }
            }
            "to_string" => string(b.to_string()),
            "clone" | "to_owned" => v,
            "cmp" | "partial_cmp" | "max" | "min" | "eq" | "ne" => return shared(i, &v, name, &a),
            _ => return Err(wrong(i, format!("a bool has no method {name}"))),
        });
    }
    let Value::Int(n) = v else {
        return Err(wrong(i, format!("{name} of a {}", v.kind_name())));
    };
    let m = int_of(&arg(&a, 0)).unwrap_or(0);
    let checked = |r: Option<i128>| r;
    Ok(match name {
        "checked_add" => option_int(i, checked(n.checked_add(m))),
        "checked_sub" => option_int(i, n.checked_sub(m).filter(|r| *r >= 0 || n < 0 || m < 0)),
        "checked_mul" => option_int(i, n.checked_mul(m)),
        "checked_div" => option_int(i, if m == 0 { None } else { Some(n / m) }),
        "checked_rem" => option_int(i, if m == 0 { None } else { Some(n % m) }),
        "checked_pow" => option_int(i, n.checked_pow(m as u32)),
        "checked_shl" => option_int(i, n.checked_shl(m as u32)),
        "checked_neg" => option_int(i, n.checked_neg()),
        "saturating_sub" => Value::Int(if n - m < 0 && n >= 0 && m >= 0 {
            0
        } else {
            n - m
        }),
        "saturating_add" | "wrapping_add" | "overflowing_add" => Value::Int(n + m),
        "wrapping_sub" => Value::Int(n - m),
        "saturating_mul" | "wrapping_mul" => Value::Int(n * m),
        "pow" => Value::Int(n.pow(m as u32)),
        "abs" => Value::Int(n.abs()),
        "unsigned_abs" => Value::Int(n.abs()),
        "signum" => Value::Int(n.signum()),
        "is_positive" => Value::Bool(n > 0),
        "is_negative" => Value::Bool(n < 0),
        "rem_euclid" => Value::Int(n.rem_euclid(m)),
        "div_euclid" => Value::Int(n.div_euclid(m)),
        "div_ceil" => Value::Int((n + m - 1) / m),
        "count_ones" => Value::Int(n.count_ones() as i128),
        "count_zeros" => Value::Int(64 - (n as i64).count_ones() as i128),
        "leading_zeros" => Value::Int(if n < 0 {
            0
        } else {
            (n as u64).leading_zeros() as i128
        }),
        "trailing_zeros" => Value::Int(if n == 0 {
            64
        } else {
            n.trailing_zeros() as i128
        }),
        "is_power_of_two" => Value::Bool(n > 0 && n & (n - 1) == 0),
        "next_power_of_two" => Value::Int(if n <= 1 {
            1
        } else {
            1i128 << (128 - (n - 1).leading_zeros())
        }),
        "isqrt" => Value::Int((n as f64).sqrt() as i128),
        "ilog2" => Value::Int(127 - n.leading_zeros() as i128),
        "ilog10" => Value::Int((n as f64).log10().floor() as i128),
        "to_string" => string(n.to_string()),
        "clone" | "to_owned" | "into" | "try_into" | "from" => {
            if name == "try_into" {
                ok(i, v)
            } else if wanted(&a).is_some_and(|w| w.contains("f64") || w.contains("f32")) {
                Value::Float(n as f64)
            } else {
                v
            }
        }
        "to_le_bytes" | "to_be_bytes" | "to_ne_bytes" => {
            let mut b = n.to_le_bytes()[..8].to_vec();
            if name == "to_be_bytes" {
                b.reverse();
            }
            byte_list(&b)
        }
        "is_ascii_digit"
        | "is_ascii_alphabetic"
        | "is_ascii_alphanumeric"
        | "is_ascii_whitespace"
        | "is_ascii_uppercase"
        | "is_ascii_lowercase"
        | "is_ascii_hexdigit"
        | "is_ascii_punctuation"
        | "is_ascii"
        | "to_ascii_lowercase"
        | "to_ascii_uppercase"
        | "is_ascii_graphic"
        | "is_ascii_control" => {
            let b = n as u8;
            match name {
                "is_ascii_digit" => Value::Bool(b.is_ascii_digit()),
                "is_ascii_alphabetic" => Value::Bool(b.is_ascii_alphabetic()),
                "is_ascii_alphanumeric" => Value::Bool(b.is_ascii_alphanumeric()),
                "is_ascii_whitespace" => Value::Bool(b.is_ascii_whitespace()),
                "is_ascii_uppercase" => Value::Bool(b.is_ascii_uppercase()),
                "is_ascii_lowercase" => Value::Bool(b.is_ascii_lowercase()),
                "is_ascii_hexdigit" => Value::Bool(b.is_ascii_hexdigit()),
                "is_ascii_punctuation" => Value::Bool(b.is_ascii_punctuation()),
                "is_ascii_graphic" => Value::Bool(b.is_ascii_graphic()),
                "is_ascii_control" => Value::Bool(b.is_ascii_control()),
                "is_ascii" => Value::Bool(b.is_ascii()),
                "to_ascii_lowercase" => Value::Int(b.to_ascii_lowercase() as i128),
                _ => Value::Int(b.to_ascii_uppercase() as i128),
            }
        }
        _ => return shared(i, &v, name, &a),
    })
}

fn option_int(i: &mut Interpreter, n: Option<i128>) -> Value {
    option(i, n.map(Value::Int))
}

/// Methods every comparable value has.
pub(crate) fn shared(i: &mut Interpreter, v: &Value, name: &str, a: &Arguments) -> Outcome {
    use crate::library::compare::{compare, equal, ordering_value};
    let other = arg(a, 0);
    Ok(match name {
        "cmp" => {
            let o = compare(i, v, &other)?;
            ordering_value(i, o)
        }
        "partial_cmp" => {
            let o = compare(i, v, &other)?;
            let o = ordering_value(i, o);
            some(i, o)
        }
        "max" => {
            if compare(i, &other, v)?.is_ge() {
                other
            } else {
                v.clone()
            }
        }
        "min" => {
            if compare(i, &other, v)?.is_lt() {
                other
            } else {
                v.clone()
            }
        }
        "clamp" => {
            let (low, high) = (arg(a, 0), arg(a, 1));
            if compare(i, v, &low)?.is_lt() {
                low
            } else if compare(i, v, &high)?.is_gt() {
                high
            } else {
                v.clone()
            }
        }
        "eq" => Value::Bool(equal(i, v, &other)?),
        "ne" => Value::Bool(!equal(i, v, &other)?),
        "lt" => Value::Bool(compare(i, v, &other)?.is_lt()),
        "le" => Value::Bool(compare(i, v, &other)?.is_le()),
        "gt" => Value::Bool(compare(i, v, &other)?.is_gt()),
        "ge" => Value::Bool(compare(i, v, &other)?.is_ge()),
        "hash" => Value::None,
        _ => {
            return Err(wrong(
                i,
                format!("a {} has no method {name}", v.kind_name()),
            ));
        }
    })
}

fn float_method(i: &mut Interpreter, f: f64, name: &str, a: &Arguments) -> Outcome {
    let g = float_of(&arg(a, 0)).unwrap_or(0.0);
    Ok(Value::Float(match name {
        "abs" => f.abs(),
        "sqrt" => f.sqrt(),
        "floor" => f.floor(),
        "ceil" => f.ceil(),
        "round" => f.round(),
        "trunc" => f.trunc(),
        "fract" => f.fract(),
        "powi" => f.powi(g as i32),
        "powf" => f.powf(g),
        "ln" => f.ln(),
        "log10" => f.log10(),
        "log2" => f.log2(),
        "exp" => f.exp(),
        "sin" => f.sin(),
        "cos" => f.cos(),
        "tan" => f.tan(),
        "max" => f.max(g),
        "min" => f.min(g),
        "is_nan" => return Ok(Value::Bool(f.is_nan())),
        "is_finite" => return Ok(Value::Bool(f.is_finite())),
        "is_infinite" => return Ok(Value::Bool(f.is_infinite())),
        "is_sign_negative" => return Ok(Value::Bool(f.is_sign_negative())),
        "to_string" => return Ok(string(f.to_string())),
        "to_bits" => return Ok(Value::Int(f.to_bits() as i128)),
        "clone" | "to_owned" | "into" => f,
        _ => return shared(i, &Value::Float(f), name, a),
    }))
}

#[allow(dead_code)]
fn unused(_: Exception) {}
