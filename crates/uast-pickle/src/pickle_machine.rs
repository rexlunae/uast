use std::collections::{HashMap, HashSet};

use uast_core::{AttributeValue, PickleNode};

use crate::big_int::{decimal_of_le, i64_of_le};
use crate::{Batch, Opcode, PickleError, PickleGraph, Protocol, VertexId, latin1_text};

/// The pickle machine, run over the opcodes without making any object: what
/// it pushes are vertices of the graph the opcodes describe.
pub(crate) struct PickleMachine<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) at: usize,
    pub(crate) graph: PickleGraph,
    pub(crate) protocol: Option<u8>,
    /// Whether an opcode protocol 1 added was read: a pickle naming no
    /// protocol was then written in protocol 1.
    pub(crate) binary: bool,
    /// Whether globals and calls are kept as written: a Python 2 name not
    /// mapped to Python 3's, a call that spells a plain value (`set([...])`
    /// before protocol 4 and the like) not read as that value.
    pub(crate) as_written: bool,
    stack: Vec<VertexId>,
    /// Where each open mark stands in `stack`.
    marks: Vec<usize>,
    memo: HashMap<u64, VertexId>,
    /// The vertices put in the memo, which a later opcode can reach again.
    memoized: HashSet<VertexId>,
    buffers: i64,
    /// Where the opcode being run starts, for errors.
    start: usize,
    /// The opcodes that added items to each list, dict and object's
    /// `Extend` or `Update`, in order: what a later item's hooks see of the
    /// container depends on where one mutation ends and the next begins.
    batches: HashMap<VertexId, Vec<Batch>>,
}

