//! Running Python source a program builds while it runs: `compile`,
//! `exec`, `eval`, and `ast.literal_eval`.

use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::{Outcome, arg, fail, native, opt, text};
use crate::library::python_host::compile_in_place;
use crate::source_tree::SourceTree;
use std::rc::Rc;
use uast_eval::{ErrorKind, Interpreter, Map, Scope, Value};

/// What `compile` gives: the source, kept to be lowered when it runs.
pub(crate) struct PyCode {
    pub source: Rc<str>,
    pub filename: Rc<str>,
    pub mode: Rc<str>,
}

/// The name an expression's value is bound to while `eval` runs it.
const RESULT: &str = "__uast_eval_result__";

pub(crate) fn natives(m: &mut Map) {
    m.insert_str("compile", native("compile", compile));
    m.insert_str("exec", native("exec", |i, a| run(i, a, false)));
    m.insert_str("eval", native("eval", |i, a| run(i, a, true)));
}

/// What the `ast` module (written in Python) is built on: `literal_eval`,
/// and the syntax tree of a source as nested tuples.
pub(crate) fn ast() -> Map {
    crate::library::modules::module_of(
        "_ast_tree",
        vec![
            ("literal_eval", native("literal_eval", literal_eval)),
            ("parse_tree", native("parse_tree", parse_tree)),
            ("code_parts", native("code_parts", code_parts)),
        ],
    )
}

/// `parse_tree(source)`: the source's syntax tree, each node a tuple
/// `(kind, field, named, text, line, column, end_line, end_column,
/// children)`, lines counted from 1 and columns in bytes; `text` is given
/// for leaves alone.
fn parse_tree(i: &mut Interpreter, a: uast_eval::Arguments) -> Outcome {
    let source = arg(i, &a, 0, "source")?;
    let source = match &source {
        Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        other => text(i, other)?.to_string(),
    };
    let tree = crate::syntax::parse(&source).map_err(|e| {
        crate::library::builtins::raise(i, ExceptionClass::SyntaxError, vec![Value::str(e.message)])
    })?;
    let t = SourceTree {
        tree: &tree,
        source: &source,
    };
    let mut starts = vec![0usize];
    starts.extend(source.match_indices('\n').map(|(at, _)| at + 1));
    let place = |offset: usize| -> (Value, Value) {
        let line = starts.partition_point(|&s| s <= offset);
        let column = offset - starts[line - 1];
        (Value::Int(line as i128), Value::Int(column as i128))
    };
    fn node(
        t: &SourceTree<'_>,
        n: uast_core::NodeId,
        place: &dyn Fn(usize) -> (Value, Value),
    ) -> Value {
        let children: Vec<uast_core::NodeId> = t
            .tree
            .node(n)
            .children
            .iter()
            .copied()
            .filter(|&c| {
                !t.kind(c).is_empty() && t.kind(c) != "comment" && t.kind(c) != "line_continuation"
            })
            .collect();
        let span = t.span(n);
        let (line, column) = place(span.start as usize);
        let (end_line, end_column) = place(span.end as usize);
        let text = if children.is_empty() {
            Value::str(t.text(n))
        } else {
            Value::None
        };
        Value::tuple(vec![
            Value::str(t.kind(n)),
            t.field_of(n).map_or(Value::None, Value::str),
            Value::Bool(t.named(n)),
            text,
            line,
            column,
            end_line,
            end_column,
            Value::list(children.into_iter().map(|c| node(t, c, place)).collect()),
        ])
    }
    Ok(node(&t, tree.root(), &place))
}

/// compile()'s flag asking for the syntax tree rather than code.
const ONLY_AST: i128 = 0x400;

