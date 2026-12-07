//! A pickle tree to Python values, for `_pickle.loads`.

use crate::library::exception_class::ExceptionClass;
use std::collections::HashMap;
use std::rc::Rc;

use uast_core::{AttributeValue, Node, NodeId, PickleNode, Tree};
use uast_eval::{Arguments, Exception, Interpreter, Value};
use uast_pickle::Batch;

use crate::library::exception_family::ExceptionFamily;
use crate::library::load_hooks::LoadHooks;
use crate::library::match_builtins::unwrapped;
use crate::library::pickle_lowering::pickle_error;

/// The values a pickle tree holds, made in the order the unpickler would
/// make them: a container before what it holds when it can be (a list, a
/// dict, a set, an object, so that what it holds can refer back to it),
/// after when it cannot (a tuple, a frozen set, a call's result).
pub(crate) struct PickleRaising<'t> {
    tree: &'t Tree,
    hooks: LoadHooks,
    made: HashMap<NodeId, Value>,
    /// How many times each node is being made now: a reference to a node
    /// still being made makes it again inside itself, as a pickle that
    /// holds it would, and a third time is a cycle nothing can make.
    active: HashMap<NodeId, u8>,
    /// How many items the pickle appends or sets at once: one at a time in
    /// protocol 0, a batch of a thousand from protocol 1 on. Each batch is
    /// made, then added, so what an item's hooks see of its container is
    /// what they would see in CPython.
    batch: usize,
}

impl<'t> PickleRaising<'t> {
    pub(crate) fn new(tree: &'t Tree, hooks: LoadHooks) -> Self {
        Self {
            tree,
            hooks,
            made: HashMap::new(),
            active: HashMap::new(),
            batch: 1000,
        }
    }

    /// The value of the pickle.
    pub(crate) fn pickled(&mut self, i: &mut Interpreter) -> Result<Value, Exception> {
        let body = self
            .tree
            .body()
            .ok_or_else(|| unpickling(i, "an empty pickle"))?;
        if let Some(AttributeValue::Integer(0)) = self.tree.node(body).attribute("protocol") {
            self.batch = 1;
        }
        let value = *self
            .tree
            .node(body)
            .children
            .first()
            .ok_or_else(|| unpickling(i, "a pickle without a value"))?;
        self.value(i, value)
    }

