//! The `argparse` module.

use crate::library::action::Action;
use crate::library::argument_spec::ArgumentSpec;
use crate::library::builtins::raise;
use crate::library::exception_class::ExceptionClass;
use crate::library::exceptions::Exceptions;
use crate::library::format::py_str;
use crate::library::helpers::{Outcome, arg, fail, method, native, opt, text};
use crate::library::modules::module_of;
use crate::library::nargs::Nargs;
use crate::library::py_arg_parser::PyArgParser;
use crate::library::py_subparsers::PySubparsers;
use crate::library::python_host::PythonHost;
use crate::library::written::Written;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Map, Value, equal};

const SUPPRESS: &str = "==SUPPRESS==";

pub(crate) fn module(exceptions: &Exceptions) -> Map {
    let type_error = Rc::new(Class {
        name: "ArgumentTypeError".into(),
        bases: vec![
            exceptions
                .class(crate::library::exception_class::ExceptionClass::Exception)
                .clone(),
        ],
        members: RefCell::new(Map::new()),
        constructor: "__init__".into(),
        resolution: Default::default(),
    });
    let mut entries: Vec<(&str, Value)> = vec![
        ("ArgumentParser", native("ArgumentParser", parser)),
        (
            "Namespace",
            native("Namespace", |_, a| {
                let mut m = Map::new();
                for (k, v) in a.keywords {
                    m.insert_str(&k, v);
                }
                Ok(Value::map(m))
            }),
        ),
        ("ArgumentTypeError", Value::Class(type_error.clone())),
        ("FileType", file_type(type_error.clone())),
        ("ArgumentError", Value::Class(type_error)),
        ("SUPPRESS", Value::str(SUPPRESS)),
        ("REMAINDER", Value::str("...")),
        ("OPTIONAL", Value::str("?")),
        ("ZERO_OR_MORE", Value::str("*")),
        ("ONE_OR_MORE", Value::str("+")),
    ];
    // Formatters only change how help is laid out.
    for name in [
        "HelpFormatter",
        "RawDescriptionHelpFormatter",
        "RawTextHelpFormatter",
        "ArgumentDefaultsHelpFormatter",
        "MetavarTypeHelpFormatter",
    ] {
        entries.push((name, Value::str(name)));
    }
    module_of("argparse", entries)
}

/// `FileType(mode='r', bufsize=-1, encoding=None, errors=None)`: an
/// argument type that opens the file it names, `-` being standard input
/// (or output, for a mode that writes).
fn file_type(type_error: Rc<Class>) -> Value {
    native("FileType", move |_, a| {
        // The mode is kept as given, `None` included, and checked when a
        // file is opened, as CPython does.
        let mode = match a.get(0, "mode") {
            Some(m) => m.clone(),
            None => Value::str("r"),
        };
        let mut options = vec![("buffering", opt(&a, 1, "bufsize"))];
        options.push(("encoding", opt(&a, 2, "encoding")));
        options.push(("errors", opt(&a, 3, "errors")));
        let type_error = type_error.clone();
        Ok(native("FileType", move |i, a| {
            let given = crate::library::helpers::arg(i, &a, 0, "string")?;
            // A mode of a class deriving from str is its string.
            let mode_text = match &mode {
                Value::Str(s) => Some(s.clone()),
                Value::Object(_) => crate::library::helpers::text(i, &mode).ok(),
                _ => None,
            };
            if matches!(&given, Value::Str(s) if &**s == "-") {
                let Some(text) = &mode_text else {
                    let kind = mode_kind(i, &mode);
                    let message = format!("argument of type '{kind}' is not iterable");
                    return Err(raise(
                        i,
                        ExceptionClass::TypeError,
                        vec![Value::str(&message)],
                    ));
                };
                // As CPython: reading takes standard input, any writing
                // mode standard output, and a binary mode their buffers;
                // each asked of the mode with `in`, so that a str subclass
                // has its say through `__contains__`.
                let stream = if has(i, &mode, "r")? {
                    "stdin"
                } else if has(i, &mode, "w")? || has(i, &mode, "a")? || has(i, &mode, "x")? {
                    "stdout"
                } else {
                    let message = format!(
                        "argument \"-\" with mode {}",
                        crate::library::format::quote(text)
                    );
                    return Err(raise(
                        i,
                        ExceptionClass::ValueError,
                        vec![Value::str(&message)],
                    ));
                };
                let sys = i.import("sys")?;
                let stream = i.member(&sys, stream)?;
                return if has(i, &mode, "b")? {
                    i.member(&stream, "buffer")
                } else {
                    Ok(stream)
                };
            }
            let Some(mode_text) = mode_text else {
                let kind = match mode {
                    Value::None => "None".to_string(),
                    _ => mode_kind(i, &mode),
                };
                let message = format!("open() argument 'mode' must be str, not {kind}");
                return Err(raise(
                    i,
                    ExceptionClass::TypeError,
                    vec![Value::str(&message)],
                ));
            };
            let open = match i.host_as::<PythonHost>() {
                Some(host) => host.builtins.get_str("open"),
                None => None,
            };
            let open = open.ok_or_else(|| fail(i, ErrorKind::Runtime, "no open builtin"))?;
            // What was given goes to `open` as it is, so that a path-like
            // object opens the path it stands for.
            let mut call = Arguments::new(vec![given.clone(), Value::Str(mode_text)]);
            for (key, value) in &options {
                if let Some(value) = value {
                    call.keywords.push(((*key).into(), value.clone()));
                }
            }
            match i.call(&open, call) {
                Ok(file) => Ok(file),
                // Only a failure to open the file is the argument's fault;
                // a bad mode or encoding is raised as it is.
                Err(e) if is_os_error(i, &e) => {
                    let name = py_str(i, &given)?;
                    let reason = py_str(i, &e.value)?;
                    let message = format!("can't open '{name}': {reason}");
                    let mut raised = Exception::raised(Exceptions::make(
                        &type_error,
                        vec![Value::str(&message)],
                    ));
                    raised.message = message;
                    Err(raised)
                }
                Err(e) => Err(e),
            }
        }))
    })
}

