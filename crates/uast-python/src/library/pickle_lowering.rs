//! Python values to a pickle graph, for `_pickle.dumps`.

use crate::library::hidden_member::HiddenMember;
use std::collections::HashMap;
use std::rc::Rc;

use uast_core::{AttributeValue, PickleNode};
use uast_eval::{Arguments, ErrorKind, Exception, Interpreter, Value};
use uast_pickle::{PickleGraph, VertexId};

use crate::library::builtins::{callable, is_builtin_type, type_of};
use crate::library::bytes_methods::{buffer_bytes, is_bytearray};
use crate::library::dump_hooks::DumpHooks;
use crate::library::exception_family::ExceptionFamily;
use crate::library::helpers::{Outcome, fail};
use crate::library::match_builtins::unwrapped;
use crate::library::named_tuples;
use crate::library::not_implemented::NotImplemented;
use crate::library::pickle_module::pickle_member;
use crate::library::py_set::PySet;
use crate::library::sys_module::class_name;

/// Python values lowered into the graph a pickle tree is made from: each
/// object one vertex, met again by its identity; strings and bytes one
/// vertex per value, as CPython's interned names are one object.
pub(crate) struct PickleLowering {
    pub(crate) graph: PickleGraph,
    hooks: DumpHooks,
    protocol: i64,
    objects: HashMap<i128, VertexId>,
    texts: HashMap<Rc<str>, VertexId>,
    bytes: HashMap<Rc<[u8]>, VertexId>,
    /// Every value met, alive until the graph is done, so no identity is
    /// reused by a value made while pickling.
    kept: Vec<Value>,
}

impl PickleLowering {
    pub(crate) fn new(hooks: DumpHooks, protocol: i64) -> Self {
        Self {
            graph: PickleGraph::new(),
            hooks,
            protocol,
            objects: HashMap::new(),
            texts: HashMap::new(),
            bytes: HashMap::new(),
            kept: Vec::new(),
        }
    }

