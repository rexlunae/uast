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
        let mut machine = PickleMachine::new(data);
        let root = machine.run()?;
        let named = machine.protocol.unwrap_or(u8::from(machine.binary));
        let protocol = Protocol::new(i64::from(named))?;
        let end = machine.at;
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