    fn value(&mut self, i: &mut Interpreter, id: NodeId) -> Result<Value, Exception> {
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.value_of(i, id))
    }

    fn value_of(&mut self, i: &mut Interpreter, id: NodeId) -> Result<Value, Exception> {
        let tree = self.tree;
        let node = tree.node(id);
        let kind = kind(i, node)?;
        if kind == PickleNode::Ref {
            let Some(AttributeValue::NodeRef(target)) = node.attribute("target") else {
                return Err(unpickling(i, "a Ref without a target"));
            };
            return match self.made.get(target) {
                Some(value) => Ok(value.clone()),
                None => self.value(i, *target),
            };
        }
        if let Some(value) = self.made.get(&id) {
            return Ok(value.clone());
        }
        let depth = self.active.entry(id).or_insert(0);
        if *depth >= 2 {
            return Err(unpickling(
                i,
                "a value that holds itself through its own making",
            ));
        }
        *depth += 1;
        let result = self.make(i, id, node, kind);
        if let Some(depth) = self.active.get_mut(&id) {
            *depth -= 1;
        }
        result
    }

    /// Keeps `value` as the one `id` made, for the references to it.
    fn keep(&mut self, id: NodeId, value: Value) -> Value {
        self.made.insert(id, value.clone());
        value
    }

    fn make(
        &mut self,
        i: &mut Interpreter,
        id: NodeId,
        node: &Node,
        kind: PickleNode,
    ) -> Result<Value, Exception> {
        use PickleNode as P;
        Ok(match kind {
            P::None => Value::None,
            P::Bool => Value::Bool(matches!(
                node.attribute("value"),
                Some(AttributeValue::Flag(true))
            )),
            P::Int => match node.attribute("value") {
                Some(AttributeValue::Integer(n)) => Value::Int(i128::from(*n)),
                _ => {
                    let digits = text(i, node, "digits")?;
                    match digits.parse::<i128>() {
                        Ok(n) => Value::Int(n),
                        Err(_) => {
                            return Err(crate::library::builtins::raise(
                                i,
                                ExceptionClass::OverflowError,
                                vec![Value::str(format!(
                                    "the integer {digits} is past the interpreter's 128 bits"
                                ))],
                            ));
                        }
                    }
                }
            },
            P::Float => match node.attribute("bits") {
                Some(AttributeValue::Integer(bits)) => Value::Float(f64::from_bits(*bits as u64)),
                _ => return Err(unpickling(i, "a Float without its bits")),
            },
            P::Str => {
                let value = Value::str(text(i, node, "value")?);
                self.keep(id, value)
            }
            P::Bytes => {
                let value = Value::bytes(latin1(i, node)?);
                self.keep(id, value)
            }
            P::ByteArray => {
                let data = Value::bytes(latin1(i, node)?);
                let bytearray = self.hooks.bytearray.clone();
                let value = i.call(&bytearray, Arguments::new(vec![data]))?;
                self.keep(id, value)
            }
            P::Tuple => {
                let items = self.values(i, &node.children)?;
                // Made while its items were (they lead back to it).
                if let Some(value) = self.made.get(&id) {
                    return Ok(value.clone());
                }
                if items.is_empty() {
                    return Ok(Value::tuple(items));
                }
                let value = Value::tuple(items);
                self.keep(id, value)
            }
            P::List => {
                // Made empty, then given its items a batch at a time, each
                // batch once its items are made (and built), as `APPEND`
                // and `APPENDS` give them.
                let list = self.keep(id, Value::list(Vec::new()));
                for batch in self.batches(i, node)? {
                    let items = self.values(i, batch)?;
                    for item in items {
                        i.push(&list, item)?;
                    }
                }
                list
            }
            P::Dict => {
                let dict = self.keep(id, Value::map(uast_eval::Map::data()));
                self.entries(i, &dict, node)?;
                dict
            }
            P::Set => {
                let set_class = self.hooks.set.clone();
                let set = i.call(&set_class, Arguments::default())?;
                let set = self.keep(id, set);
                let items = self.values(i, &node.children)?;
                if !items.is_empty() {
                    let update = i.member(&set, "update")?;
                    i.call(&update, Arguments::new(vec![Value::list(items)]))?;
                }
                set
            }
            P::FrozenSet => {
                let items = self.values(i, &node.children)?;
                if let Some(value) = self.made.get(&id) {
                    return Ok(value.clone());
                }
                let frozenset = self.hooks.frozenset.clone();
                let value = i.call(&frozenset, Arguments::new(vec![Value::list(items)]))?;
                self.keep(id, value)
            }
            P::Global => {
                let module = text(i, node, "module")?;
                let name = text(i, node, "name")?;
                let find_class = self.hooks.find_class.clone();
                let found = i.call(
                    &find_class,
                    Arguments::new(vec![Value::str(module), Value::str(name)]),
                )?;
                self.keep(id, found)
            }
            P::Call | P::New | P::Instance => {
                let (callable, args, rest) = match node.children.as_slice() {
                    [callable, args, rest @ ..] => (*callable, *args, rest),
                    _ => return Err(unpickling(i, "a call without its callable and arguments")),
                };
                let callable = self.value(i, callable)?;
                let args = self.value(i, args)?;
                let mut fills = rest;
                let mut keywords = Vec::new();
                if kind == P::New
                    && let Some(&first) = rest.first()
                    && PickleNode::from_type(self.tree.node(first).node_type) == Some(P::Keywords)
                {
                    let dict = *self
                        .tree
                        .node(first)
                        .children
                        .first()
                        .ok_or_else(|| unpickling(i, "Keywords without a dict"))?;
                    // A dict of a class deriving from dict gives what it
                    // holds, as CPython's NEWOBJ_EX takes it.
                    let dict = self.value(i, dict)?;
                    keywords = keyword_arguments(i, &unwrapped(&dict))?;
                    fills = &rest[1..];
                }
                if let Some(value) = self.made.get(&id) {
                    // Made while its arguments were.
                    return Ok(value.clone());
                }
                // A tuple of a class deriving from tuple gives what it
                // holds, as CPython's calls take it.
                let Value::Tuple(arguments) = &unwrapped(&args) else {
                    return Err(unpickling(i, "the arguments of a call are not a tuple"));
                };
                let value = match kind {
                    P::Call => i.call(&callable, Arguments::new(arguments.to_vec()))?,
                    // `object.__new__`, for a class of the program that has
                    // no `__new__` of its own and extends nothing built in.
                    P::New
                        if arguments.is_empty()
                            && keywords.is_empty()
                            && let Value::Class(class) = &callable
                            && class.member("__new__").is_none()
                            && ExceptionFamily::of(class).is_none() =>
                    {
                        i.allocate(class)
                    }
                    P::New => {
                        let new = i.member(&callable, "__new__")?;
                        let mut positional = vec![callable.clone()];
                        positional.extend(arguments.iter().cloned());
                        i.call(
                            &new,
                            Arguments {
                                positional,
                                keywords,
                            },
                        )?
                    }
                    _ => {
                        let instantiate = self.hooks.instantiate.clone();
                        i.call(&instantiate, Arguments::new(vec![callable, args.clone()]))?
                    }
                };
                let value = self.keep(id, value);
                self.fills(i, &value, fills)?;
                value
            }
            P::Persistent => {
                let pid = *node
                    .children
                    .first()
                    .ok_or_else(|| unpickling(i, "a persistent id without its id"))?;
                let pid = self.value(i, pid)?;
                let Some(load) = self.hooks.persistent_load.clone() else {
                    return Err(unpickling(
                        i,
                        "A load persistent id instruction was encountered, but no persistent_load function was specified.",
                    ));
                };
                let value = i.call(&load, Arguments::new(vec![pid]))?;
                self.keep(id, value)
            }
            P::Extension => {
                let Some(AttributeValue::Integer(code)) = node.attribute("code") else {
                    return Err(unpickling(i, "an Extension without its code"));
                };
                let extension = self.hooks.extension.clone();
                let find_class = self.hooks.find_class.clone();
                let value = i.call(
                    &extension,
                    Arguments::new(vec![Value::Int(i128::from(*code)), find_class]),
                )?;
                self.keep(id, value)
            }
            P::Buffer => {
                return Err(unpickling(
                    i,
                    "pickle stream refers to out-of-band data but no *buffers* argument was given",
                ));
            }
            P::Pickle
            | P::Entry
            | P::Keywords
            | P::Extend
            | P::Update
            | P::Build
            | P::Effect
            | P::Ref => {
                return Err(unpickling(
                    i,
                    &format!("a {} where a value goes", kind.name()),
                ));
            }
        })
    }

    fn values(&mut self, i: &mut Interpreter, ids: &[NodeId]) -> Result<Vec<Value>, Exception> {
        let mut values = Vec::with_capacity(ids.len());
        for &id in ids {
            values.push(self.value(i, id)?);
        }
        Ok(values)
    }

    /// The children of `node` (a list, a dict, an `Extend` or an `Update`)
    /// in the batches the pickle added them in: those its `batches` names,
    /// or else as CPython writes them.
    fn batches<'n>(
        &self,
        i: &mut Interpreter,
        node: &'n Node,
    ) -> Result<Vec<&'n [NodeId]>, Exception> {
        let Some(sizes) = node.attribute("batches") else {
            return Ok(node.children.chunks(self.batch).collect());
        };
        let sizes = sizes
            .as_text()
            .and_then(Batch::parse_all)
            .ok_or_else(|| unpickling(i, "batches that do not count the items"))?;
        let mut rest = node.children.as_slice();
        let mut batches = Vec::new();
        for size in sizes.iter().map(|b| b.len()).filter(|&n| n > 0) {
            if size > rest.len() {
                return Err(unpickling(i, "batches that do not count the items"));
            }
            let (batch, after) = rest.split_at(size);
            batches.push(batch);
            rest = after;
        }
        if !rest.is_empty() {
            return Err(unpickling(i, "batches that do not count the items"));
        }
        Ok(batches)
    }

    /// Sets each `Entry` child of `node` on `target`.
    fn entries(
        &mut self,
        i: &mut Interpreter,
        target: &Value,
        node: &Node,
    ) -> Result<(), Exception> {
        // A batch is made, then set, as `SETITEM` and `SETITEMS` set them.
        for batch in self.batches(i, node)? {
            let mut pairs = Vec::with_capacity(batch.len());
            for &entry in batch {
                let node = self.tree.node(entry);
                let [key, item] = node.children.as_slice() else {
                    return Err(unpickling(i, "an Entry without its key and value"));
                };
                let key = self.value(i, *key)?;
                let item = self.value(i, *item)?;
                pairs.push((key, item));
            }
            for (key, item) in pairs {
                match target {
                    Value::Map(_) => i.set_index(target, &key, item)?,
                    _ => {
                        let set = i.member(target, "__setitem__")?;
                        i.call(&set, Arguments::new(vec![key, item]))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Applies an object's fills, in order.
    fn fills(
        &mut self,
        i: &mut Interpreter,
        object: &Value,
        fills: &[NodeId],
    ) -> Result<(), Exception> {
        for &fill in fills {
            let node = self.tree.node(fill);
            match kind(i, node)? {
                PickleNode::Extend => {
                    for batch in self.batches(i, node)? {
                        let items = self.values(i, batch)?;
                        if let Value::List(_) = object {
                            for item in items {
                                i.push(object, item)?;
                            }
                        } else if let Ok(extend) = i.member(object, "extend") {
                            // CPython's unpickler extends by every batch,
                            // one item or more, and appends only to an
                            // object without `extend`.
                            i.call(&extend, Arguments::new(vec![Value::list(items)]))?;
                        } else {
                            let append = i.member(object, "append")?;
                            for item in items {
                                i.call(&append, Arguments::new(vec![item]))?;
                            }
                        }
                    }
                }
                PickleNode::Update => self.entries(i, object, node)?,
                PickleNode::Build => {
                    let state = *node
                        .children
                        .first()
                        .ok_or_else(|| unpickling(i, "a Build without its state"))?;
                    let state = self.value(i, state)?;
                    if !set_attributes(object, &state) {
                        let build = self.hooks.build.clone();
                        i.call(&build, Arguments::new(vec![object.clone(), state]))?;
                    }
                }
                PickleNode::Effect => {
                    let [callable, args] = node.children.as_slice() else {
                        return Err(unpickling(
                            i,
                            "an Effect without its callable and arguments",
                        ));
                    };
                    let callable = self.value(i, *callable)?;
                    let args = self.value(i, *args)?;
                    let args = i.elements(&args)?;
                    i.call(&callable, Arguments::new(args))?;
                }
                other => {
                    return Err(unpickling(
                        i,
                        &format!("a {} among an object's fills", other.name()),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// `BUILD` of a dict of attributes onto an object with no `__setstate__`:
/// they go in its `__dict__`, as `pickle._build` would put them. Whether it
/// was that case.
fn set_attributes(object: &Value, state: &Value) -> bool {
    let (Value::Object(object), Value::Map(state)) = (object, state) else {
        return false;
    };
    if object.class.member("__setstate__").is_some() {
        return false;
    }
    let state = state.borrow();
    if !state.iter().all(|(key, _)| matches!(key, Value::Str(_))) {
        return false;
    }
    let mut fields = object.fields.borrow_mut();
    for (key, value) in state.iter() {
        if let Value::Str(key) = key {
            fields.insert_str(key, value.clone());
        }
    }
    true
}

fn kind(i: &mut Interpreter, node: &Node) -> Result<PickleNode, Exception> {
    PickleNode::from_type(node.node_type).ok_or_else(|| unpickling(i, "a node of another dialect"))
}

fn text(i: &mut Interpreter, node: &Node, key: &str) -> Result<Rc<str>, Exception> {
    match node.attribute(key).and_then(AttributeValue::as_text) {
        Some(text) => Ok(Rc::from(text)),
        None => Err(unpickling(i, &format!("a node without its {key}"))),
    }
}

fn latin1(i: &mut Interpreter, node: &Node) -> Result<Vec<u8>, Exception> {
    let text = text(i, node, "latin1")?;
    uast_pickle::latin1_bytes(&text).ok_or_else(|| unpickling(i, "bytes past U+00FF"))
}

fn keyword_arguments(
    i: &mut Interpreter,
    dict: &Value,
) -> Result<Vec<(Rc<str>, Value)>, Exception> {
    let Value::Map(map) = dict else {
        return Err(unpickling(i, "NEWOBJ_EX kwargs not a dict"));
    };
    let entries: Vec<(Value, Value)> = map
        .borrow()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut keywords = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let Value::Str(key) = key else {
            return Err(unpickling(i, "keywords must be strings"));
        };
        keywords.push((key, value));
    }
    Ok(keywords)
}

/// A `pickle.UnpicklingError` saying `message`.
pub(crate) fn unpickling(i: &mut Interpreter, message: &str) -> Exception {
    pickle_error(i, "UnpicklingError", message)
}