    /// The vertex of `value`.
    pub(crate) fn lower(
        &mut self,
        i: &mut Interpreter,
        value: &Value,
    ) -> Result<VertexId, Exception> {
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.lower_value(i, value))
    }

    fn lower_value(&mut self, i: &mut Interpreter, value: &Value) -> Result<VertexId, Exception> {
        if let Some(hook) = self.hooks.persistent_id.clone() {
            let pid = i.call(&hook, Arguments::new(vec![value.clone()]))?;
            if !matches!(pid, Value::None) {
                let pid = self.lower_plain(i, &pid)?;
                return Ok(self.graph.holding(PickleNode::Persistent, vec![pid]));
            }
        }
        self.lower_plain(i, value)
    }

    /// `value`, not asking for a persistent id (a persistent id itself).
    fn lower_plain(&mut self, i: &mut Interpreter, value: &Value) -> Result<VertexId, Exception> {
        match value {
            Value::None => return Ok(self.graph.none()),
            Value::Bool(b) => return Ok(self.graph.boolean(*b)),
            Value::Int(n) => {
                return Ok(match i64::try_from(*n) {
                    Ok(n) => self.graph.int(n),
                    Err(_) => self
                        .graph
                        .int_digits(&n.to_string())
                        .expect("an integer's digits"),
                });
            }
            Value::Float(f) => return Ok(self.graph.float(*f)),
            Value::Str(s) => {
                if let Some(&v) = self.texts.get(s) {
                    return Ok(v);
                }
                let v = self.graph.str(s);
                self.texts.insert(s.clone(), v);
                return Ok(v);
            }
            Value::Bytes(b) => {
                if let Some(&v) = self.bytes.get(b) {
                    return Ok(v);
                }
                let v = self.graph.bytes(b);
                self.bytes.insert(b.clone(), v);
                return Ok(v);
            }
            _ => {}
        }
        let identity = value.identity();
        if let Some(&v) = self.objects.get(&identity) {
            return Ok(v);
        }
        self.kept.push(value.clone());
        match value {
            // A named tuple is made again by its type, as its
            // `__reduce_ex__` says, not written as a plain tuple.
            Value::Tuple(_) if named_tuples::factory_of(i, value).is_some() => {
                self.reduced(i, identity, value)
            }
            Value::Tuple(items) => {
                if items.is_empty() {
                    return Ok(self.graph.holding(PickleNode::Tuple, Vec::new()));
                }
                let v = self.object(identity, PickleNode::Tuple);
                for item in items.iter() {
                    let item = self.lower(i, item)?;
                    self.graph.push_child(v, item);
                }
                Ok(v)
            }
            Value::List(list) => {
                let v = self.object(identity, PickleNode::List);
                // An item may change the list as it is pickled (a hook):
                // the items are read one at a time, as CPython does.
                let mut at = 0;
                loop {
                    let item = list.borrow().get(at).cloned();
                    let Some(item) = item else { break };
                    let item = self.lower(i, &item)?;
                    self.graph.push_child(v, item);
                    at += 1;
                }
                Ok(v)
            }
            Value::Map(map) => {
                let v = self.object(identity, PickleNode::Dict);
                let entries: Vec<(Value, Value)> = map
                    .borrow()
                    .iter()
                    .map(|(k, x)| (k.clone(), x.clone()))
                    .collect();
                for (key, item) in entries {
                    let key = self.lower(i, &key)?;
                    let item = self.lower(i, &item)?;
                    let entry = self.graph.holding(PickleNode::Entry, vec![key, item]);
                    self.graph.push_child(v, entry);
                }
                Ok(v)
            }
            Value::Opaque(_) if value.opaque::<PySet>().is_some_and(|s| !s.view) => {
                let set = value.opaque::<PySet>().expect("a set");
                let kind = if set.frozen {
                    PickleNode::FrozenSet
                } else {
                    PickleNode::Set
                };
                let elements = set.elements.borrow().keys();
                let v = self.object(identity, kind);
                for element in elements {
                    let element = self.lower(i, &element)?;
                    self.graph.push_child(v, element);
                }
                Ok(v)
            }
            _ => self.reduced(i, identity, value),
        }
    }

    /// A vertex of `kind` for the object of `identity`, before its parts.
    fn object(&mut self, identity: i128, kind: PickleNode) -> VertexId {
        let v = self.graph.holding(kind, Vec::new());
        self.objects.insert(identity, v);
        v
    }

    /// A value no opcode holds: made again as its class says.
    fn reduced(
        &mut self,
        i: &mut Interpreter,
        identity: i128,
        value: &Value,
    ) -> Result<VertexId, Exception> {
        if let Some(hook) = self.hooks.reducer_override.clone() {
            let reduced = i.call(&hook, Arguments::new(vec![value.clone()]))?;
            if reduced.opaque::<NotImplemented>().is_none() {
                return self.apply(i, identity, value, &reduced);
            }
        }
        // A bytearray itself, not of a class deriving from it: a value the
        // writer spells as each protocol has it (`bytearray(...)` before 5).
        if let Value::Object(object) = value
            && Value::Class(object.class.clone()).same(&self.hooks.bytearray)
            && let Some(bytes) = buffer_bytes(i, value)?
        {
            let v = self.graph.byte_array(&bytes);
            self.objects.insert(identity, v);
            return Ok(v);
        }
        if let Some(reduce) = self.registered(i, value)? {
            let reduced = i.call(&reduce, Arguments::new(vec![value.clone()]))?;
            return self.apply(i, identity, value, &reduced);
        }
        if self.protocol >= 2
            && let Some(class) = plain_object(value)
        {
            // An object of a class deriving from ModuleType, with no
            // reduction of its own, `object.__reduce_ex__` refuses.
            if let Value::Object(object) = value
                && crate::library::builtins::is_module_object(i, value)
            {
                let kind = crate::library::type_name::of_class(&object.class);
                return Err(fail(
                    i,
                    ErrorKind::Type,
                    format!("cannot pickle '{kind}' object"),
                ));
            }
            return self.plain(i, identity, value, class);
        }
        let reduction = self.hooks.reduction.clone();
        let reduced = i.call(
            &reduction,
            Arguments::new(vec![value.clone(), Value::Int(i128::from(self.protocol))]),
        )?;
        self.apply(i, identity, value, &reduced)
    }

    /// The reduction function registered for exactly the type of `value`,
    /// in the pickler's `dispatch_table` or copyreg's. A function, and a
    /// class whose type is `type` itself, are written as globals whatever
    /// is registered for their types, as CPython's pickler writes them.
    fn registered(
        &mut self,
        i: &mut Interpreter,
        value: &Value,
    ) -> Result<Option<Value>, Exception> {
        let Some(table) = self.hooks.dispatch_table.clone() else {
            return Ok(None);
        };
        let kind = match value {
            Value::Object(object) => Value::Class(object.class.clone()),
            Value::Function(_) => return Ok(None),
            // A class's type is its metaclass, a builtin function's the
            // type of builtin functions.
            other => type_of(i, other),
        };
        if kind.same(&self.hooks.kind) {
            return Ok(None);
        }
        let found = match &table {
            Value::Map(entries) => entries.borrow().get(&kind).ok().flatten(),
            // Some other mapping the pickler was given: it is indexed,
            // and a KeyError says nothing is registered.
            _ => {
                let lookup = pickle_member(i, "_registered")?;
                Some(i.call(&lookup, Arguments::new(vec![table, kind]))?)
            }
        };
        Ok(found.filter(|reduce| !matches!(reduce, Value::None)))
    }

    /// The extension code registered for the global `name` of `module`,
    /// which protocol 2 on writes in place of the two names.
    fn extension_code(
        &mut self,
        i: &mut Interpreter,
        module: &str,
        name: &str,
    ) -> Result<Option<i64>, Exception> {
        if self.protocol < 2 {
            return Ok(None);
        }
        let Some(code_of) = self.hooks.extension_code.clone() else {
            return Ok(None);
        };
        let names = vec![Value::str(module), Value::str(name)];
        match i.call(&code_of, Arguments::new(names))? {
            Value::Int(code) => Ok(i64::try_from(code).ok()),
            _ => Ok(None),
        }
    }

    /// The next batch `iterator` gives, empty when it is exhausted.
    fn batch(&mut self, i: &mut Interpreter, iterator: &Value) -> Result<Vec<Value>, Exception> {
        let batch = self.hooks.batch.clone();
        let items = i.call(&batch, Arguments::new(vec![iterator.clone()]))?;
        i.elements(&items)
    }

    /// An object of a class of the program that says nothing of how it is
    /// pickled: `copyreg.__newobj__(cls)`, then its `__getstate__()` or its
    /// attributes, as `object.__reduce_ex__` gives it.
    fn plain(
        &mut self,
        i: &mut Interpreter,
        identity: i128,
        value: &Value,
        class: Value,
    ) -> Result<VertexId, Exception> {
        let v = self.object(identity, PickleNode::New);
        let class = self.lower(i, &class)?;
        let args = self.graph.holding(PickleNode::Tuple, Vec::new());
        self.graph.push_child(v, class);
        self.graph.push_child(v, args);
        let Value::Object(object) = value else {
            unreachable!("a plain object is an object")
        };
        let state = if object.class.member("__getstate__").is_some() {
            let getstate = i.member(value, "__getstate__")?;
            i.call(&getstate, Arguments::default())?
        } else if object.fields.borrow().is_empty() {
            Value::None
        } else {
            Value::Map(object.fields.clone())
        };
        if !matches!(state, Value::None) {
            let state = self.lower(i, &state)?;
            self.graph.fill(v, PickleNode::Build, vec![state]);
        }
        Ok(v)
    }

    /// The vertex of `value` from what `__reduce_ex__` gave for it: a global
    /// name, or `(callable, args[, state[, items[, pairs[, setter]]]])`.
    fn apply(
        &mut self,
        i: &mut Interpreter,
        identity: i128,
        value: &Value,
        reduced: &Value,
    ) -> Result<VertexId, Exception> {
        let parts = match reduced {
            Value::Str(name) => {
                let module_of = self.hooks.module_of.clone();
                let module = i.call(&module_of, Arguments::new(vec![value.clone()]))?;
                let Value::Str(module) = module else {
                    return Err(pickling_error(i, "a global's module is not a string"));
                };
                // Written only as what loading the pickle would find, as
                // CPython's pickler writes a global.
                let same_global = pickle_member(i, "_same_global")?;
                i.call(
                    &same_global,
                    Arguments::new(vec![
                        value.clone(),
                        Value::Str(module.clone()),
                        Value::Str(name.clone()),
                    ]),
                )?;
                // An extension code is written each time: it is not
                // memoized, as a global's names are.
                if let Some(code) = self.extension_code(i, &module, name)? {
                    return Ok(self.graph.add(
                        PickleNode::Extension,
                        vec![("code".into(), AttributeValue::Integer(code))],
                        Vec::new(),
                    ));
                }
                let v = self.graph.global(&module, name);
                self.objects.insert(identity, v);
                return Ok(v);
            }
            Value::Tuple(parts) if (2..=6).contains(&parts.len()) => parts.clone(),
            Value::Tuple(_) => {
                return Err(pickling_error(
                    i,
                    "tuple returned by __reduce__ must contain 2 through 6 elements",
                ));
            }
            _ => {
                return Err(pickling_error(
                    i,
                    "__reduce__ must return a string or tuple",
                ));
            }
        };
        let part = |n: usize| parts.get(n).filter(|p| !matches!(p, Value::None)).cloned();
        let (callable, args) = (&parts[0], &parts[1]);
        check_reduction(i, &parts)?;
        // A tuple of a class deriving from tuple is taken for what it
        // holds, and saved as its class saves it.
        let Value::Tuple(arguments) = unwrapped(args) else {
            unreachable!("checked to be a tuple")
        };
        // Below protocol 2 there is no NEWOBJ: `copyreg.__newobj__` and
        // `__newobj_ex__` are called as any other callable is.
        let name = match i.member(callable, "__name__") {
            Ok(Value::Str(name)) if self.protocol >= 2 => Some(name),
            _ => None,
        };
        match name.as_deref() {
            Some("__newobj_ex__") => new_ex_arguments(i, &arguments)?,
            Some("__newobj__") => new_arguments(i, value, &arguments)?,
            _ => {}
        }
        let v = match name.as_deref() {
            Some("__newobj__") => {
                let v = self.object(identity, PickleNode::New);
                let class = self.lower(i, &arguments[0])?;
                let rest = Value::tuple(arguments[1..].to_vec());
                let rest = self.lower(i, &rest)?;
                self.graph.push_child(v, class);
                self.graph.push_child(v, rest);
                v
            }
            // Before protocol 4 there is no NEWOBJ_EX: as CPython's pickler
            // does, the object is made again by calling
            // `functools.partial(cls.__new__, cls, *args, **kwargs)`.
            Some("__newobj_ex__") if self.protocol < 4 => {
                let made = partial_new(i, &arguments)?;
                let v = self.object(identity, PickleNode::Call);
                let callable = self.lower(i, &made)?;
                let args = self.lower(i, &Value::tuple(Vec::new()))?;
                self.graph.push_child(v, callable);
                self.graph.push_child(v, args);
                v
            }
            Some("__newobj_ex__") => {
                let v = self.object(identity, PickleNode::New);
                // The arguments as they were given, of a class deriving
                // from tuple or dict too, saved as that class saves them.
                let class = self.lower(i, &arguments[0])?;
                let positional = self.lower(i, &arguments[1])?;
                let keywords = self.lower(i, &arguments[2])?;
                let keywords = self.graph.holding(PickleNode::Keywords, vec![keywords]);
                self.graph.push_child(v, class);
                self.graph.push_child(v, positional);
                self.graph.push_child(v, keywords);
                v
            }
            _ => {
                let v = self.object(identity, PickleNode::Call);
                let callable = self.lower(i, callable)?;
                let args = self.lower(i, args)?;
                self.graph.push_child(v, callable);
                self.graph.push_child(v, args);
                v
            }
        };
        // The iterators are taken a batch at a time, each batch saved
        // before the next is taken, as CPython's pickler takes them: what
        // making the next items changes shows in what is saved after. Each
        // is taken as it is, not through what its `__iter__` gives.
        if let Some(iterator) = part(3) {
            loop {
                let batch = self.batch(i, &iterator)?;
                if batch.is_empty() {
                    break;
                }
                let mut lowered = Vec::with_capacity(batch.len());
                for item in &batch {
                    lowered.push(self.lower(i, item)?);
                }
                self.graph.fill(v, PickleNode::Extend, lowered);
            }
        }
        if let Some(iterator) = part(4) {
            loop {
                let batch = self.batch(i, &iterator)?;
                if batch.is_empty() {
                    break;
                }
                let mut entries = Vec::with_capacity(batch.len());
                for pair in &batch {
                    let pair = i.elements(pair)?;
                    let [key, item] = pair.as_slice() else {
                        return Err(pickling_error(
                            i,
                            "dict items iterator must return 2-tuples",
                        ));
                    };
                    let key = self.lower(i, key)?;
                    let item = self.lower(i, item)?;
                    entries.push(self.graph.holding(PickleNode::Entry, vec![key, item]));
                }
                self.graph.fill(v, PickleNode::Update, entries);
            }
        }
        if let Some(state) = part(2) {
            match part(5) {
                Some(setter) => {
                    let setter = self.lower(i, &setter)?;
                    let state = self.lower(i, &state)?;
                    let args = self.graph.holding(PickleNode::Tuple, vec![v, state]);
                    self.graph.fill(v, PickleNode::Effect, vec![setter, args]);
                }
                None => {
                    let state = self.lower(i, &state)?;
                    self.graph.fill(v, PickleNode::Build, vec![state]);
                }
            }
        }
        Ok(v)
    }
}

