use std::collections::{HashMap, HashSet};

use uast_core::{AttributeValue, Node, NodeId, PickleNode, Tree};

use crate::batch::BATCH;
use crate::big_int::{le_of_decimal, le_of_i64};
use crate::framer::Framer;
use crate::{Batch, Opcode, PickleError, latin1_bytes};

/// The state of one write: the output, the memo, and what is being
/// written now.
pub(crate) struct Writer<'t> {
    pub(crate) tree: &'t Tree,
    pub(crate) proto: u8,
    pub(crate) out: Framer,
    /// The memo index of each node written so far that is in the memo.
    pub(crate) memo: HashMap<NodeId, u32>,
    /// The memo index of each text written so far, for a global's module
    /// and name: CPython writes them through its memo, and as they are
    /// interned, a name written once is fetched after that.
    pub(crate) texts: HashMap<String, u32>,
    /// The memo index of each global the writer makes itself (a
    /// constructor a protocol spells a value with), by module and name.
    pub(crate) globals: HashMap<(String, String), u32>,
    /// The nodes some `Ref` names. A buffer or persistent object, which
    /// CPython does not memoize, is memoized when one is, so that it is
    /// read back as one object.
    pub(crate) referenced: HashSet<NodeId>,
    pub(crate) next: u32,
    /// How many times each node is being written now: a reference to a
    /// node still being written writes it again inside itself, as CPython
    /// does, and a third time is a cycle no opcodes can build.
    pub(crate) active: HashMap<NodeId, u8>,
}

pub(crate) fn shape(what: &str) -> PickleError {
    PickleError::Shape {
        what: what.to_string(),
    }
}

fn kind_of(node: &Node) -> Result<PickleNode, PickleError> {
    PickleNode::from_type(node.node_type).ok_or_else(|| shape("a node of another dialect"))
}

pub(crate) fn integer(node: &Node, key: &str) -> Result<i64, PickleError> {
    match node.attribute(key) {
        Some(AttributeValue::Integer(n)) => Ok(*n),
        _ => Err(shape(&format!("a node without an integer `{key}`"))),
    }
}

fn text<'n>(node: &'n Node, key: &str) -> Result<&'n str, PickleError> {
    node.attribute(key)
        .and_then(AttributeValue::as_text)
        .ok_or_else(|| shape(&format!("a node without a text `{key}`")))
}

fn flag(node: &Node, key: &str) -> bool {
    matches!(node.attribute(key), Some(AttributeValue::Flag(true)))
}

/// The module and name a global of Python 3 had in Python 2, which
/// protocols 0 to 2 write for Python 2 to read (CPython's `fix_imports`).
fn python2_global<'a>(module: &'a str, name: &'a str) -> (&'a str, &'a str) {
    match (module, name) {
        ("builtins", "str") => ("__builtin__", "unicode"),
        ("builtins", "int") => ("__builtin__", "long"),
        ("builtins", "range") => ("__builtin__", "xrange"),
        ("builtins", "zip") => ("itertools", "izip"),
        ("builtins", "map") => ("itertools", "imap"),
        ("builtins", "filter") => ("itertools", "ifilter"),
        ("functools", "reduce") => ("__builtin__", "reduce"),
        _ => (python2_module(module), name),
    }
}

/// The module a module of Python 3 was in Python 2.
fn python2_module(module: &str) -> &str {
    match module {
        "builtins" => "__builtin__",
        "copyreg" => "copy_reg",
        "queue" => "Queue",
        "socketserver" => "SocketServer",
        "configparser" => "ConfigParser",
        "reprlib" => "repr",
        "_pickle" => "cPickle",
        other => other,
    }
}

