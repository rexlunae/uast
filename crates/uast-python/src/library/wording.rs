//! Python's words for the evaluator's faults, as CPython 3.13 has them.

use crate::library::builtins::is_builtin_type;
use crate::library::exceptions::Exceptions;
use crate::library::format::quote;
use crate::library::members::qualified;
use crate::library::python_host::PythonHost;
use uast_eval::{Access, BinaryOp, Fault, Interpreter, Key, Set, UnaryOp, Value, ValueType};

/// The exception Python raises for `fault` and what it says, or `None` for
/// a fault Python has no words of its own for. A `NameError`, an
/// `AttributeError` and a `ModuleNotFoundError` know the name they are
/// about, and an `AttributeError` the object.
pub(crate) fn raised(i: &mut Interpreter, fault: &Fault) -> Option<(Value, String)> {
    let message = worded(i, fault)?;
    let class = i
        .host_as::<PythonHost>()?
        .exceptions
        .of(fault.kind())
        .clone();
    let value = Exceptions::make(&class, vec![Value::str(&message)]);
    if let Value::Object(object) = &value {
        let mut fields = object.fields.borrow_mut();
        match fault {
            Fault::Name { name } | Fault::UnboundFree { name } | Fault::Module { name } => {
                fields.insert_str("name", Value::str(name));
            }
            Fault::Member { of, name } => {
                fields.insert_str("name", Value::str(name));
                fields.insert_str("obj", of.clone());
            }
            _ => {}
        }
    }
    Some((value, message))
}