/// The class of `value` when it is an object of a class of the program
/// that pickles as `object` does: no `__reduce_ex__` or `__reduce__` of its
/// own, not deriving from a built-in type, not an exception.
fn plain_object(value: &Value) -> Option<Value> {
    let Value::Object(object) = value else {
        return None;
    };
    let class = &object.class;
    if class.member("__reduce_ex__").is_some()
        || class.member("__reduce__").is_some()
        || object
            .fields
            .borrow()
            .get_str(HiddenMember::Value.key())
            .is_some()
        || ExceptionFamily::of(class).is_some()
        || is_bytearray(value)
    {
        return None;
    }
    Some(Value::Class(class.clone()))
}

/// Refuses, in CPython's words, a reduction `(callable, args[, state[,
/// items[, pairs[, setter]]]])` its pickler refuses.
fn check_reduction(i: &mut Interpreter, parts: &[Value]) -> Result<(), Exception> {
    if !callable(&parts[0]) {
        return Err(pickling_error(
            i,
            "first item of the tuple returned by __reduce__ must be callable",
        ));
    }
    if !matches!(unwrapped(&parts[1]), Value::Tuple(_)) {
        return Err(pickling_error(
            i,
            "second item of the tuple returned by __reduce__ must be a tuple",
        ));
    }
    for (n, ordinal) in [(3, "fourth"), (4, "fifth")] {
        let Some(items) = parts.get(n).filter(|p| !matches!(p, Value::None)) else {
            continue;
        };
        if !is_iterator(i, items) {
            let kind = class_name(i, items);
            let message = format!(
                "{ordinal} element of the tuple returned by __reduce__ must be an iterator, not {kind}"
            );
            return Err(pickling_error(i, &message));
        }
    }
    if let Some(setter) = parts.get(5).filter(|p| !matches!(p, Value::None))
        && !callable(setter)
    {
        let kind = class_name(i, setter);
        let message = format!(
            "sixth element of the tuple returned by __reduce__ must be a function, not {kind}"
        );
        return Err(pickling_error(i, &message));
    }
    Ok(())
}