impl Writer<'_> {
    pub(crate) fn header(&mut self) {
        if self.proto >= 2 {
            self.out.write(&[Opcode::Proto.byte(), self.proto]);
        }
        self.out.framing = self.proto >= 4;
    }

    fn needs(&self, protocol: u8, what: &'static str) -> Result<(), PickleError> {
        if self.proto < protocol {
            return Err(PickleError::NeedsProtocol {
                what,
                protocol: self.proto,
            });
        }
        Ok(())
    }

    /// Takes the next memo index and writes the opcode that puts the value
    /// just made there.
    fn put(&mut self) -> u32 {
        let index = self.next;
        self.next += 1;
        if self.proto >= 4 {
            self.out.op(Opcode::Memoize);
        } else if self.proto >= 1 {
            if index < 256 {
                self.out.write(&[Opcode::BinPut.byte(), index as u8]);
            } else {
                self.out.op(Opcode::LongBinPut);
                self.out.write(&index.to_le_bytes());
            }
        } else {
            self.out.write(format!("p{index}\n").as_bytes());
        }
        index
    }

    fn memoize(&mut self, id: NodeId) {
        let index = self.put();
        self.memo.insert(id, index);
    }

    fn get(&mut self, index: u32) {
        if self.proto >= 1 {
            if index < 256 {
                self.out.write(&[Opcode::BinGet.byte(), index as u8]);
            } else {
                self.out.op(Opcode::LongBinGet);
                self.out.write(&index.to_le_bytes());
            }
        } else {
            self.out.write(format!("g{index}\n").as_bytes());
        }
    }

    pub(crate) fn save(&mut self, id: NodeId) -> Result<(), PickleError> {
        // CPython closes a full frame as each value starts.
        self.out.boundary();
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.save_node(id))
    }

    fn save_node(&mut self, id: NodeId) -> Result<(), PickleError> {
        let tree = self.tree;
        let node = tree.node(id);
        let kind = kind_of(node)?;
        if kind == PickleNode::Ref {
            let target = match node.attribute("target") {
                Some(AttributeValue::NodeRef(target)) => *target,
                _ => return Err(shape("a Ref without a target")),
            };
            if tree.try_node(target).is_none() {
                return Err(shape("a Ref to no node"));
            }
            return match self.memo.get(&target) {
                Some(&index) => {
                    self.get(index);
                    Ok(())
                }
                // Not written yet, or still being written: written here.
                None => self.save(target),
            };
        }
        if let Some(&index) = self.memo.get(&id) {
            self.get(index);
            return Ok(());
        }
        let depth = self.active.entry(id).or_insert(0);
        if *depth >= 2 {
            return Err(PickleError::Cycle);
        }
        *depth += 1;
        let result = self.define(id, node, kind);
        if let Some(depth) = self.active.get_mut(&id) {
            *depth -= 1;
        }
        result
    }

    fn define(&mut self, id: NodeId, node: &Node, kind: PickleNode) -> Result<(), PickleError> {
        use PickleNode as P;
        match kind {
            P::None => self.out.op(Opcode::None),
            P::Bool => {
                let value = flag(node, "value");
                if self.proto >= 2 {
                    self.out.op(if value {
                        Opcode::NewTrue
                    } else {
                        Opcode::NewFalse
                    });
                } else {
                    self.out.write(if value { b"I01\n" } else { b"I00\n" });
                }
            }
            P::Int => match node.attribute("value") {
                Some(AttributeValue::Integer(n)) => self.int(*n),
                _ => {
                    let digits = text(node, "digits")?;
                    let bytes =
                        le_of_decimal(digits).ok_or_else(|| shape("an Int of no integer"))?;
                    self.long(&bytes, digits);
                }
            },
            P::Float => {
                let value = f64::from_bits(integer(node, "bits")? as u64);
                if self.proto >= 1 {
                    self.out.op(Opcode::BinFloat);
                    self.out.write(&value.to_be_bytes());
                } else {
                    self.out
                        .write(format!("F{}\n", float_repr(value)).as_bytes());
                }
            }
            P::Str => {
                let value = text(node, "value")?;
                self.str(value);
                let index = self.put();
                self.memo.insert(id, index);
                self.texts.entry(value.to_string()).or_insert(index);
            }
            P::Bytes => self.bytes(id, node)?,
            P::ByteArray => self.byte_array(id, node)?,
            P::Tuple => self.tuple(id, &node.children)?,
            P::List | P::Dict => self.container(id, node, kind == P::List)?,
            P::Set => {
                if self.proto < 4 {
                    // set([items]), as CPython reduces a set it has no
                    // opcode for.
                    self.global_named("builtins", "set")?;
                    if self.proto < 2 {
                        self.out.op(Opcode::Mark);
                    }
                    self.fresh_list(&node.children)?;
                    self.fresh_tuple1();
                    self.out.op(Opcode::Reduce);
                    self.memoize(id);
                    return Ok(());
                }
                self.out.op(Opcode::EmptySet);
                self.memoize(id);
                for batch in node.children.chunks(BATCH) {
                    self.out.op(Opcode::Mark);
                    for &item in batch {
                        self.save(item)?;
                    }
                    self.out.op(Opcode::AddItems);
                }
            }
            P::FrozenSet => {
                if self.proto < 4 {
                    self.global_named("builtins", "frozenset")?;
                    if self.proto < 2 {
                        self.out.op(Opcode::Mark);
                    }
                    self.fresh_list(&node.children)?;
                    self.fresh_tuple1();
                    self.out.op(Opcode::Reduce);
                    self.memoize(id);
                    return Ok(());
                }
                self.out.op(Opcode::Mark);
                for &item in &node.children {
                    self.save(item)?;
                }
                if let Some(&index) = self.memo.get(&id) {
                    self.out.op(Opcode::PopMark);
                    self.get(index);
                    return Ok(());
                }
                self.out.op(Opcode::FrozenSet);
                self.memoize(id);
            }
            P::Global => {
                let (module, name) = (text(node, "module")?, text(node, "name")?);
                self.global(module, name)?;
                self.memoize(id);
            }
            P::Call | P::New => {
                let children = &node.children;
                let (callable, args) = match children.as_slice() {
                    [callable, args, ..] => (*callable, *args),
                    _ => return Err(shape("a Call or New without its callable and arguments")),
                };
                let mut fills = &children[2..];
                self.save(callable)?;
                self.save(args)?;
                if kind == P::Call {
                    self.out.op(Opcode::Reduce);
                } else if let Some(&keywords) = fills.first()
                    && kind_of(self.tree.node(keywords))? == P::Keywords
                {
                    self.needs(4, "NEWOBJ_EX")?;
                    let dict = *self
                        .tree
                        .node(keywords)
                        .children
                        .first()
                        .ok_or_else(|| shape("Keywords without a dict"))?;
                    self.save(dict)?;
                    self.out.op(Opcode::NewObjEx);
                    fills = &fills[1..];
                } else {
                    self.needs(2, "NEWOBJ")?;
                    self.out.op(Opcode::NewObj);
                }
                self.made(id)?;
                self.fills(fills)?;
            }
            P::Instance => {
                let (class, args) = match node.children.as_slice() {
                    [class, args, ..] => (*class, *args),
                    _ => return Err(shape("an Instance without its class and arguments")),
                };
                let args_node = self.tree.node(args);
                if kind_of(args_node)? != P::Tuple {
                    return Err(shape("an Instance whose arguments are not a Tuple"));
                }
                self.out.op(Opcode::Mark);
                if self.proto >= 1 {
                    self.save(class)?;
                    for &arg in &args_node.children {
                        self.save(arg)?;
                    }
                    self.out.op(Opcode::Obj);
                } else {
                    let class_node = self.tree.node(class);
                    if kind_of(class_node)? != P::Global {
                        return Err(shape(
                            "an Instance of protocol 0 whose class is not a Global",
                        ));
                    }
                    for &arg in &args_node.children {
                        self.save(arg)?;
                    }
                    let (module, name) = (text(class_node, "module")?, text(class_node, "name")?);
                    let (module, name) = python2_global(module, name);
                    self.out.write(format!("i{module}\n{name}\n").as_bytes());
                }
                self.made(id)?;
                self.fills(&node.children[2..])?;
            }
            P::Persistent => {
                let pid = *node
                    .children
                    .first()
                    .ok_or_else(|| shape("a Persistent without its id"))?;
                if self.proto >= 1 {
                    self.save(pid)?;
                    self.out.op(Opcode::BinPersId);
                } else {
                    let pid_node = self.tree.node(pid);
                    if kind_of(pid_node)? != P::Str {
                        return Err(PickleError::NeedsProtocol {
                            what: "a persistent id that is not a string",
                            protocol: 0,
                        });
                    }
                    let pid = text(pid_node, "value")?;
                    self.out.write(format!("P{pid}\n").as_bytes());
                }
                if self.referenced.contains(&id) {
                    self.memoize(id);
                }
            }
            P::Extension => {
                self.needs(2, "an extension code")?;
                let code = integer(node, "code")?;
                if let Ok(code) = u8::try_from(code) {
                    self.out.write(&[Opcode::Ext1.byte(), code]);
                } else if let Ok(code) = u16::try_from(code) {
                    self.out.op(Opcode::Ext2);
                    self.out.write(&code.to_le_bytes());
                } else {
                    let code =
                        i32::try_from(code).map_err(|_| shape("an extension code past 32 bits"))?;
                    self.out.op(Opcode::Ext4);
                    self.out.write(&code.to_le_bytes());
                }
            }
            P::Buffer => {
                self.needs(5, "an out-of-band buffer")?;
                self.out.op(Opcode::NextBuffer);
                if flag(node, "readonly") {
                    self.out.op(Opcode::ReadOnlyBuffer);
                }
                if self.referenced.contains(&id) {
                    self.memoize(id);
                }
            }
            P::Pickle
            | P::Entry
            | P::Keywords
            | P::Extend
            | P::Update
            | P::Build
            | P::Effect
            | P::Ref => {
                return Err(shape(&format!("a {} where a value goes", kind.name())));
            }
        }
        Ok(())
    }

    /// After the opcode that makes an object: the object made while its
    /// arguments were written (they lead back to it) stands, and this copy
    /// goes; otherwise this one is memoized.
    fn made(&mut self, id: NodeId) -> Result<(), PickleError> {
        match self.memo.get(&id) {
            Some(&index) => {
                self.out.op(Opcode::Pop);
                self.get(index);
            }
            None => self.memoize(id),
        }
        Ok(())
    }

    fn fills(&mut self, fills: &[NodeId]) -> Result<(), PickleError> {
        for &fill in fills {
            let node = self.tree.node(fill);
            match kind_of(node)? {
                PickleNode::Extend => {
                    let batches = self.batches(node, false);
                    self.added(&node.children, &batches, true)?;
                }
                PickleNode::Update => {
                    let batches = self.batches(node, false);
                    self.added(&node.children, &batches, false)?;
                }
                PickleNode::Build => {
                    let state = *node
                        .children
                        .first()
                        .ok_or_else(|| shape("a Build without its state"))?;
                    self.save(state)?;
                    self.out.op(Opcode::Build);
                }
                PickleNode::Effect => {
                    let (callable, args) = match node.children.as_slice() {
                        [callable, args] => (*callable, *args),
                        _ => return Err(shape("an Effect without its callable and arguments")),
                    };
                    self.save(callable)?;
                    // The arguments are a tuple made only for the call,
                    // which CPython writes without memoizing.
                    // CPython writes it `TUPLE2` in every protocol.
                    let args_node = self.tree.node(args);
                    match (kind_of(args_node)?, args_node.children.as_slice()) {
                        (PickleNode::Tuple, [object, state]) => {
                            self.save(*object)?;
                            self.save(*state)?;
                            self.out.op(Opcode::Tuple2);
                        }
                        (PickleNode::Tuple, items) if !items.is_empty() => {
                            self.bare_tuple(items)?;
                        }
                        _ => self.save(args)?,
                    }
                    self.out.op(Opcode::Reduce);
                    self.out.op(Opcode::Pop);
                }
                other => {
                    return Err(shape(&format!(
                        "a {} among an object's fills",
                        other.name()
                    )));
                }
            }
        }
        Ok(())
    }

    fn tuple(&mut self, id: NodeId, items: &[NodeId]) -> Result<(), PickleError> {
        let n = items.len();
        if n == 0 {
            self.empty_tuple();
            return Ok(());
        }
        let short = n <= 3 && self.proto >= 2;
        if !short {
            self.out.op(Opcode::Mark);
        }
        for &item in items {
            self.save(item)?;
        }
        if let Some(&index) = self.memo.get(&id) {
            // The tuple was made while its items were written (they lead
            // back to it): what was pushed goes, and the memo's stands.
            if short {
                for _ in 0..n {
                    self.out.op(Opcode::Pop);
                }
            } else if self.proto >= 1 {
                self.out.op(Opcode::PopMark);
            } else {
                for _ in 0..=n {
                    self.out.op(Opcode::Pop);
                }
            }
            self.get(index);
            return Ok(());
        }
        self.out.op(match (short, n) {
            (true, 1) => Opcode::Tuple1,
            (true, 2) => Opcode::Tuple2,
            (true, _) => Opcode::Tuple3,
            _ => Opcode::Tuple,
        });
        self.memoize(id);
        Ok(())
    }

    /// A tuple of `items` that is not in the memo.
    fn bare_tuple(&mut self, items: &[NodeId]) -> Result<(), PickleError> {
        let short = items.len() <= 3 && self.proto >= 2;
        if !short {
            self.out.op(Opcode::Mark);
        }
        for &item in items {
            self.save(item)?;
        }
        self.out.op(match (short, items.len()) {
            (true, 1) => Opcode::Tuple1,
            (true, 2) => Opcode::Tuple2,
            (true, _) => Opcode::Tuple3,
            _ => Opcode::Tuple,
        });
        Ok(())
    }

    /// The items of a list: one by `APPEND`, more by batches of `APPENDS`.
    fn exact_appends(&mut self, items: &[NodeId]) -> Result<(), PickleError> {
        if self.proto == 0 || items.len() == 1 {
            for &item in items {
                self.save(item)?;
                self.out.op(Opcode::Append);
            }
            return Ok(());
        }
        for batch in items.chunks(BATCH) {
            self.out.op(Opcode::Mark);
            for &item in batch {
                self.save(item)?;
            }
            self.out.op(Opcode::Appends);
        }
        Ok(())
    }

    fn entry(&mut self, entry: NodeId) -> Result<(), PickleError> {
        let node = self.tree.node(entry);
        match (kind_of(node)?, node.children.as_slice()) {
            (PickleNode::Entry, [key, value]) => {
                self.save(*key)?;
                self.save(*value)
            }
            _ => Err(shape("a Dict or Update holding something but an Entry")),
        }
    }

    /// A list or a dict, `list` telling which, and its items, spelled as
    /// its `batches` say or else as CPython spells them.
    fn container(&mut self, id: NodeId, node: &Node, list: bool) -> Result<(), PickleError> {
        let batches = self.batches(node, true);
        let (mut items, mut rest) = (node.children.as_slice(), batches.as_slice());
        let made = if list { Opcode::List } else { Opcode::Dict };
        if let Some((Batch::Made(n), after)) = rest.split_first() {
            let (held, others) = items.split_at(*n);
            self.out.op(Opcode::Mark);
            for &item in held {
                self.item(item, list)?;
            }
            if let Some(&index) = self.memo.get(&id) {
                // The container was made while its items were written
                // (they lead back to it), with the rest of its items:
                // what was pushed goes, and the memo's stands.
                if self.proto >= 1 {
                    self.out.op(Opcode::PopMark);
                } else {
                    // A key and a value for each entry, then the mark.
                    let pushed = if list { *n } else { 2 * *n };
                    for _ in 0..=pushed {
                        self.out.op(Opcode::Pop);
                    }
                }
                self.get(index);
                return Ok(());
            }
            self.out.op(made);
            (items, rest) = (others, after);
        } else if self.proto >= 1 {
            self.out.op(if list {
                Opcode::EmptyList
            } else {
                Opcode::EmptyDict
            });
        } else {
            self.out.write(&[Opcode::Mark.byte(), made.byte()]);
        }
        self.memoize(id);
        self.added(items, rest, list)
    }

    /// The batches the children of `node` are added in: those its
    /// `batches` attribute names when they count its children (a count
    /// past `usize` counts nothing) and this
    /// protocol has their opcodes, else those CPython writes, of a plain
    /// list or dict when `exact`.
    fn batches(&self, node: &Node, exact: bool) -> Vec<Batch> {
        let total = node.children.len();
        node.attribute("batches")
            .and_then(AttributeValue::as_text)
            .and_then(Batch::parse_all)
            .filter(|batches| {
                batches
                    .iter()
                    .try_fold(0usize, |sum, b| sum.checked_add(b.len()))
                    == Some(total)
                    && batches.iter().all(|b| b.in_protocol(self.proto))
                    && batches.iter().skip(1).all(|b| !matches!(b, Batch::Made(_)))
                    && (exact || !matches!(batches.first(), Some(Batch::Made(_))))
            })
            .unwrap_or_else(|| Batch::usual(total, self.proto, exact))
    }

    /// `items` appended (`list`) or set, a batch at a time. A `Made` batch
    /// is the container's own, and was written with it.
    fn added(
        &mut self,
        items: &[NodeId],
        batches: &[Batch],
        list: bool,
    ) -> Result<(), PickleError> {
        let (one, marked) = if list {
            (Opcode::Append, Opcode::Appends)
        } else {
            (Opcode::SetItem, Opcode::SetItems)
        };
        let mut items = items;
        for &batch in batches {
            let (these, rest) = items.split_at(batch.len());
            items = rest;
            if !matches!(batch, Batch::One) {
                self.out.op(Opcode::Mark);
            }
            for &item in these {
                self.item(item, list)?;
            }
            self.out.op(match batch {
                Batch::One => one,
                Batch::Marked(_) => marked,
                Batch::Made(_) => return Err(shape("a Made batch after the first")),
            });
        }
        Ok(())
    }

    /// One item of a list (`list`), or one `Entry` of a dict.
    fn item(&mut self, item: NodeId, list: bool) -> Result<(), PickleError> {
        if list {
            self.save(item)
        } else {
            self.entry(item)
        }
    }

    /// A list made only to be an argument (of `set` before protocol 4):
    /// CPython memoizes it as it would any list.
    fn fresh_list(&mut self, items: &[NodeId]) -> Result<(), PickleError> {
        if self.proto >= 1 {
            self.out.op(Opcode::EmptyList);
        } else {
            self.out.write(&[Opcode::Mark.byte(), Opcode::List.byte()]);
        }
        self.put();
        self.exact_appends(items)
    }

    /// The one-item tuple of the value just written; below protocol 2 its
    /// mark was set before the value.
    fn fresh_tuple1(&mut self) {
        self.out.op(if self.proto >= 2 {
            Opcode::Tuple1
        } else {
            Opcode::Tuple
        });
        self.put();
    }

    fn global_named(&mut self, module: &str, name: &str) -> Result<(), PickleError> {
        // A global made by the writer, not one in the tree: it is in the
        // memo as CPython's would be.
        let key = (module.to_string(), name.to_string());
        if let Some(&index) = self.globals.get(&key) {
            self.get(index);
            return Ok(());
        }
        self.global(module, name)?;
        let index = self.put();
        self.globals.insert(key, index);
        Ok(())
    }

    fn global(&mut self, module: &str, name: &str) -> Result<(), PickleError> {
        if self.proto >= 4 {
            self.text(module);
            self.text(name);
            self.out.op(Opcode::StackGlobal);
            return Ok(());
        }
        // A nested name, which `GLOBAL` cannot find before protocol 4:
        // `getattr(parent, last)`, as CPython writes it.
        if let Some((parent, last)) = name.rsplit_once('.') {
            self.global_named("builtins", "getattr")?;
            if self.proto < 2 {
                self.out.op(Opcode::Mark);
            }
            self.global(module, parent)?;
            // CPython's memo holds the name by identity: one split off
            // is a new string each time, but for a one-character name,
            // which is a shared singleton.
            let mut chars = last.chars();
            if matches!((chars.next(), chars.next()), (Some(c), None) if u32::from(c) < 256) {
                self.text(last);
            } else {
                self.str(last);
                self.put();
            }
            if self.proto >= 2 {
                self.out.op(Opcode::Tuple2);
            } else {
                self.out.op(Opcode::Tuple);
            }
            self.out.op(Opcode::Reduce);
            return Ok(());
        }
        let (module, name) = if self.proto < 3 {
            python2_global(module, name)
        } else {
            (module, name)
        };
        if module.contains('\n') || name.contains('\n') {
            return Err(shape("a Global whose name holds a newline"));
        }
        self.out.write(format!("c{module}\n{name}\n").as_bytes());
        Ok(())
    }

    /// A string written through the memo by its text.
    fn text(&mut self, value: &str) {
        if let Some(&index) = self.texts.get(value) {
            self.get(index);
            return;
        }
        self.str(value);
        let index = self.put();
        self.texts.insert(value.to_string(), index);
    }

    fn str(&mut self, value: &str) {
        let data = value.as_bytes();
        if self.proto == 0 {
            let mut line = vec![Opcode::Unicode.byte()];
            line.extend(raw_unicode_escaped(value));
            line.push(b'\n');
            self.out.write(&line);
            return;
        }
        let n = data.len();
        if n < 256 && self.proto >= 4 {
            self.out
                .payload(&[Opcode::ShortBinUnicode.byte(), n as u8], data);
        } else if n > u32::MAX as usize && self.proto >= 4 {
            let mut header = vec![Opcode::BinUnicode8.byte()];
            header.extend_from_slice(&(n as u64).to_le_bytes());
            self.out.payload(&header, data);
        } else {
            let mut header = vec![Opcode::BinUnicode.byte()];
            header.extend_from_slice(&(n as u32).to_le_bytes());
            self.out.payload(&header, data);
        }
    }

    fn bytes(&mut self, id: NodeId, node: &Node) -> Result<(), PickleError> {
        let latin1 = text(node, "latin1")?;
        let data = latin1_bytes(latin1).ok_or_else(|| shape("Bytes past U+00FF"))?;
        self.bytes_value(&data, latin1)?;
        self.memo.insert(id, self.next - 1);
        Ok(())
    }

    /// Bytes, as the protocol spells them, and then put in the memo.
    fn bytes_value(&mut self, data: &[u8], latin1: &str) -> Result<(), PickleError> {
        if self.proto < 3 {
            // Before bytes had opcodes, CPython reduces them: `bytes()`, or
            // `_codecs.encode(text, 'latin1')`.
            if data.is_empty() {
                self.global_named("builtins", "bytes")?;
                self.empty_tuple();
            } else {
                self.global_named("_codecs", "encode")?;
                if self.proto < 2 {
                    self.out.op(Opcode::Mark);
                }
                self.str(latin1);
                self.put();
                self.text("latin1");
                if self.proto >= 2 {
                    self.out.op(Opcode::Tuple2);
                } else {
                    self.out.op(Opcode::Tuple);
                }
                self.put();
            }
            self.out.op(Opcode::Reduce);
            self.put();
            return Ok(());
        }
        let n = data.len();
        if n < 256 {
            self.out
                .payload(&[Opcode::ShortBinBytes.byte(), n as u8], data);
        } else if n > u32::MAX as usize && self.proto >= 4 {
            let mut header = vec![Opcode::BinBytes8.byte()];
            header.extend_from_slice(&(n as u64).to_le_bytes());
            self.out.payload(&header, data);
        } else {
            let mut header = vec![Opcode::BinBytes.byte()];
            header.extend_from_slice(&(n as u32).to_le_bytes());
            self.out.payload(&header, data);
        }
        self.put();
        Ok(())
    }

    fn empty_tuple(&mut self) {
        if self.proto >= 1 {
            self.out.op(Opcode::EmptyTuple);
        } else {
            self.out.write(&[Opcode::Mark.byte(), Opcode::Tuple.byte()]);
        }
    }

    fn byte_array(&mut self, id: NodeId, node: &Node) -> Result<(), PickleError> {
        let latin1 = text(node, "latin1")?;
        let data = latin1_bytes(latin1).ok_or_else(|| shape("a ByteArray past U+00FF"))?;
        if self.proto >= 5 {
            let mut header = vec![Opcode::ByteArray8.byte()];
            header.extend_from_slice(&(data.len() as u64).to_le_bytes());
            self.out.payload(&header, &data);
            self.memoize(id);
            return Ok(());
        }
        // bytearray(b'...'), as CPython's pickle spells one, and
        // bytearray() for one that holds nothing.
        self.global_named("builtins", "bytearray")?;
        if data.is_empty() {
            self.empty_tuple();
        } else {
            if self.proto < 2 {
                self.out.op(Opcode::Mark);
            }
            self.bytes_value(&data, latin1)?;
            self.fresh_tuple1();
        }
        self.out.op(Opcode::Reduce);
        self.memoize(id);
        Ok(())
    }

    fn int(&mut self, n: i64) {
        if self.proto >= 1 {
            if (0..=0xff).contains(&n) {
                self.out.write(&[Opcode::BinInt1.byte(), n as u8]);
                return;
            }
            if (0..=0xffff).contains(&n) {
                self.out.op(Opcode::BinInt2);
                self.out.write(&(n as u16).to_le_bytes());
                return;
            }
            if (i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(&n) {
                self.out.op(Opcode::BinInt);
                self.out.write(&(n as i32).to_le_bytes());
                return;
            }
        }
        self.long(&le_of_i64(n), &n.to_string());
    }

    fn long(&mut self, bytes: &[u8], digits: &str) {
        if self.proto >= 2 {
            if bytes.len() < 256 {
                self.out.write(&[Opcode::Long1.byte(), bytes.len() as u8]);
            } else {
                self.out.op(Opcode::Long4);
                self.out.write(&(bytes.len() as i32).to_le_bytes());
            }
            self.out.write(bytes);
        } else if digits.parse::<i32>().is_ok() {
            self.out.write(format!("I{digits}\n").as_bytes());
        } else {
            self.out.write(format!("L{digits}L\n").as_bytes());
        }
    }
}