fn compile(i: &mut Interpreter, a: uast_eval::Arguments) -> Outcome {
    let source = arg(i, &a, 0, "source")?;
    // compile(source, filename, mode, PyCF_ONLY_AST): the tree, as
    // ast.parse gives it.
    if let Some(Value::Int(flags)) = opt(&a, 3, "flags")
        && flags & ONLY_AST != 0
    {
        // A tree already is what is asked for.
        if matches!(source, Value::Object(_)) {
            return Ok(source);
        }
        let ast = i.import("ast")?;
        let parse = i.member(&ast, "parse")?;
        let filename = opt(&a, 1, "filename").unwrap_or_else(|| Value::str("<unknown>"));
        let mode = opt(&a, 2, "mode").unwrap_or_else(|| Value::str("exec"));
        return i.call(
            &parse,
            uast_eval::Arguments::new(vec![source, filename, mode]),
        );
    }
    // A tree `ast.parse` made is compiled from the source it was read from.
    let source = match &source {
        Value::Object(_) => i.member(&source, "_source")?,
        _ => source,
    };
    let source = match &source {
        Value::Bytes(b) => Rc::from(String::from_utf8_lossy(b).as_ref()),
        other => Rc::from(&*text(i, other)?),
    };
    let filename = arg(i, &a, 1, "filename")?;
    let filename = Rc::from(&*text(i, &filename)?);
    let mode = arg(i, &a, 2, "mode")?;
    let mode = Rc::from(&*text(i, &mode)?);
    Ok(Value::Opaque(Rc::new(PyCode {
        source,
        filename,
        mode,
    })))
}

/// `code_parts(value)`: a code object's source, file name and mode, as
/// `compile` was given them (from which `compile` makes it again), or
/// None for anything else.
fn code_parts(i: &mut Interpreter, a: uast_eval::Arguments) -> Outcome {
    let value = arg(i, &a, 0, "value")?;
    Ok(match value.opaque::<PyCode>() {
        Some(c) => Value::tuple(vec![
            Value::Str(c.source.clone()),
            Value::Str(c.filename.clone()),
            Value::Str(c.mode.clone()),
        ]),
        None => Value::None,
    })
}

/// `exec(code, globals)` or `eval(code, globals)`: the source run as a
/// module whose globals start as `globals` and are written back to it.
fn run(i: &mut Interpreter, a: uast_eval::Arguments, expression: bool) -> Outcome {
    let code = arg(i, &a, 0, "source")?;
    let mut expression = expression;
    let (source, filename) = match &code {
        Value::Opaque(_) if code.opaque::<PyCode>().is_some() => {
            let c = code.opaque::<PyCode>().expect("a code object");
            // Code compiled as an expression gives its value whichever runs it.
            expression = &*c.mode == "eval";
            (c.source.to_string(), c.filename.to_string())
        }
        other => (text(i, other)?.to_string(), "<string>".to_string()),
    };
    let globals = match a.get(1, "globals") {
        Some(Value::Map(m)) => Some(m.clone()),
        Some(Value::None) | None => None,
        Some(other) => {
            return Err(fail(
                i,
                ErrorKind::Type,
                format!("globals must be a dict, not {}", other.kind_name()),
            ));
        }
    };
    let locals = match a.get(2, "locals") {
        Some(Value::Map(m)) if globals.as_ref().is_none_or(|g| !Rc::ptr_eq(g, m)) => {
            Some(m.clone())
        }
        _ => None,
    };
    evaluate_in(i, &source, &filename, globals, locals, expression)
}

fn evaluate(
    i: &mut Interpreter,
    source: &str,
    filename: &str,
    globals: Option<Rc<std::cell::RefCell<Map>>>,
    expression: bool,
) -> Outcome {
    evaluate_in(i, source, filename, globals, None, expression)
}

