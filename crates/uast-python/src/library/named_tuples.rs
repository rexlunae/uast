//! Named tuples: tuples whose elements also have names, as
//! `sys.version_info`, `os.stat` results and `collections.namedtuple`'s
//! give them. Only `namedtuple`'s kinds have `_fields`, `_asdict` and
//! `_replace`, and a type of their own.

use crate::library::helpers::{Outcome, fail, text};
use crate::library::hidden_member::HiddenMember;
use crate::library::named_tuple_arguments::Signature;
pub(crate) use crate::library::named_tuple_shape::Shape;
use crate::library::python_host::PythonHost;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use uast_eval::{Arguments, Class, ErrorKind, Exception, Interpreter, Map, Native, Value};

/// The function that made a named tuple's kind, for `namedtuple`'s.
type Factory = Option<Rc<Native>>;

/// A named tuple, held weakly, with its shape and the function that made
/// its kind.
type Entry = (Weak<[Value]>, Rc<Shape>, Factory);

/// Tuples with named members, found by the tuple itself: a tuple of the
/// same elements made elsewhere has none, as in Python, and slicing or
/// adding one gives a plain tuple.
#[derive(Default)]
pub(crate) struct NamedTuples {
    /// By the address of the tuple's elements, which stays the tuple's
    /// while it lives; the tuple itself is held weakly, so a named tuple
    /// lives no longer than it would otherwise.
    /// With each, the function that made its kind, for `namedtuple`'s:
    /// held as long as one of its tuples lives, as Python's type is.
    tuples: HashMap<usize, Entry>,
    /// How many there were when those no longer alive were last let go.
    kept: usize,
}

impl NamedTuples {
    /// A tuple of `items`, named as `shape` says; `factory` is the function
    /// that made it, for `namedtuple`'s kinds.
    pub(crate) fn make(
        &mut self,
        items: Vec<Value>,
        shape: Rc<Shape>,
        factory: Option<Rc<Native>>,
    ) -> Value {
        let tuple: Rc<[Value]> = items.into();
        if self.tuples.len() >= 2 * self.kept.max(64) {
            self.tuples.retain(|_, (t, _, _)| t.strong_count() > 0);
            self.kept = self.tuples.len();
        }
        self.tuples
            .insert(address(&tuple), (Rc::downgrade(&tuple), shape, factory));
        Value::Tuple(tuple)
    }

    /// Lets go of the tuples that are no longer alive, and with each of
    /// the reference to its type that was held for it.
    pub(crate) fn forget_dead(&mut self) {
        self.tuples.retain(|_, (t, _, _)| t.strong_count() > 0);
        self.kept = self.tuples.len();
    }

    /// Lets go, in one pass, of every tuple of the types among `kinds`,
    /// which the collector found nothing reaches: they are as unreachable
    /// as their types, and the references held for them are all that
    /// keeps the types.
    pub(crate) fn forget_types(&mut self, kinds: &[Rc<Native>]) {
        let gone: HashSet<usize> = kinds
            .iter()
            .filter(|kind| is_type(kind))
            .map(|kind| Rc::as_ptr(kind).cast::<()>() as usize)
            .collect();
        if gone.is_empty() {
            return;
        }
        self.tuples.retain(|_, (_, _, of)| {
            !matches!(of, Some(of) if gone.contains(&(Rc::as_ptr(of).cast::<()>() as usize)))
        });
    }

    /// The type of `tuple`, when it is a named tuple of a type
    /// `namedtuple` made: the reference this table holds for it.
    pub(crate) fn kind(&self, tuple: &Rc<[Value]>) -> Option<Rc<Native>> {
        let (held, _, kind) = self.tuples.get(&address(tuple))?;
        let kind = kind.as_ref()?;
        // The address may be another's, of a tuple since let go.
        held.ptr_eq(&Rc::downgrade(tuple)).then(|| kind.clone())
    }