/// Refuses, in CPython's words, arguments `(cls, args, kwargs)` of
/// `copyreg.__newobj_ex__` that its pickler refuses.
fn new_ex_arguments(i: &mut Interpreter, arguments: &[Value]) -> Result<(), Exception> {
    let [class, positional, keywords] = arguments else {
        let message = format!(
            "length of the NEWOBJ_EX argument tuple must be exactly 3, not {}",
            arguments.len()
        );
        return Err(pickling_error(i, &message));
    };
    let wrong = if !is_class(class) {
        Some(("first", "a class", class))
    } else if !matches!(unwrapped(positional), Value::Tuple(_)) {
        Some(("second", "a tuple", positional))
    } else if !matches!(unwrapped(keywords), Value::Map(_)) {
        Some(("third", "a dict", keywords))
    } else {
        None
    };
    let Some((ordinal, wanted, given)) = wrong else {
        return Ok(());
    };
    let kind = class_name(i, given);
    let message =
        format!("{ordinal} item from NEWOBJ_EX argument tuple must be {wanted}, not {kind}");
    Err(pickling_error(i, &message))
}

/// Refuses, in CPython's words, arguments `(cls, *args)` of
/// `copyreg.__newobj__` that its pickler refuses: `cls` must be the class
/// of `value`.
fn new_arguments(i: &mut Interpreter, value: &Value, arguments: &[Value]) -> Result<(), Exception> {
    let Some(class) = arguments.first() else {
        return Err(pickling_error(i, "__newobj__ arglist is empty"));
    };
    if !is_class(class) {
        return Err(pickling_error(
            i,
            "args[0] from __newobj__ args is not a type",
        ));
    }
    // The class the object says it has, as CPython reads it: through
    // `__class__`, which a proxy may give as another's.
    let own = i.member(value, "__class__")?;
    if !own.same(class) {
        return Err(pickling_error(
            i,
            "args[0] from __newobj__ args has the wrong class",
        ));
    }
    Ok(())
}