/// Whether `letter` is `in` the mode, as Python's `in` says.
fn has(i: &mut Interpreter, mode: &Value, letter: &str) -> Result<bool, Exception> {
    let found = i.binary(uast_semantic::BinaryOp::In, &Value::str(letter), mode)?;
    i.truth(&found)
}

/// The name of `value`'s type, as an error names it.
fn mode_kind(i: &mut Interpreter, value: &Value) -> String {
    let kind = crate::library::builtins::type_of(i, value);
    match i.member(&kind, "__name__") {
        Ok(Value::Str(name)) => name.to_string(),
        _ => value.kind_name().to_string(),
    }
}

/// Whether `e` is an `OSError`, or one deriving from it.
fn is_os_error(i: &mut Interpreter, e: &Exception) -> bool {
    match (&e.value, i.host().global(ExceptionClass::OSError.name())) {
        (Value::Object(o), Some(Value::Class(c))) => o.class.derives(&c),
        _ => false,
    }
}

fn optional_text(i: &mut Interpreter, v: Option<Value>) -> Result<Option<String>, Exception> {
    match v {
        Some(v) => Ok(Some(py_str(i, &v)?)),
        None => Ok(None),
    }
}

/// `sys.argv` as it is now: a script may set it before parsing, as
/// CPython's argparse reads it at each call.
fn sys_argv(i: &mut Interpreter) -> Result<Vec<String>, uast_eval::Exception> {
    let sys = i.import("sys")?;
    let argv = i.member(&sys, "argv")?;
    let mut out = vec![];
    for t in i.elements(&argv)? {
        out.push(py_str(i, &t)?);
    }
    Ok(out)
}

/// `ArgumentParser(prog=None, usage=None, description=None, ...)`.
fn parser(i: &mut Interpreter, a: Arguments) -> Outcome {
    let prog = match opt(&a, 0, "prog") {
        Some(p) => py_str(i, &p)?,
        None => {
            let script = sys_argv(i)?.into_iter().next().unwrap_or_default();
            script.rsplit('/').next().unwrap_or("").to_string()
        }
    };
    let description = optional_text(i, opt(&a, 2, "description"))?;
    let epilog = optional_text(i, opt(&a, 3, "epilog"))?;
    let add_help = a.keyword("add_help").is_none_or(Value::truthy);
    let p = PyArgParser {
        prog,
        description,
        epilog,
        arguments: RefCell::new(vec![]),
        defaults: RefCell::new(Map::new()),
        subparsers: RefCell::new(None),
        owner: RefCell::new(None),
    };
    if add_help {
        p.arguments.borrow_mut().push(ArgumentSpec {
            options: vec!["-h".into(), "--help".into()],
            dest: "help".into(),
            action: Action::Help,
            nargs: Nargs::Exactly(0),
            default: Value::str(SUPPRESS),
            constant: Value::None,
            convert: None,
            choices: None,
            required: false,
            help: Some("show this help message and exit".into()),
            metavar: None,
            version: None,
        });
    }
    Ok(Value::Opaque(Rc::new(p)))
}

/// The methods of a parser.
pub(crate) fn parser_member(value: &Value, name: &str) -> Option<Value> {
    if name == "prog" {
        return value.opaque::<PyArgParser>().map(|p| Value::str(&p.prog));
    }
    if name == "description" {
        return value
            .opaque::<PyArgParser>()
            .map(|p| p.description.as_deref().map_or(Value::None, Value::str));
    }
    let body: fn(&mut Interpreter, &Value, &PyArgParser, Arguments) -> Outcome = match name {
        "add_argument" => add_argument,
        "parse_args" => |i, _, p, a| parse(i, p, &a, false),
        "parse_known_args" => |i, _, p, a| parse(i, p, &a, true),
        "parse_intermixed_args" => |i, _, p, a| parse(i, p, &a, false),
        "set_defaults" => |_, _, p, a| {
            for (k, v) in a.keywords {
                p.defaults.borrow_mut().insert_str(&k, v);
            }
            Ok(Value::None)
        },
        "get_default" => |i, _, p, a| {
            let name = arg(i, &a, 0, "dest")?;
            let name = text(i, &name)?;
            if let Some(v) = p.defaults.borrow().get_str(&name) {
                return Ok(v);
            }
            Ok(p.arguments
                .borrow()
                .iter()
                .find(|s| *s.dest == *name)
                .map_or(Value::None, |s| s.default.clone()))
        },
        // Groups only arrange help; their arguments are the parser's.
        "add_argument_group" | "add_mutually_exclusive_group" => |_, r, _, _| Ok(r.clone()),
        "error" => |i, _, p, a| {
            let message = arg(i, &a, 0, "message")?;
            let message = py_str(i, &message)?;
            Err(error(i, p, &message))
        },
        "format_help" => |_, _, p, _| Ok(Value::str(help(p))),
        "format_usage" => |_, _, p, _| Ok(Value::str(format!("{}\n", usage(p)))),
        "print_help" => |i, _, p, _| {
            let shown = help(p);
            crate::library::builtins::write_standard(i, false, &shown)?;
            Ok(Value::None)
        },
        "print_usage" => |i, _, p, _| {
            let shown = format!("{}\n", usage(p));
            crate::library::builtins::write_standard(i, false, &shown)?;
            Ok(Value::None)
        },
        "add_subparsers" => add_subparsers,
        // `_call_for(owner, name, *args, **kwargs)`: the parser's method
        // `name`, called for `owner`, an object of a class deriving from
        // `ArgumentParser`, whose own methods report what the call says.
        "_call_for" => |i, r, p, a| {
            let owner = arg(i, &a, 0, "owner")?;
            let name = arg(i, &a, 1, "name")?;
            let name = text(i, &name)?;
            let Some(method) = parser_member(r, &name) else {
                return Err(fail(
                    i,
                    ErrorKind::Attribute,
                    format!("'ArgumentParser' object has no attribute '{name}'"),
                ));
            };
            let mut rest = Arguments::new(a.positional[2..].to_vec());
            rest.keywords = a.keywords.clone();
            let before = p.owner.replace(Some(owner));
            let called = i.call(&method, rest);
            *p.owner.borrow_mut() = before;
            called
        },
        _ => return None,
    };
    Some(method(name, value, move |i, r, a| {
        let Some(p) = r.opaque::<PyArgParser>() else {
            unreachable!()
        };
        body(i, r, p, a)
    }))
}