impl<'a> PickleMachine<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            graph: PickleGraph::new(),
            protocol: None,
            binary: false,
            as_written: false,
            stack: Vec::new(),
            marks: Vec::new(),
            memo: HashMap::new(),
            memoized: HashSet::new(),
            buffers: 0,
            start: 0,
            batches: HashMap::new(),
        }
    }

    /// Runs opcodes up to and through `STOP`, and gives the value it stops
    /// with.
    pub(crate) fn run(&mut self) -> Result<VertexId, PickleError> {
        loop {
            self.start = self.at;
            let byte = *self
                .data
                .get(self.at)
                .ok_or(PickleError::Truncated { offset: self.at })?;
            let op = Opcode::from_byte(byte).ok_or(PickleError::UnknownOpcode {
                offset: self.at,
                byte,
            })?;
            self.at += 1;
            self.binary |= op.shows_protocol_1();
            if op == Opcode::Stop {
                return self.pop();
            }
            self.step(op)?;
        }
    }

    fn step(&mut self, op: Opcode) -> Result<(), PickleError> {
        use Opcode as O;
        match op {
            O::Stop => unreachable!("STOP ends the run"),
            O::Proto => {
                let n = self.take(1)?[0];
                if n > 5 {
                    return Err(PickleError::Malformed {
                        offset: self.start,
                        what: "unsupported pickle protocol",
                    });
                }
                self.protocol.get_or_insert(n);
            }
            O::Frame => {
                let n = self.u64()?;
                let end = (self.at as u64).checked_add(n);
                if end.is_none_or(|end| end > self.data.len() as u64) {
                    return Err(PickleError::Truncated { offset: self.start });
                }
            }
            O::Mark => self.marks.push(self.stack.len()),
            O::Pop => {
                if self.marks.last() == Some(&self.stack.len()) {
                    self.marks.pop();
                } else {
                    let dropped = self.pop()?;
                    self.dropped(dropped);
                }
            }
            O::PopMark => {
                for dropped in self.marked()? {
                    self.dropped(dropped);
                }
            }
            O::Dup => {
                let top = self.top()?;
                self.stack.push(top);
            }
            O::None => self.push(PickleNode::None),
            O::NewTrue => {
                let v = self.graph.boolean(true);
                self.stack.push(v);
            }
            O::NewFalse => {
                let v = self.graph.boolean(false);
                self.stack.push(v);
            }
            O::BinInt1 => {
                let n = self.take(1)?[0];
                self.int(i64::from(n));
            }
            O::BinInt2 => {
                let b = self.take(2)?;
                self.int(i64::from(u16::from_le_bytes([b[0], b[1]])));
            }
            O::BinInt => {
                let b = self.take(4)?;
                self.int(i64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])));
            }
            O::Long1 => {
                let n = usize::from(self.take(1)?[0]);
                let bytes = self.take(n)?;
                self.long(bytes);
            }
            O::Long4 => {
                let b = self.take(4)?;
                let n = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                let n = usize::try_from(n).map_err(|_| PickleError::Malformed {
                    offset: self.start,
                    what: "LONG pickle has negative byte count",
                })?;
                let bytes = self.take(n)?;
                self.long(bytes);
            }
            O::Int => {
                let line = self.line_text()?;
                let v = match line.trim() {
                    "00" => self.graph.boolean(false),
                    "01" => self.graph.boolean(true),
                    digits => self.digits(digits)?,
                };
                self.stack.push(v);
            }
            O::Long => {
                let line = self.line_text()?;
                let digits = line.trim();
                let digits = digits.strip_suffix('L').unwrap_or(digits);
                let v = self.digits(digits)?;
                self.stack.push(v);
            }
            O::BinFloat => {
                let b = self.take(8)?;
                let mut word = [0u8; 8];
                word.copy_from_slice(b);
                let v = self.graph.float(f64::from_be_bytes(word));
                self.stack.push(v);
            }
            O::Float => {
                let line = self.line_text()?;
                let value: f64 = line.trim().parse().map_err(|_| PickleError::Malformed {
                    offset: self.start,
                    what: "could not convert string to float",
                })?;
                let v = self.graph.float(value);
                self.stack.push(v);
            }
            O::ShortBinUnicode => {
                let n = usize::from(self.take(1)?[0]);
                self.unicode(n)?;
            }
            O::BinUnicode => {
                let n = self.u32()? as usize;
                self.unicode(n)?;
            }
            O::BinUnicode8 => {
                let n = self.size8()?;
                self.unicode(n)?;
            }
            O::Unicode => {
                let line = self.line()?;
                let text = raw_unicode_escape(line).ok_or(PickleError::Malformed {
                    offset: self.start,
                    what: "malformed \\N character escape",
                })?;
                let v = self.graph.str(&text);
                self.stack.push(v);
            }
            O::ShortBinBytes => {
                let n = usize::from(self.take(1)?[0]);
                let bytes = self.take(n)?;
                let v = self.graph.bytes(bytes);
                self.stack.push(v);
            }
            O::BinBytes => {
                let n = self.u32()? as usize;
                let bytes = self.take(n)?;
                let v = self.graph.bytes(bytes);
                self.stack.push(v);
            }
            O::BinBytes8 => {
                let n = self.size8()?;
                let bytes = self.take(n)?;
                let v = self.graph.bytes(bytes);
                self.stack.push(v);
            }
            O::ByteArray8 => {
                let n = self.size8()?;
                let bytes = self.take(n)?;
                let v = self.graph.byte_array(bytes);
                self.stack.push(v);
            }
            // A Python 2 `str`: its bytes, read as the text they spell in
            // Latin-1.
            O::ShortBinString => {
                let n = usize::from(self.take(1)?[0]);
                let bytes = self.take(n)?;
                let v = self.graph.str(&latin1_text(bytes));
                self.stack.push(v);
            }
            O::BinString => {
                let b = self.take(4)?;
                let n = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                let n = usize::try_from(n).map_err(|_| PickleError::Malformed {
                    offset: self.start,
                    what: "BINSTRING pickle has negative byte count",
                })?;
                let bytes = self.take(n)?;
                let v = self.graph.str(&latin1_text(bytes));
                self.stack.push(v);
            }
            O::String => {
                let line = self.line()?;
                let bytes = quoted_string(line).ok_or(PickleError::Malformed {
                    offset: self.start,
                    what: "the STRING opcode argument must be quoted",
                })?;
                let v = self.graph.str(&latin1_text(&bytes));
                self.stack.push(v);
            }
            O::EmptyTuple => self.push(PickleNode::Tuple),
            O::Tuple1 | O::Tuple2 | O::Tuple3 => {
                let n = match op {
                    O::Tuple1 => 1,
                    O::Tuple2 => 2,
                    _ => 3,
                };
                if self.stack.len() < self.floor() + n {
                    return Err(PickleError::StackUnderflow { offset: self.start });
                }
                let items = self.stack.split_off(self.stack.len() - n);
                let v = self.graph.holding(PickleNode::Tuple, items);
                self.stack.push(v);
            }
            O::Tuple => {
                let items = self.marked()?;
                let v = self.graph.holding(PickleNode::Tuple, items);
                self.stack.push(v);
            }
            O::EmptyList => self.push(PickleNode::List),
            O::List => {
                let items = self.marked()?;
                let n = items.len();
                let v = self.graph.holding(PickleNode::List, items);
                self.batched(v, Batch::Made(n));
                self.stack.push(v);
            }
            O::Append => {
                let item = self.pop()?;
                self.extend(vec![item], false)?;
            }
            O::Appends => {
                let items = self.marked()?;
                self.extend(items, true)?;
            }
            O::EmptyDict => self.push(PickleNode::Dict),
            O::Dict => {
                let items = self.marked()?;
                let entries = self.entries(items)?;
                let n = entries.len();
                let v = self.graph.holding(PickleNode::Dict, entries);
                self.batched(v, Batch::Made(n));
                self.stack.push(v);
            }
            O::SetItem => {
                let value = self.pop()?;
                let key = self.pop()?;
                self.update(vec![key, value], false)?;
            }
            O::SetItems => {
                let items = self.marked()?;
                self.update(items, true)?;
            }
            O::EmptySet => self.push(PickleNode::Set),
            O::AddItems => {
                let items = self.marked()?;
                let set = self.top()?;
                if self.graph.vertex(set).kind != PickleNode::Set {
                    return Err(self.unsupported("ADDITEMS onto a value that is not a set"));
                }
                for item in items {
                    self.graph.push_child(set, item);
                }
            }
            O::FrozenSet => {
                let items = self.marked()?;
                let v = self.graph.holding(PickleNode::FrozenSet, items);
                self.stack.push(v);
            }
            O::Global => {
                let module = self.line_text()?;
                let name = self.line_text()?;
                let v = self.global(&module, &name);
                self.stack.push(v);
            }
            O::StackGlobal => {
                let name = self.pop()?;
                let module = self.pop()?;
                let (Some(module), Some(name)) = (self.text_of(module), self.text_of(name)) else {
                    return Err(PickleError::Malformed {
                        offset: self.start,
                        what: "STACK_GLOBAL requires str",
                    });
                };
                let v = self.global(&module, &name);
                self.stack.push(v);
            }
            O::Reduce => {
                let args = self.pop()?;
                let callable = self.pop()?;
                let reduced = if self.as_written {
                    None
                } else {
                    self.reduced_value(callable, args)
                };
                let v = match reduced {
                    Some(v) => v,
                    None => self.graph.holding(PickleNode::Call, vec![callable, args]),
                };
                self.stack.push(v);
            }
            O::NewObj => {
                let args = self.pop()?;
                let class = self.pop()?;
                let v = self.graph.holding(PickleNode::New, vec![class, args]);
                self.stack.push(v);
            }
            O::NewObjEx => {
                let keywords = self.pop()?;
                let args = self.pop()?;
                let class = self.pop()?;
                let keywords = self.graph.holding(PickleNode::Keywords, vec![keywords]);
                let v = self
                    .graph
                    .holding(PickleNode::New, vec![class, args, keywords]);
                self.stack.push(v);
            }
            O::Obj => {
                let mut items = self.marked()?;
                if items.is_empty() {
                    return Err(PickleError::StackUnderflow { offset: self.start });
                }
                let args = items.split_off(1);
                let args = self.graph.holding(PickleNode::Tuple, args);
                let v = self
                    .graph
                    .holding(PickleNode::Instance, vec![items[0], args]);
                self.stack.push(v);
            }
            O::Inst => {
                let module = self.line_text()?;
                let name = self.line_text()?;
                let items = self.marked()?;
                let class = self.global(&module, &name);
                let args = self.graph.holding(PickleNode::Tuple, items);
                let v = self.graph.holding(PickleNode::Instance, vec![class, args]);
                self.stack.push(v);
            }
            O::Build => {
                let state = self.pop()?;
                let object = self.top()?;
                if !self.is_object(object) {
                    return Err(self.unsupported("BUILD onto a value that is not an object"));
                }
                self.graph.fill(object, PickleNode::Build, vec![state]);
            }
            O::PersId => {
                let pid = self.line_text()?;
                let pid = self.graph.str(&pid);
                let v = self.graph.holding(PickleNode::Persistent, vec![pid]);
                self.stack.push(v);
            }
            O::BinPersId => {
                let pid = self.pop()?;
                let v = self.graph.holding(PickleNode::Persistent, vec![pid]);
                self.stack.push(v);
            }
            O::Ext1 | O::Ext2 | O::Ext4 => {
                let code = match op {
                    O::Ext1 => i64::from(self.take(1)?[0]),
                    O::Ext2 => {
                        let b = self.take(2)?;
                        i64::from(u16::from_le_bytes([b[0], b[1]]))
                    }
                    _ => {
                        let b = self.take(4)?;
                        i64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    }
                };
                let v = self.graph.add(
                    PickleNode::Extension,
                    vec![("code".into(), AttributeValue::Integer(code))],
                    Vec::new(),
                );
                self.stack.push(v);
            }
            O::NextBuffer => {
                let v = self.graph.add(
                    PickleNode::Buffer,
                    vec![
                        ("index".into(), AttributeValue::Integer(self.buffers)),
                        ("readonly".into(), AttributeValue::Flag(false)),
                    ],
                    Vec::new(),
                );
                self.buffers += 1;
                self.stack.push(v);
            }
            O::ReadOnlyBuffer => {
                let top = self.top()?;
                if self.graph.vertex(top).kind != PickleNode::Buffer {
                    return Err(self.unsupported("READONLY_BUFFER of an in-band buffer"));
                }
                self.graph
                    .set_attribute(top, "readonly", AttributeValue::Flag(true));
            }
            O::Put => {
                let line = self.line_text()?;
                let key = self.memo_key(&line)?;
                self.put(key)?;
            }
            O::BinPut => {
                let key = u64::from(self.take(1)?[0]);
                self.put(key)?;
            }
            O::LongBinPut => {
                let key = u64::from(self.u32()?);
                self.put(key)?;
            }
            O::Memoize => {
                let key = self.memo.len() as u64;
                self.put(key)?;
            }
            O::Get => {
                let line = self.line_text()?;
                let key = self.memo_key(&line)?;
                self.get(key)?;
            }
            O::BinGet => {
                let key = u64::from(self.take(1)?[0]);
                self.get(key)?;
            }
            O::LongBinGet => {
                let key = u64::from(self.u32()?);
                self.get(key)?;
            }
        }
        Ok(())
    }

    /// The `n` bytes at the cursor, which moves past them.
    fn take(&mut self, n: usize) -> Result<&'a [u8], PickleError> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.data.len())
            .ok_or(PickleError::Truncated { offset: self.start })?;
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    fn u32(&mut self) -> Result<u32, PickleError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, PickleError> {
        let b = self.take(8)?;
        let mut word = [0u8; 8];
        word.copy_from_slice(b);
        Ok(u64::from_le_bytes(word))
    }

    fn size8(&mut self) -> Result<usize, PickleError> {
        let n = self.u64()?;
        usize::try_from(n).map_err(|_| PickleError::Truncated { offset: self.start })
    }

    /// The bytes up to the next newline, which the cursor moves past.
    fn line(&mut self) -> Result<&'a [u8], PickleError> {
        let rest = &self.data[self.at..];
        let n = rest
            .iter()
            .position(|&b| b == b'\n')
            .ok_or(PickleError::Truncated { offset: self.start })?;
        self.at += n + 1;
        Ok(&rest[..n])
    }

    fn line_text(&mut self) -> Result<String, PickleError> {
        let line = self.line()?;
        std::str::from_utf8(line)
            .map(str::to_string)
            .map_err(|_| PickleError::Malformed {
                offset: self.start,
                what: "a line operand that is not UTF-8",
            })
    }

    fn unicode(&mut self, n: usize) -> Result<(), PickleError> {
        let bytes = self.take(n)?;
        let text = std::str::from_utf8(bytes).map_err(|_| PickleError::Malformed {
            offset: self.start,
            what: "a string that is not UTF-8",
        })?;
        let v = self.graph.str(text);
        self.stack.push(v);
        Ok(())
    }

    fn int(&mut self, value: i64) {
        let v = self.graph.int(value);
        self.stack.push(v);
    }

    fn long(&mut self, bytes: &[u8]) {
        let v = match i64_of_le(bytes) {
            Some(value) => self.graph.int(value),
            None => self
                .graph
                .int_digits(&decimal_of_le(bytes))
                .expect("decimal digits are an integer"),
        };
        self.stack.push(v);
    }

    fn digits(&mut self, digits: &str) -> Result<VertexId, PickleError> {
        self.graph.int_digits(digits).ok_or(PickleError::Malformed {
            offset: self.start,
            what: "invalid literal for int()",
        })
    }

    fn memo_key(&self, line: &str) -> Result<u64, PickleError> {
        line.trim().parse().map_err(|_| PickleError::Malformed {
            offset: self.start,
            what: "a memo key that is not a number",
        })
    }

    fn push(&mut self, kind: PickleNode) {
        let v = self.graph.holding(kind, Vec::new());
        self.stack.push(v);
    }

    /// Where the values above the innermost mark start.
    fn floor(&self) -> usize {
        self.marks.last().copied().unwrap_or(0)
    }

    fn pop(&mut self) -> Result<VertexId, PickleError> {
        if self.stack.len() <= self.floor() {
            return Err(PickleError::StackUnderflow { offset: self.start });
        }
        Ok(self
            .stack
            .pop()
            .expect("the stack holds a value above the mark"))
    }

    fn top(&self) -> Result<VertexId, PickleError> {
        if self.stack.len() <= self.floor() {
            return Err(PickleError::StackUnderflow { offset: self.start });
        }
        Ok(*self
            .stack
            .last()
            .expect("the stack holds a value above the mark"))
    }

    /// The values pushed since the innermost mark, which closes.
    fn marked(&mut self) -> Result<Vec<VertexId>, PickleError> {
        let mark = self
            .marks
            .pop()
            .ok_or(PickleError::NoMark { offset: self.start })?;
        Ok(self.stack.split_off(mark))
    }

    fn put(&mut self, key: u64) -> Result<(), PickleError> {
        let top = self.top()?;
        self.memo.insert(key, top);
        self.memoized.insert(top);
        Ok(())
    }

    fn get(&mut self, key: u64) -> Result<(), PickleError> {
        let v = *self.memo.get(&key).ok_or(PickleError::MemoMissing {
            offset: self.start,
            key,
        })?;
        self.stack.push(v);
        Ok(())
    }

    /// A global, under the name Python 3 has for a Python 2 one when the
    /// pickle is of a protocol Python 2 wrote (CPython's `fix_imports`).
    fn global(&mut self, module: &str, name: &str) -> VertexId {
        let (module, name) = if self.protocol.unwrap_or(0) < 3 && !self.as_written {
            python3_global(module, name)
        } else {
            (module, name)
        };
        self.graph.global(module, name)
    }

    /// The value a call makes, when it is how a protocol without an opcode
    /// for that value spells it: `set([...])` and `frozenset([...])` before
    /// protocol 4, `bytes()` and `_codecs.encode(text, 'latin1')` before 3,
    /// `bytearray(...)` before 5, and `getattr(parent, name)` for a nested
    /// global before 4. The tree holds the value, and the writer
    /// spells it again as the protocol it writes must.
    fn reduced_value(&mut self, callable: VertexId, args: VertexId) -> Option<VertexId> {
        let global = self.graph.vertex(callable);
        if global.kind != PickleNode::Global {
            return None;
        }
        let module = global
            .attribute("module")
            .and_then(AttributeValue::as_text)?;
        let name = global.attribute("name").and_then(AttributeValue::as_text)?;
        let arguments = self.graph.vertex(args);
        if arguments.kind != PickleNode::Tuple {
            return None;
        }
        let items: Vec<VertexId> = arguments.children.clone();
        let texts: Vec<Option<String>> = items.iter().map(|&v| self.text_of(v)).collect();
        match (module, name, items.as_slice()) {
            ("builtins", "set" | "frozenset", [list])
                if self.graph.vertex(*list).kind == PickleNode::List =>
            {
                let kind = if name == "set" {
                    PickleNode::Set
                } else {
                    PickleNode::FrozenSet
                };
                let elements = self.graph.vertex(*list).children.clone();
                Some(self.graph.holding(kind, elements))
            }
            ("builtins", "bytes", []) => Some(self.graph.bytes(&[])),
            // A nested global before protocol 4: `getattr(parent, name)`.
            ("builtins", "getattr", [parent, _])
                if self.graph.vertex(*parent).kind == PickleNode::Global =>
            {
                let last = texts[1].as_ref()?;
                let parent = self.graph.vertex(*parent);
                let module = parent
                    .attribute("module")
                    .and_then(AttributeValue::as_text)?
                    .to_string();
                let name = parent.attribute("name").and_then(AttributeValue::as_text)?;
                let name = format!("{name}.{last}");
                Some(self.graph.global(&module, &name))
            }
            ("_codecs", "encode", [_, _]) => {
                let (Some(text), Some(codec)) = (&texts[0], &texts[1]) else {
                    return None;
                };
                if !matches!(codec.as_str(), "latin1" | "latin-1") {
                    return None;
                }
                let bytes = crate::latin1_bytes(text)?;
                Some(self.graph.bytes(&bytes))
            }
            ("builtins", "bytearray", []) => Some(self.graph.byte_array(&[])),
            ("builtins", "bytearray", [data]) => {
                let vertex = self.graph.vertex(*data);
                if vertex.kind != PickleNode::Bytes {
                    return None;
                }
                let latin1 = vertex
                    .attribute("latin1")
                    .and_then(AttributeValue::as_text)?;
                let bytes = crate::latin1_bytes(latin1)?;
                Some(self.graph.byte_array(&bytes))
            }
            ("builtins", "bytearray", [_, _]) => {
                let (Some(text), Some(codec)) = (&texts[0], &texts[1]) else {
                    return None;
                };
                if !matches!(codec.as_str(), "latin1" | "latin-1") {
                    return None;
                }
                let bytes = crate::latin1_bytes(text)?;
                Some(self.graph.byte_array(&bytes))
            }
            _ => None,
        }
    }

    fn text_of(&self, v: VertexId) -> Option<String> {
        let vertex = self.graph.vertex(v);
        (vertex.kind == PickleNode::Str)
            .then(|| vertex.attribute("value").and_then(AttributeValue::as_text))
            .flatten()
            .map(str::to_string)
    }

    /// Whether `v` is an object a fill can apply to.
    fn is_object(&self, v: VertexId) -> bool {
        matches!(
            self.graph.vertex(v).kind,
            PickleNode::Call | PickleNode::New | PickleNode::Instance
        )
    }

    fn unsupported(&self, what: &'static str) -> PickleError {
        PickleError::Unsupported {
            offset: self.start,
            what,
        }
    }

    /// `APPEND` and `APPENDS`: items of a list, or appended to an object.
    /// `marked` for `APPENDS`.
    fn extend(&mut self, items: Vec<VertexId>, marked: bool) -> Result<(), PickleError> {
        let target = self.top()?;
        let n = items.len();
        let added = match self.graph.vertex(target).kind {
            PickleNode::List => {
                for item in items {
                    self.graph.push_child(target, item);
                }
                target
            }
            _ if self.is_object(target) => self.graph.fill(target, PickleNode::Extend, items),
            _ => return Err(self.unsupported("APPENDS onto a value that is not a list")),
        };
        self.batched(added, if marked { Batch::Marked(n) } else { Batch::One });
        Ok(())
    }

    /// `SETITEM` and `SETITEMS`: entries of a dict, or set on an object.
    /// `marked` for `SETITEMS`.
    fn update(&mut self, items: Vec<VertexId>, marked: bool) -> Result<(), PickleError> {
        let entries = self.entries(items)?;
        let target = self.top()?;
        let n = entries.len();
        let added = match self.graph.vertex(target).kind {
            PickleNode::Dict => {
                for entry in entries {
                    self.graph.push_child(target, entry);
                }
                target
            }
            _ if self.is_object(target) => self.graph.fill(target, PickleNode::Update, entries),
            _ => return Err(self.unsupported("SETITEMS onto a value that is not a dict")),
        };
        self.batched(added, if marked { Batch::Marked(n) } else { Batch::One });
        Ok(())
    }

    /// Notes the opcode that added items to `v`.
    fn batched(&mut self, v: VertexId, batch: Batch) {
        self.batches.entry(v).or_default().push(batch);
    }

    /// Marks each list, dict, `Extend` and `Update` whose items were added
    /// otherwise than CPython adds them in `protocol` with its `batches`:
    /// the opcodes that added them, in order, so that a reader makes and
    /// adds them as the unpickler would and a writer spells them again.
    pub(crate) fn mark_batches(&mut self, protocol: Protocol) {
        for (&v, batches) in &self.batches {
            let exact = matches!(
                self.graph.vertex(v).kind,
                PickleNode::List | PickleNode::Dict
            );
            let total = batches.iter().map(|b| b.len()).sum();
            if *batches != Batch::usual(total, protocol.number(), exact) {
                self.graph.set_attribute(
                    v,
                    "batches",
                    AttributeValue::Text(Batch::spell_all(batches)),
                );
            }
        }
    }

    fn entries(&mut self, items: Vec<VertexId>) -> Result<Vec<VertexId>, PickleError> {
        if !items.len().is_multiple_of(2) {
            return Err(PickleError::Malformed {
                offset: self.start,
                what: "odd number of items for DICT",
            });
        }
        Ok(items
            .chunks(2)
            .map(|pair| self.graph.holding(PickleNode::Entry, pair.to_vec()))
            .collect())
    }

    /// A value `POP` drops. A call nothing kept, whose first argument is an
    /// object made before it, was made for its effect on that object (a
    /// reduce's state setter: `setter(obj, state)`), and that object keeps
    /// it as an `Effect`. Anything else dropped is gone.
    fn dropped(&mut self, v: VertexId) {
        let vertex = self.graph.vertex(v);
        if vertex.kind != PickleNode::Call || self.memoized.contains(&v) {
            return;
        }
        let (callable, args) = (vertex.children[0], vertex.children[1]);
        let arguments = self.graph.vertex(args);
        let Some(&object) = arguments.children.first() else {
            return;
        };
        // The object was made before the call that sets it: the call is
        // the newer vertex. (The callable may be older still, when the memo
        // gives back one an earlier object's setter used.)
        if arguments.kind == PickleNode::Tuple && object < v && self.is_object(object) {
            self.graph
                .fill(object, PickleNode::Effect, vec![callable, args]);
        }
    }
}