    /// The shape of `tuple` and the function that made its kind, when it is
    /// a named tuple.
    pub(crate) fn entry(&self, tuple: &Rc<[Value]>) -> Option<(Rc<Shape>, Factory)> {
        let (held, shape, factory) = self.tuples.get(&address(tuple))?;
        // The address may be another's, of a tuple since let go.
        let held = held.upgrade()?;
        Rc::ptr_eq(&held, tuple).then(|| (shape.clone(), factory.clone()))
    }

    /// The shape of `tuple`, when it is a named tuple.
    pub(crate) fn shape(&self, tuple: &Rc<[Value]>) -> Option<Rc<Shape>> {
        self.entry(tuple).map(|(shape, _)| shape)
    }

    /// The member `name` of `tuple`, when it is a named tuple with one.
    pub(crate) fn member(&self, tuple: &Rc<[Value]>, name: &str) -> Option<Value> {
        let (shape, factory) = self.entry(tuple)?;
        if let Some((_, v)) = shape.extra.iter().find(|(n, _)| &**n == name) {
            return Some(v.clone());
        }
        let at = shape.fields.iter().position(|f| &**f == name);
        // The library's own (a version, a stat result) have no more.
        let Some(factory) = factory else {
            return at.and_then(|at| tuple.get(at).cloned());
        };
        // A field read through the property the type was made with is
        // the element at its place.
        if let Some(at) = at
            && made_field(&factory, name, at)
        {
            return tuple.get(at).cloned();
        }
        // What the type has under the name, its own or what the program
        // gave it, as an object reads its class's members: a function
        // binds to the tuple, a class method to the type, and a property
        // is read with the tuple (see `of_type`).
        let receiver = Value::Tuple(tuple.clone());
        if let Some(own) = type_member(&factory, name) {
            let bound_to = match &own {
                Value::Function(_) => Some(receiver),
                Value::Native(native) if native.binds_class => Some(Value::Native(factory.clone())),
                Value::Native(native) if native.binds => Some(receiver),
                _ => None,
            };
            return Some(match bound_to {
                Some(receiver) => Value::Method(Rc::new(uast_eval::BoundMethod {
                    receiver,
                    function: own,
                })),
                None => own,
            });
        }
        crate::library::named_tuple_methods::of_tuple(&receiver, &factory, name)
    }

    /// Whether the member `name` of `tuple` is one its type has (what an
    /// object reads from its class, a property among them), rather than
    /// one of its elements or a value of the library's own.
    pub(crate) fn of_type(&self, tuple: &Rc<[Value]>, name: &str) -> bool {
        let Some((shape, Some(factory))) = self.entry(tuple) else {
            return false;
        };
        if shape.extra.iter().any(|(n, _)| &**n == name) {
            return false;
        }
        match shape.fields.iter().position(|f| &**f == name) {
            Some(at) => !made_field(&factory, name, at),
            None => true,
        }
    }
}

/// What the named tuple type `factory` has under `name` that its tuples
/// read: what it was made with and what the program gave it, but for the
/// interpreter's own (`$`) and what only the type itself has.
fn type_member(factory: &Native, name: &str) -> Option<Value> {
    if name.starts_with('$') || matches!(name, "__mro_entries__" | "__name__" | "__qualname__") {
        return None;
    }
    factory.fields.borrow().get_str(name)
}

/// Whether the type `factory` still has under `name` the property it was
/// made with for its field at `at`.
fn made_field(factory: &Native, name: &str, at: usize) -> bool {
    let members = factory.fields.borrow();
    let (Some(now), Some(Value::Tuple(made))) = (
        members.get_str(name),
        members.get_str(HiddenMember::Fields.key()),
    ) else {
        return false;
    };
    made.get(at).is_some_and(|made| made.same(&now))
}

fn address(tuple: &Rc<[Value]>) -> usize {
    Rc::as_ptr(tuple).cast::<Value>() as usize
}