/// `add_subparsers(dest=None, required=False, ...)`: subcommands, each with
/// a parser of its own that parses what follows its name.
fn add_subparsers(i: &mut Interpreter, _: &Value, p: &PyArgParser, a: Arguments) -> Outcome {
    if p.subparsers.borrow().is_some() {
        // As CPython 3.13: an error in making the parser, not in parsing,
        // is raised as `ArgumentError` rather than reported and exited.
        let module = i.import("argparse")?;
        let class = i.member(&module, "ArgumentError")?;
        let Value::Class(class) = class else {
            return Err(error(i, p, "cannot have multiple subparser arguments"));
        };
        return Err(Exception::raised(
            crate::library::exceptions::Exceptions::make(
                &class,
                vec![Value::str("cannot have multiple subparser arguments")],
            ),
        ));
    }
    let dest = optional_text(
        i,
        a.keyword("dest")
            .cloned()
            .filter(|v| !matches!(v, Value::None)),
    )?
    .filter(|d| d != SUPPRESS);
    let prog = match a.keyword("prog") {
        Some(v) if !matches!(v, Value::None) => py_str(i, v)?,
        _ => {
            // The parent's prog and the positionals that come before.
            let mut prog = p.prog.clone();
            for spec in p.arguments.borrow().iter().filter(|s| s.options.is_empty()) {
                prog.push(' ');
                prog.push_str(&values(spec));
            }
            prog
        }
    };
    let subparsers = Rc::new(PySubparsers {
        dest: RefCell::new(dest),
        dest_none: Cell::new(matches!(a.keyword("dest"), Some(Value::None))),
        required: RefCell::new(a.keyword("required").cloned().unwrap_or(Value::Bool(false))),
        prog,
        help: optional_text(i, a.keyword("help").cloned())?,
        parsers: RefCell::new(vec![]),
    });
    *p.subparsers.borrow_mut() = Some(subparsers.clone());
    Ok(Value::Opaque(subparsers))
}

/// The methods of what `add_subparsers` gives.
pub(crate) fn subparsers_member(value: &Value, name: &str) -> Option<Value> {
    match name {
        "add_parser" => Some(method(name, value, |i, r, a| {
            let Some(s) = r.opaque::<PySubparsers>() else {
                unreachable!()
            };
            let command = arg(i, &a, 0, "name")?;
            let command = py_str(i, &command)?;
            let mut names = vec![command.clone()];
            if let Some(aliases) = a.keyword("aliases") {
                for alias in i.elements(aliases)? {
                    names.push(py_str(i, &alias)?);
                }
            }
            let help = optional_text(i, a.keyword("help").cloned())?;
            let mut keywords: Vec<(Rc<str>, Value)> = a
                .keywords
                .into_iter()
                .filter(|(k, _)| &**k != "aliases" && &**k != "help")
                .collect();
            if !keywords.iter().any(|(k, _)| &**k == "prog") {
                keywords.push(("prog".into(), Value::str(format!("{} {command}", s.prog))));
            }
            let mut arguments = Arguments::new(vec![]);
            arguments.keywords = keywords;
            let made = parser(i, arguments)?;
            s.parsers.borrow_mut().push((names, help, made.clone()));
            Ok(made)
        })),
        "required" => value
            .opaque::<PySubparsers>()
            .map(|s| s.required.borrow().clone()),
        "dest" => value
            .opaque::<PySubparsers>()
            .map(|s| match &*s.dest.borrow() {
                _ if s.dest_none.get() => Value::None,
                Some(dest) => Value::str(dest),
                None => Value::str(SUPPRESS),
            }),
        _ => None,
    }
}

