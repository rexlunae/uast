//! The program's own types: structs, enums, impls and traits, made when
//! the program's items run.

use crate::class_kind::ClassKind;
use crate::library::compare::{clone_value, compare, equal};
use crate::library::helpers::*;
use crate::library::values::UnknownDefault;
use std::cell::RefCell;
use std::rc::Rc;
use uast_eval::{Arguments, Class, Interpreter, Map, Native, Value};

/// A trait the program declares: its name and default methods.
pub struct TraitValue {
    pub name: String,
    pub defaults: RefCell<Map>,
}

fn strings(v: &Value) -> Vec<String> {
    match deref(v) {
        Value::Tuple(t) => t.iter().filter_map(text).collect(),
        Value::List(l) => l.borrow().iter().filter_map(text).collect(),
        _ => vec![],
    }
}

/// A class for a struct or variant: its kind, fields and the members
/// every Rust type here has (structural `==` and order, `clone`).
fn class(
    name: &str,
    base: Option<Rc<Class>>,
    kind: ClassKind,
    fields: Vec<String>,
    types: Vec<String>,
) -> Rc<Class> {
    let class = Rc::new(Class {
        name: Rc::from(name),
        bases: base.clone().into_iter().collect(),
        members: RefCell::new(Map::new()),
        constructor: Rc::from("$init"),
        resolution: Default::default(),
    });
    {
        let mut m = class.members.borrow_mut();
        kind.mark(&mut m);
        m.insert_str(
            "$fields",
            Value::tuple(fields.iter().map(Value::str).collect()),
        );
        m.insert_str(
            "$types",
            Value::tuple(types.iter().map(Value::str).collect()),
        );
        if kind == ClassKind::Tuple {
            let count = fields.len();
            m.insert_str(
                "$init",
                Native::value("$init", move |i, a| {
                    let object = arg(&a, 0);
                    if a.positional.len() != count + 1 {
                        return Err(wrong(
                            i,
                            format!("{} fields given for {count}", a.positional.len() - 1),
                        ));
                    }
                    if let Value::Object(o) = &object {
                        let mut f = o.fields.borrow_mut();
                        for (at, v) in a.positional[1..].iter().enumerate() {
                            f.insert_str(&at.to_string(), v.clone());
                        }
                    }
                    Ok(Value::None)
                }),
            );
        }
    }
    if base.is_none() {
        add_derived(&class);
    }
    class
}

/// The members `#[derive]` would give: comparison and `clone`, which the
/// program's own impls replace.
fn add_derived(class: &Rc<Class>) {
    let mut m = class.members.borrow_mut();
    for (name, op) in [
        ("eq", "=="),
        ("ne", "!="),
        ("lt", "<"),
        ("le", "<="),
        ("gt", ">"),
        ("ge", ">="),
    ] {
        m.insert_str(
            name,
            Native::method(name, move |i, a| {
                let (x, y) = (arg(&a, 0), arg(&a, 1));
                Ok(Value::Bool(match op {
                    "==" => equal(i, &x, &y)?,
                    "!=" => !equal(i, &x, &y)?,
                    _ => {
                        let order = compare(i, &x, &y)?;
                        match op {
                            "<" => order.is_lt(),
                            "<=" => order.is_le(),
                            ">" => order.is_gt(),
                            _ => order.is_ge(),
                        }
                    }
                }))
            }),
        );
    }
    m.insert_str(
        "clone",
        Native::method("clone", |i, a| clone_value(i, &arg(&a, 0))),
    );
    m.insert_str(
        "default",
        Native::value("default", |i, a| {
            let _ = a;
            Err(wrong(i, "default of a type without a Default impl"))
        }),
    );
}

/// The kind the lowering passed for a struct or variant.
fn class_kind(i: &mut Interpreter, v: &Value) -> Result<ClassKind, uast_eval::Exception> {
    let name = text(v).unwrap_or_default();
    ClassKind::from_name(&name).ok_or_else(|| wrong(i, format!("a struct of the kind {name:?}")))
}

