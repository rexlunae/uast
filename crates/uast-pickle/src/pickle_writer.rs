use std::collections::{HashMap, HashSet};

use uast_core::{AttributeValue, NodeId};

use serde::{Deserialize, Serialize};
use uast_core::{PickleNode, Tree};

use crate::framer::Framer;
use crate::opcode_writer::{Writer, integer, shape};
use crate::{Opcode, PickleError, Protocol};

/// A writer of pickle trees as opcodes.
///
/// It chooses opcodes as CPython's `_pickle` does for the same objects, so a
/// tree read from CPython's pickle writes the same bytes again: the memo
/// holds every value that is not plain, in the order its opcodes end; lists,
/// dicts and sets go in batches of a thousand; protocol 4 on is cut into
/// frames of 64 KiB, with larger payloads between them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickleWriter;

impl PickleWriter {
    /// The bytes of the pickle `tree` holds, in `protocol`, or in the one
    /// its `Pickle` node names.
    pub fn write(tree: &Tree, protocol: Option<Protocol>) -> Result<Vec<u8>, PickleError> {
        let body = tree.body().ok_or_else(|| shape("a root with no body"))?;
        let pickle = tree.node(body);
        if PickleNode::from_type(pickle.node_type) != Some(PickleNode::Pickle) {
            return Err(shape("a body that is not a Pickle"));
        }
        let protocol = match protocol {
            Some(protocol) => protocol,
            None => Protocol::new(integer(pickle, "protocol")?)?,
        };
        let value = *pickle
            .children
            .first()
            .ok_or_else(|| shape("a Pickle with no value"))?;
        let mut writer = Writer {
            tree,
            proto: protocol.number(),
            out: Framer::new(),
            memo: HashMap::new(),
            texts: HashMap::new(),
            globals: HashMap::new(),
            referenced: referenced(tree),
            next: 0,
            active: HashMap::new(),
        };
        writer.header();
        writer.save(value)?;
        writer.out.op(Opcode::Stop);
        writer.out.commit();
        Ok(writer.out.out)
    }
}

/// The nodes a `Ref` of `tree` names.
fn referenced(tree: &Tree) -> HashSet<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter_map(|id| match tree.node(id).attribute("target") {
            Some(AttributeValue::NodeRef(target)) => Some(*target),
            _ => None,
        })
        .collect()
}