fn add_argument(i: &mut Interpreter, _: &Value, p: &PyArgParser, a: Arguments) -> Outcome {
    let mut names = vec![];
    for v in &a.positional {
        names.push(py_str(i, v)?);
    }
    if names.is_empty() {
        return Err(fail(i, ErrorKind::Type, "add_argument needs a name"));
    }
    let positional = !names[0].starts_with('-');
    let action = match a.keyword("action") {
        None | Some(Value::None) => Action::Store,
        Some(v) => match py_str(i, v)?.as_str() {
            "store" => Action::Store,
            "store_const" => Action::StoreConst,
            "store_true" => Action::StoreTrue,
            "store_false" => Action::StoreFalse,
            "append" => Action::Append,
            "append_const" => Action::AppendConst,
            "extend" => Action::Extend,
            "count" => Action::Count,
            "help" => Action::Help,
            "version" => Action::Version,
            other => {
                return Err(fail(
                    i,
                    ErrorKind::Unsupported,
                    format!("argparse action {other:?} is not supported"),
                ));
            }
        },
    };
    let nargs = match a.keyword("nargs") {
        None | Some(Value::None) => match action {
            Action::StoreConst
            | Action::StoreTrue
            | Action::StoreFalse
            | Action::AppendConst
            | Action::Count
            | Action::Help
            | Action::Version => Nargs::Exactly(0),
            _ => Nargs::Single,
        },
        Some(Value::Int(n)) => Nargs::Exactly(usize::try_from(*n).unwrap_or(0)),
        Some(v) => match py_str(i, v)?.as_str() {
            "?" => Nargs::Optional,
            "*" => Nargs::Any,
            "+" => Nargs::Some,
            "..." | "A..." => Nargs::Rest,
            other => {
                return Err(fail(
                    i,
                    ErrorKind::Value,
                    format!("invalid nargs value {other:?}"),
                ));
            }
        },
    };
    let dest = match a.keyword("dest") {
        Some(v) if !matches!(v, Value::None) => py_str(i, v)?,
        _ if positional => names[0].clone(),
        _ => {
            let long = names
                .iter()
                .find(|n| n.starts_with("--"))
                .unwrap_or(&names[0]);
            long.trim_start_matches('-').replace('-', "_")
        }
    };
    let default = match a.keyword("default") {
        Some(v) => v.clone(),
        None => match action {
            Action::StoreTrue => Value::Bool(false),
            Action::StoreFalse => Value::Bool(true),
            _ => Value::None,
        },
    };
    let constant = match a.keyword("const") {
        Some(v) => v.clone(),
        None => match action {
            Action::StoreTrue => Value::Bool(true),
            Action::StoreFalse => Value::Bool(false),
            _ => Value::None,
        },
    };
    let choices = match a.keyword("choices") {
        None | Some(Value::None) => None,
        Some(v) => Some(i.elements(v)?),
    };
    let required = match a.keyword("required") {
        Some(v) => v.truthy(),
        None => positional && !matches!(nargs, Nargs::Optional | Nargs::Any | Nargs::Rest),
    };
    let help = optional_text(i, a.keyword("help").cloned())?;
    let metavar = optional_text(
        i,
        a.keyword("metavar")
            .cloned()
            .filter(|v| !matches!(v, Value::None)),
    )?;
    let version = optional_text(i, a.keyword("version").cloned())?;
    let convert = a
        .keyword("type")
        .cloned()
        .filter(|v| !matches!(v, Value::None));
    p.arguments.borrow_mut().push(ArgumentSpec {
        options: if positional { vec![] } else { names },
        dest,
        action,
        nargs,
        default,
        constant,
        convert,
        choices,
        required,
        help,
        metavar,
        version,
    });
    Ok(Value::None)
}

/// Calls `owner`'s method `name` with `arguments`.
fn call_owner(i: &mut Interpreter, owner: &Value, name: &str, arguments: Vec<Value>) -> Outcome {
    let method = i.member(owner, name)?;
    i.call(&method, Arguments::new(arguments))
}

/// Prints the usage and `message` to standard error, and exits with 2.
fn error(i: &mut Interpreter, p: &PyArgParser, message: &str) -> Exception {
    // Not borrowed while the owner's method runs, which may parse again.
    let owner = p.owner.borrow().clone();
    if let Some(owner) = owner {
        return match call_owner(i, &owner, "error", vec![Value::str(message)]) {
            Err(e) => e,
            // An `error` that returns still ends the parse, as exiting
            // quietly with 2.
            Ok(_) => raise(i, ExceptionClass::SystemExit, vec![Value::Int(2)]),
        };
    }
    let shown = format!("{}\n{}: error: {message}\n", usage(p), p.prog);
    if let Err(e) = crate::library::builtins::write_standard(i, true, &shown) {
        return e;
    }
    raise(i, ExceptionClass::SystemExit, vec![Value::Int(2)])
}

fn metavar(spec: &ArgumentSpec) -> String {
    match &spec.metavar {
        Some(m) => m.clone(),
        None if spec.options.is_empty() => spec.dest.clone(),
        None => spec.dest.to_uppercase(),
    }
}

/// How an argument's values are spelled in usage and help.
fn values(spec: &ArgumentSpec) -> String {
    let m = metavar(spec);
    match spec.nargs {
        Nargs::Single => m,
        Nargs::Optional => format!("[{m}]"),
        Nargs::Any => format!("[{m} ...]"),
        Nargs::Some => format!("{m} [{m} ...]"),
        Nargs::Rest => "...".into(),
        Nargs::Exactly(n) => vec![m; n].join(" "),
    }
}

fn usage(p: &PyArgParser) -> String {
    let mut parts = vec![format!("usage: {}", p.prog)];
    let arguments = p.arguments.borrow();
    for spec in arguments.iter().filter(|s| !s.options.is_empty()) {
        if spec.help.as_deref() == Some(SUPPRESS) {
            continue;
        }
        let mut shown = spec.options[0].clone();
        let v = values(spec);
        if !v.is_empty() {
            shown = format!("{shown} {v}");
        }
        parts.push(if spec.required {
            shown
        } else {
            format!("[{shown}]")
        });
    }
    for spec in arguments.iter().filter(|s| s.options.is_empty()) {
        parts.push(values(spec));
    }
    if let Some(subparsers) = p.subparsers.borrow().as_ref() {
        parts.push(format!("{{{}}} ...", command_names(subparsers).join(",")));
    }
    parts.join(" ")
}