/// A named tuple of `items`, made through the running host.
pub(crate) fn make(
    i: &mut Interpreter,
    items: Vec<Value>,
    shape: Rc<Shape>,
    factory: Option<Rc<Native>>,
) -> Outcome {
    match i.host_as::<PythonHost>() {
        Some(host) => Ok(host.named.make(items, shape, factory)),
        None => Err(fail(
            i,
            ErrorKind::Type,
            "named tuples need the Python host",
        )),
    }
}

/// `collections.namedtuple(typename, field_names, *, defaults=None)`: the
/// function that makes tuples of that kind from positional or keyword
/// arguments.
pub(crate) fn namedtuple(i: &mut Interpreter, a: Arguments) -> Outcome {
    let Some(typename) = a.get(0, "typename").cloned() else {
        return Err(fail(i, ErrorKind::Type, "missing argument typename"));
    };
    let typename = text(i, &typename)?;
    let Some(names) = a.get(1, "field_names").cloned() else {
        return Err(fail(i, ErrorKind::Type, "missing argument field_names"));
    };
    let fields: Vec<Rc<str>> = match &names {
        Value::Str(s) => s
            .replace(',', " ")
            .split_whitespace()
            .map(Rc::from)
            .collect(),
        other => {
            let mut out = vec![];
            for v in i.elements(other)? {
                out.push(text(i, &v)?);
            }
            out
        }
    };
    let fields = checked_fields(
        i,
        &typename,
        fields,
        a.keyword("rename").is_some_and(Value::truthy),
    )?;
    let defaults = match a.keyword("defaults") {
        None | Some(Value::None) => vec![],
        Some(d) => i.elements(&d.clone())?,
    };
    if defaults.len() > fields.len() {
        return Err(fail(
            i,
            ErrorKind::Type,
            "got more default values than field names",
        ));
    }
    // The module the type says it is of: `module` when it is given, else
    // the module that made it, as CPython says, which a pickle finds the
    // type in again.
    let module = match a.keyword("module") {
        Some(module) if !matches!(module, Value::None) => module.clone(),
        _ => caller_module(i),
    };
    let field_values = Value::tuple(fields.iter().map(|f| Value::Str(f.clone())).collect());
    // The defaults as `_field_defaults` shows them (a map a program may
    // change), and as the type's own constructor keeps them, for the class
    // the type stands for as a base.
    let mut field_defaults = Map::data();
    let mut kept_defaults = Map::data();
    for (f, d) in fields[fields.len() - defaults.len()..]
        .iter()
        .zip(&defaults)
    {
        field_defaults.insert_str(f, d.clone());
        kept_defaults.insert_str(f, d.clone());
    }
    let kept_defaults = Value::map(kept_defaults);
    let shape = Rc::new(Shape {
        name: typename.clone(),
        fields: fields.into(),
        extra: vec![],
    });
    // The function knows itself weakly, to give its tuples (which hold it).
    let itself: Rc<RefCell<Option<Weak<Native>>>> = Rc::default();
    let known = itself.clone();
    // The defaults are the program's values, and one of them may hold the
    // type: each function that needs them holds them where the collector
    // sees them.
    let defaults = Value::tuple(defaults);
    let shaped = shape.clone();
    let factory = Native::holding(&typename, defaults.clone(), move |i, defaults, mut a| {
        let factory = known.borrow().as_ref().and_then(Weak::upgrade);
        // A call of the type runs its `__new__` and then its `__init__`
        // as CPython's does: what the program gave it in place of what it
        // was made with, or tuple's when it deleted its own.
        let (new, init) = match &factory {
            Some(kind) => (
                constructor(i, kind)?,
                kind.fields.borrow().get_str("__init__"),
            ),
            None => (None, None),
        };
        // What is made may be of a class deriving from the type when the
        // program gave the type its own `__new__`: its class's `__init__`
        // runs then.
        let given = (new.is_some() || init.is_some()).then(|| a.clone());
        let made = match (new, &factory) {
            (Some(new), Some(kind)) => {
                a.positional.insert(0, Value::Native(kind.clone()));
                i.call(&new, a)?
            }
            _ => {
                let signature = Signature {
                    of: &shape.name,
                    function: "__new__",
                    taken: 1,
                    names: &shape.fields,
                    defaults: held(defaults),
                };
                let items = signature.bind(i, a)?;
                make(i, items, shape.clone(), factory.clone())?
            }
        };
        let initialized = match (&made, &factory) {
            (Value::Tuple(_), Some(kind)) => {
                init.is_some() && factory_of(i, &made).is_some_and(|f| Rc::ptr_eq(&f, kind))
            }
            (Value::Object(o), Some(kind)) => {
                derives_from_type(&Value::Class(o.class.clone()), kind)
            }
            _ => false,
        };
        if let (true, Some(given)) = (initialized, given) {
            let init = i.member(&made, "__init__")?;
            let returned = i.call(&init, given)?;
            if !matches!(returned, Value::None) {
                let got = crate::library::sys_module::class_name(i, &returned);
                let message = format!("__init__() should return None, not '{got}'");
                return Err(fail(i, ErrorKind::Type, message));
            }
        }
        Ok(made)
    });
    if let Value::Native(n) = &factory {
        itself.replace(Some(Rc::downgrade(n)));
        let mut members = n.fields.borrow_mut();
        let kept: Rc<dyn Any> = shaped.clone();
        members.insert_str(HiddenMember::NamedTuple.key(), Value::Opaque(kept));
        members.insert_str("_fields", field_values.clone());
        // What a class pattern takes by place, and what CPython's class
        // says of itself.
        members.insert_str("__match_args__", field_values.clone());
        members.insert_str("__slots__", Value::tuple(vec![]));
        let listed: Vec<&str> = shaped.fields.iter().map(|field| &**field).collect();
        // As CPython writes the arguments: one alone is followed by a comma.
        let comma = if listed.len() == 1 { "," } else { "" };
        let doc = format!("{typename}({}{comma})", listed.join(", "));
        members.insert_str("__doc__", Value::str(&doc));
        members.insert_str("__module__", module);
        let properties: Vec<Value> = (0..shaped.fields.len())
            .map(crate::library::named_tuple_types::field)
            .collect();
        for (field, property) in shaped.fields.iter().zip(&properties) {
            members.insert_str(field, property.clone());
        }
        // The properties it was made with, by place, to know a field the
        // program has not replaced.
        members.insert_str(HiddenMember::Fields.key(), Value::tuple(properties));
        let field_defaults = Value::map(field_defaults);
        members.insert_str("_field_defaults", field_defaults.clone());
        // As a base (`class P(namedtuple("P", "x y")):`), the type stands
        // for a class deriving from tuple with the same fields, which the
        // class can add to and whose `__new__` it can call through super.
        // It is made once, and kept as the type's `$base`, so that every
        // class deriving from the type shares it, and isinstance and
        // issubclass count them as the type's.
        let name = Value::Str(typename.clone());
        let base_of = Rc::downgrade(n);
        members.insert_str(
            "__mro_entries__",
            Native::holding(
                "__mro_entries__",
                kept_defaults,
                move |i, kept_defaults, _| {
                    let factory = base_of.upgrade();
                    if let Some(base) = factory
                        .as_ref()
                        .and_then(|f| f.fields.borrow().get_str(HiddenMember::Base.key()))
                    {
                        return Ok(Value::tuple(vec![base]));
                    }
                    let collections = i.import("collections")?;
                    let make = i.member(&collections, "_namedtuple_base")?;
                    let class = i.call(
                        &make,
                        Arguments::new(vec![
                            name.clone(),
                            field_values.clone(),
                            kept_defaults.clone(),
                        ]),
                    )?;
                    if let Some(factory) = factory {
                        if let Value::Class(base) = &class {
                            caught_up(&factory, base);
                        }
                        factory
                            .fields
                            .borrow_mut()
                            .insert_str(HiddenMember::Base.key(), class.clone());
                    }
                    Ok(Value::tuple(vec![class]))
                },
            ),
        );
        // Its `__new__` needs the names and the defaults, not the type:
        // the class it makes a tuple of is the one it is given. It is
        // named as CPython names it, in the module CPython makes it in.
        let new = Native::holding("__new__", defaults, move |i, defaults, a| {
            crate::library::named_tuple_types::new(i, &shaped, held(defaults), a)
        });
        if let Value::Native(new) = &new {
            let mut names = new.fields.borrow_mut();
            names.insert_str("__module__", Value::str(format!("namedtuple_{typename}")));
            names.insert_str("__qualname__", Value::str(format!("{typename}.__new__")));
            names.insert_str(
                "__doc__",
                Value::str(format!("Create new instance of {doc}")),
            );
        }
        members.insert_str("__new__", new.clone());
        members.insert_str(HiddenMember::New.key(), new);
    }
    Ok(factory)
}