/// `$struct_type(name, kind, fields, types)`: a struct's class, or for a
/// unit struct its one value.
pub(crate) fn struct_type(i: &mut Interpreter, a: Arguments) -> Outcome {
    let name = text(&arg(&a, 0)).unwrap_or_default();
    let kind = class_kind(i, &arg(&a, 1))?;
    let fields = strings(&arg(&a, 2));
    let types = strings(&arg(&a, 3));
    let c = class(&name, None, kind, fields.clone(), types.clone());
    // `Default::default()` field by field, as `#[derive(Default)]` makes.
    let defaults = types.clone();
    let names = fields.clone();
    let made = c.clone();
    c.members.borrow_mut().insert_str(
        "default",
        Native::value("default", move |i, _| {
            let object = i.allocate(&made);
            for (field, ty) in names.iter().zip(&defaults) {
                let value = crate::library::numbers::default_of(i, ty)?;
                set_field(i, &object, field, value)?;
            }
            Ok(object)
        }),
    );
    Ok(if kind == ClassKind::Unit {
        i.allocate(&c)
    } else {
        Value::Class(c)
    })
}

/// `$enum_type(name, variants)`: an enum's class, whose members are its
/// variants: a class for each that holds fields, the one value of each
/// that does not.
pub(crate) fn enum_type(i: &mut Interpreter, a: Arguments) -> Outcome {
    let name = text(&arg(&a, 0)).unwrap_or_default();
    let e = class(&name, None, ClassKind::Enum, vec![], vec![]);
    let Value::Tuple(variants) = arg(&a, 1) else {
        return Err(wrong(i, "an enum without variants"));
    };
    let mut names = vec![];
    let mut next_discriminant: i128 = 0;
    for (index, v) in variants.iter().enumerate() {
        let Value::Tuple(parts) = v else { continue };
        let vname = text(&parts[0]).unwrap_or_default();
        let kind = class_kind(i, &parts[1])?;
        let fields = strings(&parts[2]);
        let types = strings(&parts[3]);
        let discriminant = match &parts[4] {
            Value::Int(n) => *n,
            _ => next_discriminant,
        };
        next_discriminant = discriminant + 1;
        let c = class(&vname, Some(e.clone()), kind, fields, types);
        c.members
            .borrow_mut()
            .insert_str("$index", Value::Int(index as i128));
        c.members
            .borrow_mut()
            .insert_str("$discriminant", Value::Int(discriminant));
        let value = if kind == ClassKind::Unit {
            i.allocate(&c)
        } else {
            Value::Class(c)
        };
        e.members.borrow_mut().insert_str(&vname, value);
        names.push(Value::str(&vname));
    }
    e.members
        .borrow_mut()
        .insert_str("$variants", Value::tuple(names));
    Ok(Value::Class(e))
}

/// The name a type written in an impl is registered under: `Vec<T>` is
/// `Vec`, `&str` is `str`, `[T]` is `slice`.
pub(crate) fn registered_name(written: &str) -> String {
    let w = written
        .trim()
        .trim_start_matches('&')
        .trim_start_matches("mut ")
        .trim();
    if w.starts_with('[') {
        return "slice".into();
    }
    if w.starts_with('(') {
        // `()` is no tuple when the program runs, but nothing.
        if w.chars().filter(|c| !c.is_whitespace()).eq("()".chars()) {
            return "()".into();
        }
        return "tuple".into();
    }
    let w = w.split('<').next().unwrap_or(w);
    w.rsplit("::").next().unwrap_or(w).trim().to_string()
}

/// `$impl(type, written, trait, members)`: adds the methods of an impl
/// to the type's class, or for a standard type to the host's table.
pub(crate) fn implement(i: &mut Interpreter, a: Arguments) -> Outcome {
    let target = deref(&arg(&a, 0));
    let written = text(&arg(&a, 1)).unwrap_or_default();
    let trait_name = text(&arg(&a, 2));
    let Value::Map(members) = arg(&a, 3) else {
        return Err(wrong(i, "an impl without members"));
    };
    let mut entries: Vec<(String, Value)> = members
        .borrow()
        .iter()
        .filter_map(|(k, v)| text(k).map(|k| (k, v.clone())))
        .collect();
    // A trait's default methods the impl does not write.
    if let Some(trait_name) = &trait_name {
        let short = registered_name(trait_name);
        let defaults = host(i).traits.get(&short).cloned();
        if let Some(defaults) = defaults
            && let Some(t) = defaults.opaque::<TraitValue>()
        {
            for (k, v) in t.defaults.borrow().iter() {
                if let Some(k) = text(k)
                    && !entries.iter().any(|(e, _)| *e == k)
                {
                    entries.push((k, v.clone()));
                }
            }
        }
    }
    let entries: Vec<(String, Value)> = entries
        .into_iter()
        .map(|(k, v)| (k, associated(v)))
        .collect();
    let class = match &target {
        Value::Class(c) => Some(c.clone()),
        Value::Object(o) => Some(o.class.clone()),
        _ => None,
    };
    let trait_short = trait_name.as_deref().map(registered_name);
    match class {
        Some(class) => {
            let mut m = class.members.borrow_mut();
            for (k, v) in entries {
                if let Some(t) = &trait_short {
                    m.insert_str(&format!("{t}::{k}"), v.clone());
                    // `fmt` of Display and of Debug are both `fmt`: the
                    // plain name is Display's.
                    if k == "fmt" && t != "Display" {
                        continue;
                    }
                }
                m.insert_str(&k, v);
            }
        }
        None => {
            let key = if written == "*" {
                "*".to_string()
            } else {
                registered_name(&written)
            };
            let table = host(i).impls.entry(key).or_default();
            for (k, v) in entries {
                if let Some(t) = &trait_short {
                    table.insert_str(&format!("{t}::{k}"), v.clone());
                }
                table.insert_str(&k, v);
            }
        }
    }
    Ok(Value::None)
}

