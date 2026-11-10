use super::{BlockId, CallSite};
use serde::{Deserialize, Serialize};

/// One function: an entry block and the blocks control reaches from it without
/// entering another function.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Function {
    /// The label or symbol at its entry, when there is one: one that names a function
    /// if any does.
    pub name: Option<String>,
    /// The other labels or symbols at its entry (`f` and `__f` at one address).
    #[serde(default)]
    pub aliases: Vec<String>,
    pub entry: BlockId,
    /// Its blocks, in program order, the entry among them.
    pub blocks: Vec<BlockId>,
    /// The calls and tail calls its blocks make, in program order.
    pub calls: Vec<CallSite>,
}