/// The defaults a function of a named tuple type holds, which are kept as
/// a tuple.
fn held(defaults: &Value) -> &[Value] {
    match defaults {
        Value::Tuple(defaults) => defaults,
        _ => &[],
    }
}

/// Python's keywords, which no field may be named.
const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

fn identifier(name: &str) -> bool {
    crate::library::helpers::identifier(name) && !KEYWORDS.contains(&name)
}

/// `fields` as `namedtuple` takes them: each an identifier, not a keyword,
/// not starting with `_`, and not given twice. With `rename`, a field that
/// is not is named `_` and its position instead, as Python does.
fn checked_fields(
    i: &mut Interpreter,
    typename: &str,
    fields: Vec<Rc<str>>,
    rename: bool,
) -> Result<Vec<Rc<str>>, uast_eval::Exception> {
    if !identifier(typename) {
        return Err(fail(
            i,
            ErrorKind::Value,
            format!("Type names and field names must be valid identifiers: '{typename}'"),
        ));
    }
    let mut out: Vec<Rc<str>> = Vec::with_capacity(fields.len());
    for (at, field) in fields.into_iter().enumerate() {
        let bad = !identifier(&field) || field.starts_with('_') || out.contains(&field);
        if bad && rename {
            out.push(format!("_{at}").into());
            continue;
        }
        if !identifier(&field) {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Type names and field names must be valid identifiers: '{field}'"),
            ));
        }
        if field.starts_with('_') {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Field names cannot start with an underscore: '{field}'"),
            ));
        }
        if out.contains(&field) {
            return Err(fail(
                i,
                ErrorKind::Value,
                format!("Encountered duplicate field name: '{field}'"),
            ));
        }
        out.push(field);
    }
    Ok(out)
}