/// The bytes a `STRING` operand spells: a quoted Python 2 literal, with its
/// backslash escapes.
fn quoted_string(line: &[u8]) -> Option<Vec<u8>> {
    let line = line.trim_ascii_end();
    let (&first, rest) = line.split_first()?;
    let (&last, inner) = rest.split_last()?;
    if first != last || !(first == b'\'' || first == b'"') {
        return None;
    }
    let mut out = Vec::with_capacity(inner.len());
    let mut i = 0;
    while i < inner.len() {
        let b = inner[i];
        i += 1;
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let e = *inner.get(i)?;
        i += 1;
        match e {
            b'\n' => {}
            b'\\' | b'\'' | b'"' => out.push(e),
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'v' => out.push(11),
            b'x' => {
                let hex = inner.get(i..i + 2)?;
                out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
                i += 2;
            }
            b'0'..=b'7' => {
                let mut value = u32::from(e - b'0');
                for _ in 0..2 {
                    match inner.get(i) {
                        Some(&d @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(d - b'0');
                            i += 1;
                        }
                        _ => break,
                    }
                }
                out.push(value as u8);
            }
            other => {
                out.push(b'\\');
                out.push(other);
            }
        }
    }
    Some(out)
}

/// The text `raw-unicode-escape` bytes spell: `\uXXXX` and `\UXXXXXXXX`
/// escapes, every other byte the code point it is.
fn raw_unicode_escape(line: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let b = line[i];
        if b != b'\\' {
            out.push(char::from(b));
            i += 1;
            continue;
        }
        // A run of backslashes stays as it is, except that the last of an
        // odd run, before `u` or `U`, starts an escape.
        let run = line[i..].iter().take_while(|&&c| c == b'\\').count();
        let width = match line.get(i + run) {
            Some(b'u') if !run.is_multiple_of(2) => 4,
            Some(b'U') if !run.is_multiple_of(2) => 8,
            _ => {
                out.extend(std::iter::repeat_n('\\', run));
                i += run;
                continue;
            }
        };
        out.extend(std::iter::repeat_n('\\', run - 1));
        i += run - 1;
        let hex = line.get(i + 2..i + 2 + width)?;
        let code = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
        out.push(char::from_u32(code)?);
        i += 2 + width;
    }
    Some(out)
}