/// A function of an impl that takes no `self` does not bind to the value
/// it is read through.
fn associated(v: Value) -> Value {
    match &v {
        Value::Function(closure) => {
            let takes_self = closure
                .function()
                .parameters
                .first()
                .is_some_and(|p| p.name == "self");
            if takes_self {
                v
            } else {
                let f = v.clone();
                Native::value(closure.name(), move |i, a| i.call(&f, a))
            }
        }
        _ => v,
    }
}

/// `$trait(name, defaults)`.
pub(crate) fn declare_trait(i: &mut Interpreter, a: Arguments) -> Outcome {
    let name = text(&arg(&a, 0)).unwrap_or_default();
    let defaults = match arg(&a, 1) {
        Value::Map(m) => m.borrow().entries_copy(),
        _ => Map::new(),
    };
    let value = Value::Opaque(Rc::new(TraitValue {
        name: name.clone(),
        defaults: RefCell::new(defaults),
    }));
    host(i).traits.insert(name, value.clone());
    Ok(value)
}

/// `$struct(type, names, values, base)`: a struct or variant with fields.
pub(crate) fn make_struct(i: &mut Interpreter, a: Arguments) -> Outcome {
    let ty = deref(&arg(&a, 0));
    let class = match &ty {
        Value::Class(c) => c.clone(),
        Value::Object(o) => o.class.clone(),
        other => return Err(wrong(i, format!("a struct of a {}", other.kind_name()))),
    };
    let object = i.allocate(&class);
    let base = deref(&arg(&a, 3));
    if let (Value::Object(b), Value::Object(o)) = (&base, &object) {
        let fields: Vec<(Value, Value)> = b
            .fields
            .borrow()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, v) in fields {
            if let Some(k) = text(&k) {
                o.fields.borrow_mut().insert_str(&k, v);
            }
        }
    }
    let names = strings(&arg(&a, 1));
    let values = match arg(&a, 2) {
        Value::Tuple(t) => t.to_vec(),
        _ => vec![],
    };
    // A default of a type not yet known takes the field's.
    let types: Vec<(String, String)> = match (
        class.members.borrow().get_str("$fields"),
        class.members.borrow().get_str("$types"),
    ) {
        (Some(f), Some(t)) => strings(&f).into_iter().zip(strings(&t)).collect(),
        _ => vec![],
    };
    if let Value::Object(o) = &object {
        for (n, v) in names.iter().zip(values) {
            let v = match v.opaque::<UnknownDefault>() {
                Some(_) => match types.iter().find(|(f, _)| f == n) {
                    Some((_, ty)) => crate::library::numbers::default_of(i, ty)?,
                    None => v,
                },
                None => v,
            };
            o.fields.borrow_mut().insert_str(n, v);
        }
    }
    Ok(object)
}

/// `$is(value, type)`: whether a value is of a struct or variant.
pub(crate) fn is(_: &mut Interpreter, a: Arguments) -> Outcome {
    let v = deref(&arg(&a, 0));
    let ty = deref(&arg(&a, 1));
    let Value::Object(o) = &v else {
        return Ok(Value::Bool(false));
    };
    Ok(Value::Bool(match &ty {
        Value::Class(c) => o.class.derives(c),
        Value::Object(other) => Rc::ptr_eq(&o.class, &other.class),
        _ => false,
    }))
}
