//! `_cindex`: the C++ translation units [`uast_cxx::cindex`] reads, as
//! the frozen `clang.cindex` module asks about them. Each function takes
//! a unit (from `parse`) and a cursor or type number.

use crate::library::Environment;
use crate::library::helpers::{arg, fail, integer, native, text};
use crate::library::modules::{module_of, with_environment};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use uast_cxx::cindex::{Cursor, CursorId, Location, TranslationUnit};
use uast_cxx::sema::{Arg, TypeId};
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Map, Value};

/// The files of a unit, read through the program's environment, so
/// relative paths are read from its current directory.
struct EnvironmentFiles<'e>(&'e mut dyn Environment);

impl uast_preprocessor::Files for EnvironmentFiles<'_> {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        let path = path.to_string_lossy();
        if !self.0.exists(&path) || self.0.is_dir(&path) {
            return Ok(None);
        }
        self.0.read(&path).map(Some)
    }
}

type Unit = RefCell<TranslationUnit>;

fn unit(i: &mut Interpreter, a: &Arguments) -> Result<Rc<dyn std::any::Any>, Exception> {
    match a.positional.first() {
        Some(Value::Opaque(o)) if o.is::<Unit>() => Ok(o.clone()),
        _ => Err(fail(i, ErrorKind::Type, "expected a translation unit")),
    }
}

fn number(i: &mut Interpreter, a: &Arguments) -> Result<u32, Exception> {
    let v = arg(i, a, 1, "id")?;
    Ok(integer(i, &v)? as u32)
}

/// A function of a unit and a cursor.
fn on_cursor(
    name: &'static str,
    body: impl Fn(&mut TranslationUnit, Cursor) -> Value + 'static,
) -> (&'static str, Value) {
    (
        name,
        native(name, move |i, a| {
            let u = unit(i, &a)?;
            let id = number(i, &a)?;
            let u = u.downcast_ref::<Unit>().expect("a unit");
            let mut tu = u.borrow_mut();
            let Some(c) = tu.cursor(CursorId(id)) else {
                return Err(fail(i, ErrorKind::Value, "no such cursor"));
            };
            Ok(body(&mut tu, c))
        }),
    )
}

/// A function of a unit and a type.
fn on_type(
    name: &'static str,
    body: impl Fn(&mut TranslationUnit, TypeId) -> Value + 'static,
) -> (&'static str, Value) {
    (
        name,
        native(name, move |i, a| {
            let u = unit(i, &a)?;
            let id = number(i, &a)?;
            let u = u.downcast_ref::<Unit>().expect("a unit");
            let mut tu = u.borrow_mut();
            if id as usize >= tu.sema.type_count() {
                return Err(fail(i, ErrorKind::Value, "no such type"));
            }
            Ok(body(&mut tu, TypeId(id)))
        }),
    )
}

fn cursor_value(tu: &mut TranslationUnit, c: Option<Cursor>) -> Value {
    match c {
        Some(c) => Value::Int(tu.id(c).0.into()),
        None => Value::None,
    }
}

fn cursors_value(tu: &mut TranslationUnit, cs: Vec<Cursor>) -> Value {
    Value::list(
        cs.into_iter()
            .map(|c| Value::Int(tu.id(c).0.into()))
            .collect(),
    )
}

fn type_value(t: Option<TypeId>) -> Value {
    match t {
        Some(t) => Value::Int(t.0.into()),
        None => Value::None,
    }
}

fn location_value(tu: &TranslationUnit, l: Option<Location>) -> Value {
    match l {
        Some(l) => Value::tuple(vec![
            match l.file.and_then(|f| tu.file_name(f)) {
                Some(p) => Value::str(p.to_string_lossy()),
                None => Value::None,
            },
            Value::Int(l.line.into()),
            Value::Int(l.column.into()),
            Value::Int(l.offset.into()),
        ]),
        None => Value::None,
    }
}

/// Template arguments as `(kind, type, value)`: kind numbered as
/// libclang's `CXTemplateArgumentKind` (1 type, 2 declaration, 3 null
/// pointer, 4 integral, 5 template, 7 expression, 8 pack).
fn arguments_value(args: Option<Rc<[Arg]>>) -> Value {
    let Some(args) = args else { return Value::None };
    Value::list(
        args.iter()
            .map(|a| {
                let (kind, ty, value) = match a {
                    Arg::Type(t) => (1, Value::Int(t.0.into()), Value::None),
                    Arg::Value(_) | Arg::Written(..) => match TranslationUnit::argument_value(a) {
                        Some(v) => (4, Value::None, Value::Int(v)),
                        None => (2, Value::None, Value::None),
                    },
                    Arg::Template(_) => (5, Value::None, Value::None),
                    Arg::Pack(_) => (8, Value::None, Value::None),
                    Arg::Dependent(..) => (7, Value::None, Value::None),
                };
                Value::tuple(vec![Value::Int(kind), ty, value])
            })
            .collect(),
    )
}