/// The module and name Python 3 has for a global of Python 2, the inverse
/// of the writer's mapping.
pub fn python3_global<'a>(module: &'a str, name: &'a str) -> (&'a str, &'a str) {
    match (module, name) {
        ("__builtin__", "unicode" | "basestring") => ("builtins", "str"),
        ("__builtin__", "long") => ("builtins", "int"),
        ("__builtin__", "xrange") => ("builtins", "range"),
        ("itertools", "izip") => ("builtins", "zip"),
        ("itertools", "imap") => ("builtins", "map"),
        ("itertools", "ifilter") => ("builtins", "filter"),
        ("__builtin__", "reduce") => ("functools", "reduce"),
        _ => (python3_module(module), name),
    }
}

/// The module Python 3 has for a Python 2 one.
fn python3_module(module: &str) -> &str {
    match module {
        "__builtin__" => "builtins",
        "copy_reg" => "copyreg",
        "Queue" => "queue",
        "SocketServer" => "socketserver",
        "ConfigParser" => "configparser",
        "repr" => "reprlib",
        "cPickle" => "_pickle",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::raw_unicode_escape;

    #[test]
    fn only_an_odd_run_of_backslashes_escapes() {
        assert_eq!(raw_unicode_escape(br"A").as_deref(), Some("A"));
        assert_eq!(raw_unicode_escape(br"\\u0041").as_deref(), Some(r"\\u0041"));
        assert_eq!(raw_unicode_escape(br"\\A").as_deref(), Some(r"\\A"));
        assert_eq!(raw_unicode_escape(br"\\u00").as_deref(), Some(r"\\u00"));
        assert_eq!(raw_unicode_escape(br"a\\").as_deref(), Some(r"a\\"));
        assert_eq!(raw_unicode_escape(br"\u00"), None);
    }
}