/// `value` as Python's `repr()` writes a float: the shortest digits that
/// read back to it, in positional notation for exponents from -4 to 15 and
/// as `1e+300` beyond.
fn float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.into();
    }
    // Rust's `{:e}` gives the same shortest digits, as `1.5e0`.
    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` writes an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is a number");
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    if (-4..16).contains(&exponent) {
        let point = exponent + 1;
        let body = if point <= 0 {
            format!("0.{}{digits}", "0".repeat((-point) as usize))
        } else if point as usize >= digits.len() {
            format!("{digits}{}.0", "0".repeat(point as usize - digits.len()))
        } else {
            format!(
                "{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        };
        return format!("{sign}{body}");
    }
    let (first, rest) = digits.split_at(1);
    let rest = if rest.is_empty() {
        String::new()
    } else {
        format!(".{rest}")
    };
    let mark = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{first}{rest}e{mark}{:02}", exponent.abs())
}

/// The text as protocol 0 writes it: `raw-unicode-escape` of it with the
/// characters that would end or confuse the line escaped.
fn raw_unicode_escaped(value: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len());
    for c in value.chars() {
        let code = u32::from(c);
        match c {
            '\\' | '\0' | '\n' | '\r' | '\u{1a}' => {
                out.extend(format!("\\u{code:04x}").bytes());
            }
            _ if code <= 0xff => out.push(code as u8),
            _ if code <= 0xffff => out.extend(format!("\\u{code:04x}").bytes()),
            _ => out.extend(format!("\\U{code:08x}").bytes()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::float_repr;

    #[test]
    fn floats_are_written_as_python_reprs_them() {
        for (value, repr) in [
            (1.5, "1.5"),
            (-0.0, "-0.0"),
            (1e300, "1e+300"),
            (1e16, "1e+16"),
            (1e15, "1000000000000000.0"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (123.456, "123.456"),
            (-2.5e-7, "-2.5e-07"),
            (f64::INFINITY, "inf"),
        ] {
            assert_eq!(float_repr(value), repr);
        }
    }
}
