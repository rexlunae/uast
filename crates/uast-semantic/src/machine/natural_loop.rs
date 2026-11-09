use super::{BlockId, ControlFlowGraph, Destination, DominatorTree, Function};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A loop the control-flow graph shows: a header that dominates each block jumping
/// back to it, and every block that reaches such a block without passing the header
/// (plan step L4). Loops with one header share it.
///
/// A cycle entered at more than one block (an irreducible region) has no header that
/// dominates it, so it is no natural loop; structuring keeps a `goto` there instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaturalLoop {
    pub header: BlockId,
    /// The blocks that jump back to the header, in program order.
    pub latches: Vec<BlockId>,
    /// Its blocks, the header among them.
    pub body: BTreeSet<BlockId>,
    /// The block control usually reaches on leaving the loop: of the blocks of the
    /// function outside it that it jumps to, the one most edges lead to, the first in
    /// program order on a tie. None when the loop leaves only by returning, or never.
    pub follow: Option<BlockId>,
}

impl NaturalLoop {
    /// The natural loops of `function`, in order of header.
    pub fn find(
        graph: &ControlFlowGraph,
        function: &Function,
        dominators: &DominatorTree,
    ) -> Vec<Self> {
        let members: BTreeSet<BlockId> = function.blocks.iter().copied().collect();
        let edges_from = |block: BlockId| {
            graph
                .block(block)
                .successors
                .iter()
                .filter_map(|edge| match edge.destination {
                    Destination::Block(to) if members.contains(&to) => Some(to),
                    _ => None,
                })
        };
        let mut latches: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        for &block in &function.blocks {
            for to in edges_from(block) {
                if dominators.dominates(to, block) {
                    let list = latches.entry(to).or_default();
                    if !list.contains(&block) {
                        list.push(block);
                    }
                }
            }
        }
        let mut predecessors: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        for &block in &function.blocks {
            for to in edges_from(block) {
                predecessors.entry(to).or_default().push(block);
            }
        }
        latches
            .into_iter()
            .map(|(header, latches)| {
                let mut body = BTreeSet::from([header]);
                let mut stack = latches.clone();
                while let Some(block) = stack.pop() {
                    if body.insert(block) {
                        stack.extend(predecessors.get(&block).into_iter().flatten());
                    }
                }
                let mut exits: BTreeMap<BlockId, usize> = BTreeMap::new();
                for &block in &body {
                    for to in edges_from(block).filter(|to| !body.contains(to)) {
                        *exits.entry(to).or_default() += 1;
                    }
                }
                let most = exits.values().copied().max();
                let follow = exits
                    .into_iter()
                    .find(|&(_, count)| Some(count) == most)
                    .map(|(block, _)| block);
                Self {
                    header,
                    latches,
                    body,
                    follow,
                }
            })
            .collect()
    }
}