/// The name of the module whose code is running: `__name__` in its
/// namespace, or `__main__`.
fn caller_module(i: &mut Interpreter) -> Value {
    let name = match i.module_namespace() {
        Some(Value::Map(names)) => names.borrow().get_str("__name__"),
        _ => None,
    };
    match name {
        Some(name @ Value::Str(_)) => name,
        _ => Value::str("__main__"),
    }
}

/// The function that made `v`, when `v` is a named tuple of a kind
/// `collections.namedtuple` made: its type.
pub(crate) fn factory_of(i: &mut Interpreter, v: &Value) -> Option<Rc<Native>> {
    let Value::Tuple(t) = v else { return None };
    i.host_as::<PythonHost>()?.named.entry(t)?.1
}

/// Whether `v` is a named tuple of the kind `class` makes (or one of the
/// kinds, for a tuple of classes).
pub(crate) fn instance_of(i: &mut Interpreter, v: &Value, class: &Value) -> bool {
    match class {
        Value::Tuple(classes) => classes.iter().any(|c| instance_of(i, v, c)),
        Value::Native(n) => {
            factory_of(i, v).is_some_and(|f| Rc::ptr_eq(&f, n))
                || matches!(v, Value::Object(o) if derives_from_type(&Value::Class(o.class.clone()), n))
        }
        _ => false,
    }
}