/// What CPython says of `fault`.
fn worded(i: &mut Interpreter, fault: &Fault) -> Option<String> {
    Some(match fault {
        Fault::Position { of, access, .. } => match (of, access) {
            (Value::List(_), Access::Read) => "list index out of range",
            (Value::List(_), Access::Set | Access::Remove) => "list assignment index out of range",
            (Value::Tuple(_), _) => "tuple index out of range",
            (Value::Str(_), _) => "string index out of range",
            (Value::Bytes(_), _) => "index out of range",
            _ => return None,
        }
        .to_string(),
        Fault::NoPosition { of, index } => {
            let index = type_name(i, index);
            match of {
                Value::List(_) => format!("list indices must be integers or slices, not {index}"),
                Value::Tuple(_) => {
                    format!("tuple indices must be integers or slices, not {index}")
                }
                Value::Str(_) => format!("string indices must be integers, not '{index}'"),
                Value::Bytes(_) => format!("byte indices must be integers or slices, not {index}"),
                _ => return None,
            }
        }
        Fault::NoElements {
            of: Value::Class(class),
            access: Access::Read,
        } => format!("type '{}' is not subscriptable", class.name),
        Fault::NoElements { of, access } => {
            let kind = type_name(i, of);
            match access {
                Access::Read => format!("'{kind}' object is not subscriptable"),
                Access::Set => format!("'{kind}' object does not support item assignment"),
                // CPython's two wordings: one for what is a sequence, or
                // a set, and one for what is not.
                Access::Remove if sequence(of) => {
                    format!("'{kind}' object doesn't support item deletion")
                }
                Access::Remove => format!("'{kind}' object does not support item deletion"),
            }
        }
        Fault::NoSlice { of } => format!("'{}' object is not subscriptable", type_name(i, of)),
        Fault::NoKey { key } => format!("unhashable type: '{}'", type_name(i, unhashable(key))),
        Fault::Name { name } => format!("name '{name}' is not defined"),
        Fault::Unbound { name } => {
            format!("cannot access local variable '{name}' where it is not associated with a value")
        }
        Fault::UnboundFree { name } => format!(
            "cannot access free variable '{name}' where it is not associated with a value in \
             enclosing scope"
        ),
        Fault::Member { of, name } => no_attribute(i, of, name),
        // A named tuple's field is a property of its type that refuses.
        Fault::NoMembers { of, name }
            if crate::library::named_tuple_types::is_field(i, of, name) =>
        {
            "can't set attribute".to_string()
        }
        Fault::NoMembers { of, name } => format!(
            "'{}' object has no attribute '{name}' and no __dict__ for setting new attributes",
            type_name(i, of)
        ),
        Fault::Accessor { of, name, access } => {
            let way = match access {
                Access::Read => "getter",
                Access::Set => "setter",
                Access::Remove => "deleter",
            };
            format!(
                "property '{name}' of '{}' object has no {way}",
                type_name(i, of)
            )
        }
        Fault::Call { callee } => format!("'{}' object is not callable", type_name(i, callee)),
        Fault::Iterate { value } => format!("'{}' object is not iterable", type_name(i, value)),
        Fault::Next { value } => format!("'{}' object is not an iterator", type_name(i, value)),
        Fault::Uneven { place, longer } => {
            let how = if *longer { "longer" } else { "shorter" };
            let before = match place {
                1 => " 1".to_string(),
                _ => format!("s 1-{place}"),
            };
            format!(
                "zip() argument {} is {how} than argument{before}",
                place + 1
            )
        }
        Fault::Binary { op, left, right } => binary(i, *op, left, right)?,
        Fault::Within { element, container } => {
            let element = type_name(i, element);
            match container {
                Value::Bytes(_) => format!("a bytes-like object is required, not '{element}'"),
                _ => format!("'in <string>' requires string as left operand, not {element}"),
            }
        }
        Fault::Unary { op, operand } => {
            let sign = match op {
                UnaryOp::Negate => "-",
                UnaryOp::BitNot => "~",
                UnaryOp::Not => return None,
            };
            format!(
                "bad operand type for unary {sign}: '{}'",
                type_name(i, operand)
            )
        }
        Fault::Zero { op, float } => match (op, float) {
            (BinaryOp::Divide, false) => "division by zero",
            (BinaryOp::FloorDivide, false) => "integer division or modulo by zero",
            (_, false) => "integer modulo by zero",
            (BinaryOp::Divide, true) => "float division by zero",
            (BinaryOp::FloorDivide, true) => "float floor division by zero",
            (_, true) => "float modulo by zero",
        }
        .to_string(),
        Fault::ZeroPower => "0.0 cannot be raised to a negative power".to_string(),
        Fault::Convert { value, to } => match (value, to) {
            (Value::Str(text), ValueType::Integer | ValueType::Fixed { .. }) => {
                format!("invalid literal for int() with base 10: {}", quote(text))
            }
            (Value::Str(text), ValueType::Float) => {
                format!("could not convert string to float: {}", quote(text))
            }
            (other, ValueType::Integer | ValueType::Fixed { .. }) => format!(
                "int() argument must be a string, a bytes-like object or a real number, not '{}'",
                type_name(i, other)
            ),
            (other, ValueType::Float) => format!(
                "float() argument must be a string or a real number, not '{}'",
                type_name(i, other)
            ),
            _ => return None,
        },
        Fault::Missing {
            function,
            parameters,
            named,
        } => format!(
            "{}() missing {} required {} argument{}: {}",
            qualified(function),
            parameters.len(),
            if *named { "keyword-only" } else { "positional" },
            plural(parameters.len()),
            listed(parameters),
        ),
        Fault::Excess {
            function,
            least,
            most,
            given,
            named,
        } => {
            let takes = match least < most {
                true => format!("from {least} to {most}"),
                false => most.to_string(),
            };
            let several = least < most || *most != 1;
            let beside = match named {
                0 => String::new(),
                named => format!(
                    " positional argument{} (and {named} keyword-only argument{})",
                    plural(*given),
                    plural(*named),
                ),
            };
            format!(
                "{}() takes {takes} positional argument{} but {given}{beside} {} given",
                qualified(function),
                if several { "s" } else { "" },
                if *given == 1 && *named == 0 {
                    "was"
                } else {
                    "were"
                },
            )
        }
        Fault::Unexpected { function, keyword } => format!(
            "{}() got an unexpected keyword argument '{keyword}'",
            qualified(function)
        ),
        Fault::Repeated {
            function,
            parameter,
            named,
        } => format!(
            "{}() got multiple values for {}argument '{parameter}'",
            qualified(function),
            if *named { "keyword " } else { "" },
        ),
        Fault::NoArguments { class } => format!("{}() takes no arguments", class.name),
        Fault::NotWhole { method, given } => {
            format!("{method} returned non-int (type {})", type_name(i, given))
        }
        Fault::SliceBound { .. } => {
            "slice indices must be integers or None or have an __index__ method".to_string()
        }
        Fault::Module { name } => format!("No module named {}", quote(name)),
    })
}

/// Whether CPython takes `value` for a sequence: text, bytes, a list, a
/// tuple, a set, and an object of a class the program made, which has
/// every way to be one.
fn sequence(value: &Value) -> bool {
    match value {
        Value::Str(_) | Value::Bytes(_) | Value::List(_) | Value::Tuple(_) | Value::Object(_) => {
            true
        }
        Value::Opaque(opaque) => opaque.downcast_ref::<Set>().is_some(),
        _ => false,
    }
}