/// Whether `value` is an iterator, as CPython's pickler asks it: by its
/// type, not by reading `__next__` through the object, which its own
/// `__getattribute__` could answer otherwise.
fn is_iterator(i: &mut Interpreter, value: &Value) -> bool {
    match value {
        Value::Object(object) => {
            if object.class.member("__next__").is_some() {
                return true;
            }
            let inner = object.fields.borrow().get_str(HiddenMember::Value.key());
            inner.is_some_and(|inner| i.member(&inner, "__next__").is_ok())
        }
        other => i.member(other, "__next__").is_ok(),
    }
}

/// Whether `value` is a class: one of the program's, or one of Python's
/// types.
fn is_class(value: &Value) -> bool {
    match value {
        Value::Class(_) => true,
        Value::Native(native) => is_builtin_type(native),
        _ => false,
    }
}

/// `functools.partial(cls.__new__, cls, *args, **kwargs)` of the
/// arguments `(cls, args, kwargs)` that `copyreg.__newobj_ex__` is given.
fn partial_new(i: &mut Interpreter, arguments: &[Value]) -> Outcome {
    let functools = i.import("functools")?;
    let partial = i.member(&functools, "partial")?;
    let class = arguments[0].clone();
    let new = i.member(&class, "__new__")?;
    let mut positional = vec![new, class];
    positional.extend(i.elements(&unwrapped(&arguments[1]))?);
    let mut keywords = Vec::new();
    if let Value::Map(given) = unwrapped(&arguments[2]) {
        for (key, value) in given.borrow().iter() {
            let Value::Str(key) = key else {
                return Err(fail(i, ErrorKind::Type, "keywords must be strings"));
            };
            keywords.push((key.clone(), value.clone()));
        }
    }
    i.call(
        &partial,
        Arguments {
            positional,
            keywords,
        },
    )
}

/// A `pickle.PicklingError` saying `message`.
pub(crate) fn pickling_error(i: &mut Interpreter, message: &str) -> Exception {
    pickle_error(i, "PicklingError", message)
}

/// The exception `pickle.<class>` saying `message`.
pub(crate) fn pickle_error(i: &mut Interpreter, class: &str, message: &str) -> Exception {
    let class = i.import("pickle").and_then(|m| i.member(&m, class));
    match class {
        Ok(class) => match i.call(&class, Arguments::new(vec![Value::str(message)])) {
            Ok(error) => Exception::raised(error),
            Err(e) => e,
        },
        Err(e) => e,
    }
}