/// What the named tuple type `kind` is made to run in place of the
/// `__new__` it was made with: what the program gave it, read through the
/// type as a class method binds to it, or tuple's when it deleted its
/// own. None while it has its own.
fn constructor(i: &mut Interpreter, kind: &Rc<Native>) -> Result<Option<Value>, Exception> {
    let (now, made) = {
        let fields = kind.fields.borrow();
        (
            fields.get_str("__new__"),
            fields.get_str(HiddenMember::New.key()),
        )
    };
    match (now, made) {
        (Some(now), Some(made)) if now.same(&made) => Ok(None),
        (Some(_), _) => i.member(&Value::Native(kind.clone()), "__new__").map(Some),
        (None, _) => {
            let Some(tuple) = crate::library::named_tuple_types::own_tuple(i) else {
                return Err(fail(i, ErrorKind::Type, "tuple is not known"));
            };
            i.member(&tuple, "__new__").map(Some)
        }
    }
}

/// Tells the class the named tuple type `kind` stands for as a base, when
/// it has made one, of the member `name` the program set on the type to
/// `value`, or deleted (`None`): classes deriving from the type read its
/// members as they are now, as CPython's do.
pub(crate) fn changed(kind: &Native, name: &str, value: Option<&Value>) {
    if name.starts_with('$') || name == "__mro_entries__" {
        return;
    }
    let base = kind
        .fields
        .try_borrow()
        .ok()
        .and_then(|f| f.get_str(HiddenMember::Base.key()));
    let Some(Value::Class(base)) = base else {
        return;
    };
    let mut members = base.members.borrow_mut();
    match value {
        Some(value) => members.insert_str(name, value.clone()),
        None => {
            members.remove(&Value::str(name)).ok();
        }
    }
}

/// Makes `base`, the class the named tuple type `kind` first stands for as
/// a base, what the type is now: what the program deleted from the type
/// the class does not have, and what it set on it the class has.
fn caught_up(kind: &Native, base: &Class) {
    let made: Vec<Rc<str>> = shape_of(kind)
        .map(|s| s.fields.to_vec())
        .unwrap_or_default();
    let fields = kind.fields.borrow();
    let mut members = base.members.borrow_mut();
    let given = [
        "_fields",
        "_field_defaults",
        "__slots__",
        "__match_args__",
        "__doc__",
        "__new__",
    ];
    for name in made.iter().map(|f| &**f).chain(given) {
        if !fields.has_str(name) {
            members.remove(&Value::str(name)).ok();
        }
    }
    for (key, value) in fields.iter() {
        let Value::Str(name) = key else {
            continue;
        };
        if name.starts_with('$') || &**name == "__mro_entries__" {
            continue;
        }
        // The class has its own of what the type was made with.
        let unchanged = match made.iter().position(|f| f == name) {
            Some(at) => made_field(kind, name, at),
            None => {
                &**name == "__new__"
                    && fields
                        .get_str(HiddenMember::New.key())
                        .is_some_and(|m| m.same(value))
            }
        };
        if !unchanged {
            members.insert_str(name, value.clone());
        }
    }
}

/// The names of the tuples the named tuple type `n` makes.
pub(crate) fn shape_of(n: &Native) -> Option<Rc<Shape>> {
    let Value::Opaque(kept) = n
        .fields
        .try_borrow()
        .ok()?
        .get_str(HiddenMember::NamedTuple.key())?
    else {
        return None;
    };
    kept.downcast::<Shape>().ok()
}

/// Whether the function `n` is a named tuple type, which has the name the
/// program gave it: one called `type` or `int` is not Python's own.
pub(crate) fn is_type(n: &Native) -> bool {
    n.fields
        .try_borrow()
        .is_ok_and(|fields| fields.has_str(HiddenMember::NamedTuple.key()))
}

/// Whether `class` derives from the named tuple type `n`, through the class
/// the type stood for as a base.
pub(crate) fn derives_from_type(class: &Value, n: &Native) -> bool {
    match (class, n.fields.borrow().get_str(HiddenMember::Base.key())) {
        (Value::Class(c), Some(Value::Class(base))) => c.derives(&base),
        _ => false,
    }
}
