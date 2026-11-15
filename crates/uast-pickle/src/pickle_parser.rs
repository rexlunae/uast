use serde::{Deserialize, Serialize};
use uast_core::Uast;

use crate::pickle_machine::PickleMachine;
use crate::{ParsedPickle, PickleError, Protocol};

/// A reader for pickles, protocols 0 to 5.
///
/// It runs the opcodes the way the unpickler does but makes no object: each
/// value pushed is a vertex of the graph the opcodes describe, and the tree
/// it gives is that graph (see [`PickleNode`](uast_core::PickleNode)). The
/// memo, marks and frames say how the graph is spelled, and are read but
/// not kept.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickleParser;

impl PickleParser {
    /// Reads the pickle at the start of `data`, which may go on past it.
    pub fn read(data: &[u8]) -> Result<ParsedPickle, PickleError> {
        Self::read_with(data, false)
    }

    /// Reads the pickle at the start of `data` as [`read`](Self::read)
    /// does, but keeps its globals and calls as they are written: a Python
    /// 2 name is not mapped to Python 3's (see [`python3_global`]), and a
    /// call that spells a plain value (`set([...])` before protocol 4,
    /// `_codecs.encode(text, 'latin1')` before 3, `bytearray(...)` before 5,
    /// `getattr(parent, name)` for a nested global before 4) stays that
    /// call. An unpickler that restricts the globals it finds sees each
    /// global the pickle names, as CPython's does.
    pub fn read_as_written(data: &[u8]) -> Result<ParsedPickle, PickleError> {
        Self::read_with(data, true)
    }

    fn read_with(data: &[u8], as_written: bool) -> Result<ParsedPickle, PickleError> {
        let mut machine = PickleMachine::new(data);
        machine.as_written = as_written;
        let root = machine.run()?;
        let named = machine.protocol.unwrap_or(u8::from(machine.binary));
        let protocol = Protocol::new(i64::from(named))?;
        let end = machine.at;
        machine.mark_batches(protocol);
        let tree = machine.graph.into_tree(root, protocol)?;
        Ok(ParsedPickle { tree, end })
    }

    /// Reads one pickle that is the whole of `data`.
    pub fn parse(data: &[u8]) -> Result<Uast, PickleError> {
        let parsed = Self::read(data)?;
        if parsed.end != data.len() {
            return Err(PickleError::Malformed {
                offset: parsed.end,
                what: "bytes after the pickle's STOP",
            });
        }
        Ok(Uast::Tree(parsed.tree))
    }
}