/// Runs `source` with `globals` as its module's names, and `locals` (when
/// given apart from them) as where the names it binds go.
fn evaluate_in(
    i: &mut Interpreter,
    source: &str,
    filename: &str,
    globals: Option<Rc<std::cell::RefCell<Map>>>,
    locals: Option<Rc<std::cell::RefCell<Map>>>,
    expression: bool,
) -> Outcome {
    let source = if expression {
        format!("{RESULT} = (\n{}\n)\n", source.trim())
    } else {
        source.to_string()
    };
    let name = globals
        .as_ref()
        .and_then(|g| g.borrow().get_str("__name__"))
        .and_then(|n| match n {
            Value::Str(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| "<string>".to_string());
    let program = compile_in_place(&source, filename, &name).map_err(|e| {
        crate::library::builtins::raise(i, ExceptionClass::SyntaxError, vec![Value::str(e)])
    })?;
    // Without globals the program runs where it was called: at a module's
    // top level it reads and sets that module's names; in a function it
    // reads the function's names too, and what it sets there is not kept.
    let mut program = Some(program);
    let Some(globals) = globals else {
        // Locals without globals: the caller's names are read through a
        // scope of the locals, and what the code binds goes to them.
        if let Some(locals) = &locals
            && let Some(result) = i.in_current_scope(|i, current| {
                let scope = Scope::child(current);
                for (k, v) in locals.borrow().iter() {
                    if let Value::Str(k) = k {
                        scope.define(k, v.clone());
                    }
                }
                let given: Vec<Value> = locals.borrow().keys();
                let ran = i.run_in(program.take().unwrap_or_default(), &scope);
                let mut result = Value::None;
                let bound = scope.bindings();
                for (k, v) in bound.iter().cloned() {
                    if expression && &*k == RESULT {
                        result = v;
                    } else {
                        locals.borrow_mut().insert_str(&k, v);
                    }
                }
                // What it deleted is gone from the locals too.
                for key in given {
                    if let Value::Str(name) = &key
                        && !bound.iter().any(|(k, _)| k == name)
                    {
                        let _ = locals.borrow_mut().remove(&key);
                    }
                }
                ran.map(|()| result)
            })
        {
            return result;
        }
        // An expression's value is held in a scope of its own, which the
        // caller's names are seen through.
        let global = i.global_scope();
        let ran = i.in_current_scope(|i, current| {
            // In a class body what it binds becomes the class's, as Python's
            // `exec` there sets class attributes.
            let apart = global.as_ref().is_some_and(|global| {
                expression || !(Rc::ptr_eq(current, global) || current.is_members())
            });
            let scope = if apart {
                Scope::child(current)
            } else {
                current.clone()
            };
            let program = program.take().unwrap_or_default();
            i.run_in(program, &scope)?;
            Ok(result_in(&scope, expression))
        });
        return match (ran, program.take()) {
            (Some(result), _) => result,
            (None, Some(program)) => {
                let scope = Scope::root();
                i.run_in(program, &scope)?;
                Ok(result_in(&scope, expression))
            }
            (None, None) => Ok(Value::None),
        };
    };
    let Some(program) = program else {
        return Ok(Value::None);
    };
    let target = locals.clone().unwrap_or_else(|| globals.clone());
    let apart = !Rc::ptr_eq(&target, &globals);
    // With locals apart from its globals the code runs as a class body
    // does: in a scope of the locals' names over one of the globals', which
    // the functions it defines skip. What its top level declares `global`
    // is never the locals'.
    let (top, nested) = if apart {
        crate::library::python_host::declared_global(&source)
    } else {
        (vec![], vec![])
    };
    let is_top = |k: &str| top.iter().any(|d| d == k);
    let global_scope = Scope::root();
    let mut from_globals = vec![];
    for (k, v) in globals.borrow().iter() {
        if let Value::Str(k) = k {
            global_scope.define(k, v.clone());
            from_globals.push((k.clone(), v.clone()));
        }
    }
    // Names it declares global are the globals' variables, without a
    // value until they are set; reading and setting them anywhere in the
    // code reaches the globals' scope.
    for name in top.iter().chain(&nested) {
        if !global_scope.holds(name) {
            global_scope.define(name, Value::None);
            global_scope.unbind(name);
        }
    }
    let local_scope = if apart {
        Scope::members(&global_scope)
    } else {
        global_scope.clone()
    };
    let mut from_locals = vec![];
    if let Some(locals) = locals.as_ref().filter(|_| apart) {
        for (k, v) in locals.borrow().iter() {
            if let Value::Str(k) = k
                && !is_top(k)
            {
                local_scope.define(k, v.clone());
                from_locals.push((k.clone(), v.clone()));
            }
        }
    }
    // Keys there before it runs: what it deletes is taken from them, and
    // what it puts in the dicts directly is kept.
    let target_keys: Vec<Value> = target.borrow().keys();
    let global_keys: Vec<Value> = globals.borrow().keys();
    // What it set before an error is kept, as when it runs in the dict.
    let ran = i.run_in(program, &local_scope);
    let mut result = Value::None;
    let seed = |list: &[(Rc<str>, Value)], k: &str| {
        list.iter().find(|(n, _)| &**n == k).map(|(_, v)| v.clone())
    };
    let local_bound = local_scope.bindings();
    let global_bound = if apart {
        global_scope.bindings()
    } else {
        vec![]
    };
    for (k, v) in local_bound.iter().cloned() {
        if expression && &*k == RESULT {
            result = v;
            continue;
        }
        let top_level = is_top(&k);
        let was = if top_level {
            seed(&from_globals, &k)
        } else if apart {
            seed(&from_locals, &k)
        } else {
            seed(&from_globals, &k)
        };
        // A name the code left as it was stays where it came from.
        if was.is_some_and(|old| old.same(&v)) {
            continue;
        }
        if top_level {
            globals.borrow_mut().insert_str(&k, v);
        } else {
            target.borrow_mut().insert_str(&k, v);
        }
    }
    // What its functions set as globals.
    for (k, v) in global_bound.iter().cloned() {
        if seed(&from_globals, &k).is_some_and(|old| old.same(&v)) {
            continue;
        }
        globals.borrow_mut().insert_str(&k, v);
    }
    // What it deleted is gone from where it was.
    let unbound = |bound: &[(Rc<str>, Value)], key: &Value| match key {
        Value::Str(name) => !bound.iter().any(|(k, _)| k == name),
        _ => false,
    };
    for key in target_keys {
        let top_level = matches!(&key, Value::Str(n) if is_top(n));
        if !top_level && unbound(&local_bound, &key) {
            let _ = target.borrow_mut().remove(&key);
        }
    }
    if apart {
        for key in global_keys {
            if unbound(&global_bound, &key) {
                let _ = globals.borrow_mut().remove(&key);
            }
        }
    }
    ran?;
    Ok(result)
}

/// The kinds of node a literal is made of.
const LITERAL: &[&str] = &[
    // Whitespace and other trivia.
    "",
    "module",
    "expression_statement",
    "string",
    "string_start",
    "string_content",
    "string_end",
    "escape_sequence",
    "concatenated_string",
    "integer",
    "float",
    "true",
    "false",
    "none",
    "tuple",
    "list",
    "dictionary",
    "pair",
    "set",
    "unary_operator",
    "parenthesized_expression",
    "comment",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    ",",
    ":",
    "-",
    "+",
];

/// `ast.literal_eval(text)`: the value of a literal, refusing anything
/// What code run in `scope` comes to: an expression's value, which it
/// left there, and nothing for statements.
fn result_in(scope: &Scope, expression: bool) -> Value {
    if expression {
        scope.lookup(RESULT).unwrap_or(Value::None)
    } else {
        Value::None
    }
}

/// that would run code.
fn literal_eval(i: &mut Interpreter, a: uast_eval::Arguments) -> Outcome {
    let source = arg(i, &a, 0, "node_or_string")?;
    let source = text(i, &source)?;
    let source = source.trim_start_matches([' ', '\t']).to_string();
    let tree = crate::syntax::parse(&source).map_err(|e| {
        crate::library::builtins::raise(i, ExceptionClass::SyntaxError, vec![Value::str(e.message)])
    })?;
    let t = SourceTree {
        tree: &tree,
        source: &source,
    };
    let mut pending = vec![tree.root()];
    while let Some(n) = pending.pop() {
        let kind = t.kind(n);
        if !LITERAL.contains(&kind) {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("malformed node or string: {kind}"),
            ));
        }
        pending.extend(t.all_children(n));
    }
    evaluate(i, &source, "<unknown>", None, true)
}