fn help(p: &PyArgParser) -> String {
    let mut out = format!("{}\n", usage(p));
    if let Some(d) = &p.description {
        out.push_str(&format!("\n{d}\n"));
    }
    let arguments = p.arguments.borrow();
    let line = |spec: &ArgumentSpec| -> Option<String> {
        if spec.help.as_deref() == Some(SUPPRESS) {
            return None;
        }
        let name = if spec.options.is_empty() {
            metavar(spec)
        } else {
            let v = values(spec);
            spec.options
                .iter()
                .map(|o| {
                    if v.is_empty() {
                        o.clone()
                    } else {
                        format!("{o} {v}")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        Some(match &spec.help {
            Some(h) if name.len() <= 20 => format!("  {name:<22}{h}\n"),
            Some(h) => format!("  {name}\n                        {h}\n"),
            None => format!("  {name}\n"),
        })
    };
    let positionals: Vec<String> = arguments
        .iter()
        .filter(|s| s.options.is_empty())
        .filter_map(line)
        .collect();
    let mut positionals = positionals;
    if let Some(subparsers) = p.subparsers.borrow().as_ref() {
        let names = command_names(subparsers).join(",");
        positionals.push(match &subparsers.help {
            Some(h) => format!("  {{{names}}}  {h}\n"),
            None => format!("  {{{names}}}\n"),
        });
        for (names, help, _) in subparsers.parsers.borrow().iter() {
            if let Some(h) = help {
                positionals.push(format!("    {:<20}{h}\n", names[0]));
            }
        }
    }
    if !positionals.is_empty() {
        out.push_str("\npositional arguments:\n");
        out.push_str(&positionals.concat());
    }
    let options: Vec<String> = arguments
        .iter()
        .filter(|s| !s.options.is_empty())
        .filter_map(line)
        .collect();
    if !options.is_empty() {
        out.push_str("\noptions:\n");
        out.push_str(&options.concat());
    }
    if let Some(e) = &p.epilog {
        out.push_str(&format!("\n{e}\n"));
    }
    out
}

/// Whether a token is an option rather than a value: it starts with `-`,
/// is more than that, and is not a negative number (unless the parser has
/// options that look like one).
fn is_option(token: &str, numeric_options: bool) -> bool {
    if !token.starts_with('-') || token == "-" {
        return false;
    }
    numeric_options || token[1..].parse::<f64>().is_err()
}

/// A parsed value, converted by the argument's `type` and checked against
/// its `choices`.
fn convert(i: &mut Interpreter, p: &PyArgParser, spec: &ArgumentSpec, raw: &str) -> Outcome {
    let value = match &spec.convert {
        None => Value::str(raw),
        Some(f) => match i.call(f, Arguments::new(vec![Value::str(raw)])) {
            Ok(v) => v,
            Err(e) => {
                let kind = match &spec.convert {
                    Some(Value::Native(n)) => n.name.to_string(),
                    _ => "type".into(),
                };
                let detail = match &e.value {
                    Value::Object(o) if &*o.class.name == "ArgumentTypeError" => {
                        py_str(i, &e.value)?
                    }
                    _ => format!(
                        "invalid {kind} value: {}",
                        crate::library::format::quote(raw)
                    ),
                };
                return Err(error(i, p, &format!("argument {}: {detail}", shown(spec))));
            }
        },
    };
    if let Some(choices) = &spec.choices
        && !choices.iter().any(|c| equal(c, &value))
    {
        let mut listed = vec![];
        for c in choices {
            listed.push(crate::library::format::py_repr(i, c)?);
        }
        let given = crate::library::format::py_repr(i, &value)?;
        return Err(error(
            i,
            p,
            &format!(
                "argument {}: invalid choice: {given} (choose from {})",
                shown(spec),
                listed.join(", ")
            ),
        ));
    }
    Ok(value)
}

fn shown(spec: &ArgumentSpec) -> String {
    if spec.options.is_empty() {
        metavar(spec)
    } else {
        spec.options.join("/")
    }
}

/// The values an argument took, stored by its nargs.
fn store(i: &mut Interpreter, p: &PyArgParser, spec: &ArgumentSpec, raw: &[String]) -> Outcome {
    let mut values = vec![];
    for r in raw {
        values.push(convert(i, p, spec, r)?);
    }
    Ok(match spec.nargs {
        Nargs::Single => values.into_iter().next().unwrap_or(Value::None),
        Nargs::Optional => match values.into_iter().next() {
            Some(v) => v,
            None => spec.constant.clone(),
        },
        _ => Value::list(values),
    })
}

/// Takes an option's action, with the values it was given.
fn act(
    i: &mut Interpreter,
    p: &PyArgParser,
    spec: &ArgumentSpec,
    raw: &[String],
    namespace: &mut Map,
) -> Result<(), Exception> {
    let current = namespace.get_str(&spec.dest).unwrap_or(Value::None);
    let value = match spec.action {
        Action::Store => store(i, p, spec, raw)?,
        Action::StoreConst | Action::StoreTrue | Action::StoreFalse => spec.constant.clone(),
        Action::Append | Action::AppendConst | Action::Extend => {
            let mut items = match &current {
                Value::List(l) if !current.same(&spec.default) => l.borrow().clone(),
                _ => vec![],
            };
            match spec.action {
                Action::AppendConst => items.push(spec.constant.clone()),
                Action::Extend => {
                    let v = store(i, p, spec, raw)?;
                    items.extend(i.elements(&v)?);
                }
                _ => items.push(store(i, p, spec, raw)?),
            }
            Value::list(items)
        }
        Action::Count => match current {
            Value::Int(n) => Value::Int(n + 1),
            _ => Value::Int(1),
        },
        Action::Help => {
            // CPython's help action: `parser.print_help(); parser.exit()`.
            let owner = p.owner.borrow().clone();
            if let Some(owner) = owner {
                call_owner(i, &owner, "print_help", vec![])?;
                call_owner(i, &owner, "exit", vec![])?;
                return Err(raise(i, ExceptionClass::SystemExit, vec![Value::Int(0)]));
            }
            let shown = help(p);
            crate::library::builtins::write_standard(i, false, &shown)?;
            return Err(raise(i, ExceptionClass::SystemExit, vec![Value::Int(0)]));
        }
        Action::Version => {
            let shown = format!(
                "{}\n",
                spec.version
                    .as_deref()
                    .unwrap_or("")
                    .replace("%(prog)s", &p.prog)
            );
            // CPython's version action: `parser._print_message(version,
            // sys.stdout); parser.exit()`.
            let owner = p.owner.borrow().clone();
            if let Some(owner) = owner {
                let stdout = i.import("sys")?;
                let stdout = i.member(&stdout, "stdout")?;
                call_owner(
                    i,
                    &owner,
                    "_print_message",
                    vec![Value::str(&shown), stdout],
                )?;
                call_owner(i, &owner, "exit", vec![])?;
                return Err(raise(i, ExceptionClass::SystemExit, vec![Value::Int(0)]));
            }
            crate::library::builtins::write_standard(i, false, &shown)?;
            return Err(raise(i, ExceptionClass::SystemExit, vec![Value::Int(0)]));
        }
    };
    namespace.insert_str(&spec.dest, value);
    Ok(())
}

/// The fewest and most values `nargs` takes.
fn bounds(nargs: Nargs) -> (usize, usize) {
    match nargs {
        Nargs::Single => (1, 1),
        Nargs::Optional => (0, 1),
        Nargs::Any | Nargs::Rest => (0, usize::MAX),
        Nargs::Some => (1, usize::MAX),
        Nargs::Exactly(n) => (n, n),
    }
}

/// `parse_args(args=None, namespace=None)` and `parse_known_args`.
fn parse(i: &mut Interpreter, p: &PyArgParser, a: &Arguments, known: bool) -> Outcome {
    let mut tokens: Vec<String> = match opt(a, 0, "args") {
        Some(v) => {
            let mut out = vec![];
            for t in i.elements(&v)? {
                out.push(py_str(i, &t)?);
            }
            out
        }
        None => sys_argv(i)?.into_iter().skip(1).collect(),
    };
    let given = opt(a, 1, "namespace");
    let mut namespace = match &given {
        Some(Value::Map(m)) => m.borrow().clone(),
        Some(Value::Object(o)) => o.fields.borrow().clone(),
        _ => Map::new(),
    };
    let arguments = p.arguments.borrow();
    for spec in arguments.iter() {
        if matches!(spec.action, Action::Help | Action::Version)
            || namespace.get_str(&spec.dest).is_some()
            || (spec.default.same(&Value::str(SUPPRESS)))
        {
            continue;
        }
        if let Value::Str(s) = &spec.default
            && &**s == SUPPRESS
        {
            continue;
        }
        // A string default goes through `type` like a given value.
        let default = match (&spec.default, &spec.convert) {
            (Value::Str(s), Some(_)) if spec.options.is_empty() || !s.is_empty() => {
                convert(i, p, spec, s)?
            }
            (v, _) => v.clone(),
        };
        namespace.insert_str(&spec.dest, default);
    }
    // A subcommand's name is None until one is given.
    if let Some(subparsers) = p.subparsers.borrow().as_ref()
        && let Some(dest) = &*subparsers.dest.borrow()
        && dest != SUPPRESS
        && namespace.get_str(dest).is_none()
    {
        namespace.insert_str(dest, Value::None);
    }
    for (k, v) in p.defaults.borrow().iter() {
        if let Value::Str(k) = k {
            namespace.insert_str(k, v.clone());
        }
    }
    let numeric_options = arguments
        .iter()
        .flat_map(|s| &s.options)
        .any(|o| o[1..].parse::<f64>().is_ok());
    let find = |name: &str| -> Option<usize> {
        if let Some(n) = arguments
            .iter()
            .position(|s| s.options.iter().any(|o| o == name))
        {
            return Some(n);
        }
        // A unique prefix of a long option.
        if name.starts_with("--") {
            let matching: Vec<usize> = arguments
                .iter()
                .enumerate()
                .filter(|(_, s)| s.options.iter().any(|o| o.starts_with(name)))
                .map(|(n, _)| n)
                .collect();
            if matching.len() == 1 {
                return Some(matching[0]);
            }
        }
        None
    };
    // Each positional takes a value, but those that may be empty need not.
    let own_positionals = arguments.iter().filter(|s| s.options.is_empty()).count();
    let required_positionals = arguments
        .iter()
        .filter(|s| s.options.is_empty())
        .map(|s| match s.nargs {
            Nargs::Optional | Nargs::Any | Nargs::Rest => 0,
            Nargs::Single | Nargs::Some => 1,
            Nargs::Exactly(n) => n,
        })
        .sum::<usize>();
    let mut commanded = false;
    let mut positionals: Vec<String> = vec![];
    // Where each positional stood among the tokens, and each token not
    // recognized: what is left over is given back in the order it was
    // written, as CPython does (`gen --dir d` leaves `--dir d`, not the
    // option first and its value after everything else).
    let mut positional_at: Vec<usize> = vec![];
    let mut extras: Vec<(usize, String)> = vec![];
    let mut dash_at = 0;
    let mut seen = vec![false; arguments.len()];
    let mut at = 0;
    let mut only_values = false;
    // Where among the positionals a `--` stood, and whether an option came
    // between it and the positional before it, which begins a new run of
    // positionals as CPython counts them.
    let mut dash = None;
    let mut after_option = false;
    while at < tokens.len() {
        let token = tokens[at].clone();
        at += 1;
        // `--` ends the options: everything after it is a positional, even
        // what looks like an option. Where it stood is kept for `finish`,
        // which drops it or leaves it over as CPython does.
        if token == "--" && !only_values {
            only_values = true;
            dash = Some((positionals.len(), after_option));
            dash_at = at - 1;
            continue;
        }
        if only_values || !is_option(&token, numeric_options) {
            // Once the positionals before them are given, the next is a
            // subcommand, whose parser takes everything after it: a known
            // subcommand's name as soon as the required ones are there.
            if let Some(subparsers) = p.subparsers.borrow().clone()
                && (positionals.len() >= own_positionals
                    || (positionals.len() >= required_positionals
                        && subparsers
                            .parsers
                            .borrow()
                            .iter()
                            .any(|(names, _, _)| names.contains(&token))))
            {
                // A subcommand takes a `--` just before its name.
                if dash.is_some_and(|(d, _)| d == positionals.len()) {
                    dash = None;
                }
                let rest: Vec<String> = tokens[at..].to_vec();
                let (namespace_after, extra) =
                    subcommand(i, p, &subparsers, &token, rest, namespace.clone(), known)?;
                namespace = namespace_after;
                let past = tokens.len();
                extras.extend(extra.into_iter().enumerate().map(|(k, e)| (past + k, e)));
                commanded = true;
                break;
            }
            positionals.push(token.clone());
            positional_at.push(at - 1);
            after_option = false;
            continue;
        }
        after_option = true;
        // `--name=value`, `-xvalue`, `-abc` (flags together), or `--name`.
        let (name, attached) = match token.split_once('=') {
            Some((n, v)) if token.starts_with("--") || n.len() == 2 => {
                (n.to_string(), Some(v.to_string()))
            }
            _ => (token.clone(), None),
        };
        let (index, attached) = match find(&name) {
            Some(n) => (n, attached),
            None if !name.starts_with("--") && name.len() > 2 => {
                let short = &name[..2];
                match find(short) {
                    Some(n) if arguments[n].nargs == Nargs::Exactly(0) => {
                        // Flags written together: take this one, then the rest.
                        act(i, p, &arguments[n], &[], &mut namespace)?;
                        seen[n] = true;
                        tokens.insert(at, format!("-{}", &name[2..]));
                        continue;
                    }
                    Some(n) => (n, Some(name[2..].to_string())),
                    None => {
                        extras.push((at - 1, token.clone()));
                        continue;
                    }
                }
            }
            None => {
                extras.push((at - 1, token.clone()));
                continue;
            }
        };
        let spec = &arguments[index];
        seen[index] = true;
        let (low, high) = bounds(spec.nargs);
        let mut values = vec![];
        if let Some(v) = attached {
            if high == 0 {
                return Err(error(
                    i,
                    p,
                    &format!("argument {}: ignored explicit argument '{v}'", shown(spec)),
                ));
            }
            values.push(v);
        } else {
            while values.len() < high && at < tokens.len() {
                let next = &tokens[at];
                if spec.nargs != Nargs::Rest && (is_option(next, numeric_options) || next == "--") {
                    break;
                }
                values.push(next.clone());
                at += 1;
            }
        }
        if values.len() < low {
            let wanted = match spec.nargs {
                Nargs::Single => "expected one argument".to_string(),
                Nargs::Some => "expected at least one argument".to_string(),
                Nargs::Exactly(n) => format!("expected {n} arguments"),
                _ => "expected an argument".to_string(),
            };
            return Err(error(i, p, &format!("argument {}: {wanted}", shown(spec))));
        }
        act(i, p, spec, &values, &mut namespace)?;
    }
    let required = match p.subparsers.borrow().as_ref() {
        Some(subparsers) if !commanded => Some(subparsers.required.borrow().clone()),
        _ => None,
    };
    let required = match required {
        Some(required) => i.truth(&required)?,
        None => false,
    };
    if required && let Some(subparsers) = p.subparsers.borrow().as_ref() {
        let name = subparsers
            .dest
            .borrow()
            .clone()
            .unwrap_or_else(|| format!("{{{}}}", command_names(subparsers).join(",")));
        return Err(error(
            i,
            p,
            &format!("the following arguments are required: {name}"),
        ));
    }
    drop(arguments);
    let result = finish(
        i,
        p,
        known,
        namespace,
        Written {
            positionals,
            positional_at,
            dash,
            dash_at,
            extras,
        },
        seen,
    )?;
    let Some(given) = given else {
        return Ok(result);
    };
    // The namespace the caller gave is the one filled in and given back.
    Ok(match result {
        Value::Tuple(t) if known && t.len() == 2 => {
            Value::tuple(vec![fill(i, given, &t[0])?, t[1].clone()])
        }
        other => fill(i, given, &other)?,
    })
}

/// Each subcommand's first name.
fn command_names(subparsers: &PySubparsers) -> Vec<String> {
    subparsers
        .parsers
        .borrow()
        .iter()
        .map(|(names, _, _)| names[0].clone())
        .collect()
}

/// Parses `rest` with the parser of the subcommand `command` into
/// `namespace`, giving the namespace and what it did not recognize.
fn subcommand(
    i: &mut Interpreter,
    p: &PyArgParser,
    subparsers: &PySubparsers,
    command: &str,
    rest: Vec<String>,
    mut namespace: Map,
    known: bool,
) -> Result<(Map, Vec<String>), Exception> {
    let found = subparsers
        .parsers
        .borrow()
        .iter()
        .find(|(names, _, _)| names.iter().any(|n| n == command))
        .map(|(_, _, parser)| parser.clone());
    let Some(parser) = found else {
        let choices = command_names(subparsers)
            .iter()
            .map(|n| format!("'{n}'"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(error(
            i,
            p,
            &format!(
                "argument {{{}}}: invalid choice: '{command}' (choose from {choices})",
                command_names(subparsers).join(",")
            ),
        ));
    };
    if let Some(dest) = &*subparsers.dest.borrow()
        && dest != SUPPRESS
    {
        namespace.insert_str(dest, Value::str(command));
    }
    let Some(sub) = parser.opaque::<PyArgParser>() else {
        unreachable!("a subcommand's parser is a parser")
    };
    // The subcommand's defaults win over the parent's, as in Python.
    for spec in sub.arguments.borrow().iter() {
        namespace.remove(&Value::str(&spec.dest)).ok();
    }
    let given = Value::map(namespace);
    let arguments = Arguments::new(vec![
        Value::list(rest.into_iter().map(Value::str).collect()),
        given.clone(),
    ]);
    let result = parse(i, sub, &arguments, true)?;
    let extras = match &result {
        Value::Tuple(t) if t.len() == 2 => {
            let mut out = vec![];
            for v in i.elements(&t[1])? {
                out.push(py_str(i, &v)?);
            }
            out
        }
        _ => vec![],
    };
    if !known && !extras.is_empty() {
        return Err(error(
            i,
            p,
            &format!("unrecognized arguments: {}", extras.join(" ")),
        ));
    }
    let Value::Map(filled) = given else {
        unreachable!("the namespace given is a map")
    };
    let filled = filled.borrow().clone();
    Ok((filled, extras))
}

/// Puts what the namespace map `filled` holds into `given`, the namespace
/// the caller passed, and gives `given`.
fn fill(i: &mut Interpreter, given: Value, filled: &Value) -> Outcome {
    let Value::Map(filled) = filled else {
        return Ok(filled.clone());
    };
    let entries: Vec<(Value, Value)> = filled
        .borrow()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    match &given {
        Value::Map(m) => *m.borrow_mut() = filled.borrow().clone(),
        _ => {
            for (k, v) in entries {
                let k = text(i, &k)?;
                i.set_member(&given, &k, v)?;
            }
        }
    }
    Ok(given)
}

/// Hands the gathered positionals to the positional arguments, checks
/// what is required, and makes the namespace. With the positionals comes
/// where among them a `--` stood, if one did.
fn finish(
    i: &mut Interpreter,
    p: &PyArgParser,
    known: bool,
    mut namespace: Map,
    written: Written,
    seen: Vec<bool>,
) -> Outcome {
    let Written {
        positionals,
        positional_at,
        dash,
        dash_at,
        mut extras,
    } = written;
    let arguments = p.arguments.borrow();
    let specs: Vec<usize> = (0..arguments.len())
        .filter(|&n| arguments[n].options.is_empty())
        .collect();
    let minimum: Vec<usize> = specs
        .iter()
        .map(|&n| bounds(arguments[n].nargs).0)
        .collect();
    let mut at = 0;
    // Whether a positional takes the `--`: one whose values reach past it,
    // one left for the values after it, or, in the same run of
    // positionals, one whose values end just before it. CPython drops it
    // then and leaves it over otherwise.
    let mut taken = false;
    for (k, &n) in specs.iter().enumerate() {
        let spec = &arguments[n];
        let (low, high) = bounds(spec.nargs);
        let left = positionals.len() - at;
        let after: usize = minimum[k + 1..].iter().sum();
        let take = left.saturating_sub(after).min(high).max(low.min(left));
        if let Some((d, after_option)) = dash {
            taken |= at >= d || at + take > d || (!after_option && at + take == d);
        }
        if take < low {
            continue;
        }
        let values = positionals[at..at + take].to_vec();
        at += take;
        if take == 0 && matches!(spec.nargs, Nargs::Optional) {
            continue;
        }
        let value = store(i, p, spec, &values)?;
        namespace.insert_str(&spec.dest, value);
    }
    extras.extend(
        positional_at[at..]
            .iter()
            .copied()
            .zip(positionals[at..].iter().cloned()),
    );
    // One no positional took is left over where it stood.
    if dash.is_some() && !taken {
        extras.push((dash_at, "--".to_string()));
    }
    extras.sort_by_key(|(written_at, _)| *written_at);
    let extras: Vec<String> = extras.into_iter().map(|(_, e)| e).collect();
    let mut missing = vec![];
    for (n, spec) in arguments.iter().enumerate() {
        let given = if spec.options.is_empty() {
            let index = specs.iter().position(|&s| s == n).unwrap_or(0);
            let consumed: usize = minimum[..=index].iter().sum();
            positionals.len() >= consumed
        } else {
            seen[n]
        };
        if spec.required && !given {
            missing.push(shown(spec));
        }
    }
    if !missing.is_empty() {
        return Err(error(
            i,
            p,
            &format!(
                "the following arguments are required: {}",
                missing.join(", ")
            ),
        ));
    }
    let namespace = Value::map(namespace);
    if known {
        return Ok(Value::tuple(vec![
            namespace,
            Value::list(extras.into_iter().map(Value::str).collect()),
        ]));
    }
    if !extras.is_empty() {
        return Err(error(
            i,
            p,
            &format!("unrecognized arguments: {}", extras.join(" ")),
        ));
    }
    Ok(namespace)
}

/// Sets a member of what `add_subparsers` gives: `required` and `dest`,
/// which scripts set after making it.
pub(crate) fn set_subparsers_member(
    s: &PySubparsers,
    name: &str,
    value: &Value,
) -> Option<Result<(), String>> {
    match name {
        "required" => {
            *s.required.borrow_mut() = value.clone();
            Some(Ok(()))
        }
        "dest" => Some(match value {
            Value::None => {
                *s.dest.borrow_mut() = None;
                s.dest_none.set(true);
                Ok(())
            }
            Value::Str(text) => {
                *s.dest.borrow_mut() = Some(text.to_string()).filter(|d| d != SUPPRESS);
                s.dest_none.set(false);
                Ok(())
            }
            other => Err(format!(
                "a subparsers action's dest is a str or None, not '{}'",
                other.kind_name()
            )),
        }),
        _ => None,
    }
}