/// The part of `key` that cannot be hashed: a tuple is hashed element by
/// element, and CPython names the first that cannot be.
pub(crate) fn unhashable(key: &Value) -> &Value {
    match key {
        Value::Tuple(elements) => elements
            .iter()
            .find(|element| Key::of(element).is_none())
            .map_or(key, unhashable),
        _ => key,
    }
}

/// `"s"` for a count that is not one.
fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// Names as CPython lists the parameters a call left out: `'a'`,
/// `'a' and 'b'`, `'a', 'b', and 'c'`.
fn listed(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| quote(name)).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [most @ .., last] => format!("{}, and {last}", most.join(", ")),
    }
}

/// The name of the type of `value`, as an error names it.
fn type_name(i: &mut Interpreter, value: &Value) -> String {
    match value {
        Value::Object(object) => crate::library::type_name::of_class(&object.class),
        other => crate::library::sys_module::class_name(i, other),
    }
}

/// What CPython says of a value with no attribute `name`: a class and a
/// module are named themselves (a module by its `__name__` when that is a
/// string), and anything else by its type.
fn no_attribute(i: &mut Interpreter, of: &Value, name: &str) -> String {
    if let Value::Object(object) = of
        && crate::library::builtins::is_module_object(i, of)
    {
        let named = object.fields.borrow().get_str("__name__");
        return match named.map(|named| i.host().unwrap(&named).unwrap_or(named)) {
            Some(Value::Str(module)) => format!("module '{module}' has no attribute '{name}'"),
            _ => format!("module has no attribute '{name}'"),
        };
    }
    match of {
        Value::Class(class) => {
            format!("type object '{}' has no attribute '{name}'", class.name)
        }
        Value::Native(native) if is_builtin_type(native) => {
            format!("type object '{}' has no attribute '{name}'", native.name)
        }
        // A method has what its function has.
        Value::Method(method) => no_attribute(i, &method.function, name),
        other => format!("'{}' object has no attribute '{name}'", type_name(i, other)),
    }
}

/// What CPython says of `left op right` for operands the operator means
/// nothing for.
fn binary(i: &mut Interpreter, op: BinaryOp, left: &Value, right: &Value) -> Option<String> {
    use BinaryOp as B;
    let sequence = |v: &Value| {
        matches!(
            v,
            Value::Str(_) | Value::Bytes(_) | Value::List(_) | Value::Tuple(_)
        )
    };
    let (l, r) = (type_name(i, left), type_name(i, right));
    let joined = match (op, left) {
        (B::Add, Value::Str(_)) => Some("str"),
        (B::Add, Value::List(_)) => Some("list"),
        (B::Add, Value::Tuple(_)) => Some("tuple"),
        _ => None,
    };
    if let Some(kind) = joined {
        return Some(format!(
            "can only concatenate {kind} (not \"{r}\") to {kind}"
        ));
    }
    let sign = match op {
        B::Add if matches!(left, Value::Bytes(_)) => {
            return Some(format!("can't concat {r} to bytes"));
        }
        B::Multiply if sequence(left) => {
            return Some(format!("can't multiply sequence by non-int of type '{r}'"));
        }
        B::Multiply if sequence(right) => {
            return Some(format!("can't multiply sequence by non-int of type '{l}'"));
        }
        B::In | B::NotIn => return Some(format!("argument of type '{r}' is not iterable")),
        B::Less | B::LessEqual | B::Greater | B::GreaterEqual => {
            let sign = match op {
                B::Less => "<",
                B::LessEqual => "<=",
                B::Greater => ">",
                _ => ">=",
            };
            return Some(format!(
                "'{sign}' not supported between instances of '{l}' and '{r}'"
            ));
        }
        B::Add => "+",
        B::Subtract => "-",
        B::Multiply => "*",
        B::Divide => "/",
        B::FloorDivide => "//",
        B::Modulo | B::Remainder => "%",
        B::Power => "** or pow()",
        B::BitAnd => "&",
        B::BitOr => "|",
        B::BitXor => "^",
        B::ShiftLeft => "<<",
        B::ShiftRight => ">>",
        _ => return None,
    };
    Some(format!(
        "unsupported operand type(s) for {sign}: '{l}' and '{r}'"
    ))
}