pub(crate) fn module() -> Map {
    let mut entries: Vec<(&str, Value)> = vec![(
        "parse",
        native("parse", |i, a| {
            let path = arg(i, &a, 0, "path")?;
            let path = text(i, &path)?;
            let given = arg(i, &a, 1, "args")?;
            let mut args = vec![];
            let items = match &given {
                Value::List(l) => l.borrow().clone(),
                Value::Tuple(t) => t.to_vec(),
                _ => vec![],
            };
            for v in items {
                args.push(text(i, &v)?.to_string());
            }
            // libclang's parse options; only the detailed processing
            // record (1) changes what is shown.
            let options = match a.get(2, "options") {
                Some(Value::Int(n)) => *n,
                _ => 0,
            };
            let mut tu = with_environment(i, |env| {
                TranslationUnit::parse(Path::new(&*path), &args, &mut EnvironmentFiles(env))
            })?;
            tu.detailed = options & 1 != 0;
            Ok(Value::Opaque(Rc::new(RefCell::new(tu))))
        }),
    )];
    entries.push((
        "root",
        native("root", |i, a| {
            let u = unit(i, &a)?;
            let mut tu = u.downcast_ref::<Unit>().expect("a unit").borrow_mut();
            Ok(Value::Int(tu.id(Cursor::Unit).0.into()))
        }),
    ));
    entries.push((
        "diagnostics",
        native("diagnostics", |i, a| {
            let u = unit(i, &a)?;
            let tu = u.downcast_ref::<Unit>().expect("a unit").borrow();
            let out = tu
                .diagnostics
                .iter()
                .map(|d| {
                    Value::tuple(vec![
                        Value::Int(d.severity.into()),
                        Value::str(&d.message),
                        location_value(&tu, d.location),
                    ])
                })
                .collect();
            Ok(Value::list(out))
        }),
    ));
    entries.push(on_cursor("kind", |tu, c| {
        Value::Int(tu.kind(c).value().into())
    }));
    entries.push(on_cursor("spelling", |tu, c| Value::str(tu.spelling(c))));
    entries.push(on_cursor("location", |tu, c| {
        let l = tu.cursor_location(c);
        location_value(tu, l)
    }));
    entries.push(on_cursor("children", |tu, c| {
        let cs = tu.children(c);
        cursors_value(tu, cs)
    }));
    entries.push(on_cursor("semantic_parent", |tu, c| {
        let p = tu.semantic_parent(c);
        cursor_value(tu, p)
    }));
    entries.push(on_cursor("lexical_parent", |tu, c| {
        let p = tu.lexical_parent(c);
        cursor_value(tu, p)
    }));
    entries.push(on_cursor("definition", |tu, c| {
        let d = tu.definition(c);
        cursor_value(tu, d)
    }));
    entries.push(on_cursor("referenced", |tu, c| {
        let r = tu.referenced(c);
        cursor_value(tu, r)
    }));
    entries.push(on_cursor("cursor_type", |tu, c| {
        type_value(tu.cursor_type(c))
    }));
    entries.push(on_cursor("underlying_typedef_type", |tu, c| {
        type_value(tu.underlying_typedef_type(c))
    }));
    entries.push(on_cursor("enum_type", |tu, c| type_value(tu.enum_type(c))));
    entries.push(on_cursor("enum_value", |tu, c| match tu.enum_value(c) {
        Some(v) => Value::Int(v),
        None => Value::None,
    }));
    entries.push(on_cursor("cursor_template_arguments", |tu, c| {
        arguments_value(tu.cursor_template_arguments(c))
    }));
    entries.push(on_cursor("field_offset", |tu, c| {
        Value::Int(tu.field_offset(c).into())
    }));
    entries.push(on_type("type_kind", |tu, t| {
        Value::Int(tu.type_kind(t).value().into())
    }));
    entries.push(on_type("type_spelling", |tu, t| {
        Value::str(tu.type_spelling(t))
    }));
    entries.push(on_type("canonical_spelling", |tu, t| {
        Value::str(tu.canonical_spelling(t))
    }));
    entries.push(on_type("canonical", |tu, t| {
        Value::Int(tu.canonical_type(t).0.into())
    }));
    entries.push(on_type("is_const", |tu, t| Value::Bool(tu.is_const(t))));
    entries.push(on_type("type_declaration", |tu, t| {
        let d = tu.type_declaration(t);
        cursor_value(tu, d)
    }));
    entries.push(on_type("type_template_arguments", |tu, t| {
        arguments_value(tu.type_template_arguments(t))
    }));
    entries.push(on_type("size", |tu, t| Value::Int(tu.type_size(t).into())));
    entries.push(on_type("align", |tu, t| {
        Value::Int(tu.type_align(t).into())
    }));
    entries.push(on_type("element_type", |tu, t| {
        type_value(tu.element_type(t))
    }));
    entries.push(on_type("array_size", |tu, t| {
        Value::Int(tu.array_size(t).into())
    }));
    entries.push(on_type("pointee", |tu, t| type_value(tu.pointee(t))));
    entries.push(on_type("result_type", |tu, t| {
        type_value(tu.result_type(t))
    }));
    entries.push(on_type("fields", |tu, t| {
        let cs = tu.fields(t);
        cursors_value(tu, cs)
    }));
    entries.push(on_type("bases", |tu, t| {
        let cs = tu.bases_of(t);
        cursors_value(tu, cs)
    }));
    module_of("_cindex", entries)
}
