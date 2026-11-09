use super::{BlockId, ControlFlowGraph, Destination, Function};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The dominators or the post-dominators of one function's blocks (plan step L4).
///
/// A block `a` dominates `b` when every path from the function's entry to `b` passes
/// through `a`; it post-dominates `b` when every path from `b` out of the function
/// passes through it. A function leaves by a return, a tail call or another edge to
/// a place outside it, or a block with no successor. A block from which the function
/// never leaves (an endless loop) has no post-dominator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DominatorTree {
    /// The immediate dominator of each block that has one. The entry has none, nor
    /// does a block only the function's exit post-dominates.
    pub immediate: BTreeMap<BlockId, BlockId>,
}

/// The blocks a function's block leads to inside the function, and whether it can
/// leave the function.
fn inside(
    graph: &ControlFlowGraph,
    members: &BTreeSet<BlockId>,
    block: BlockId,
) -> (Vec<BlockId>, bool) {
    let mut next = Vec::new();
    let mut leaves = graph.block(block).successors.is_empty();
    for edge in &graph.block(block).successors {
        match edge.destination {
            Destination::Block(to) if members.contains(&to) => {
                if !next.contains(&to) {
                    next.push(to);
                }
            }
            _ => leaves = true,
        }
    }
    (next, leaves)
}

/// The immediate dominators of a graph of `count` nodes entered at `root`, by Cooper,
/// Harvey and Kennedy's iteration over reverse postorder.
fn immediate_dominators(
    count: usize,
    root: usize,
    successors: &[Vec<usize>],
) -> Vec<Option<usize>> {
    // Reverse postorder, by an explicit depth-first search.
    let mut order = Vec::with_capacity(count);
    let mut visited = vec![false; count];
    let mut stack = vec![(root, 0)];
    visited[root] = true;
    while let Some((node, next)) = stack.pop() {
        if let Some(&to) = successors[node].get(next) {
            stack.push((node, next + 1));
            if !visited[to] {
                visited[to] = true;
                stack.push((to, 0));
            }
        } else {
            order.push(node);
        }
    }
    order.reverse();
    let mut rank = vec![usize::MAX; count];
    for (index, &node) in order.iter().enumerate() {
        rank[node] = index;
    }
    let mut predecessors = vec![Vec::new(); count];
    for (from, targets) in successors.iter().enumerate() {
        for &to in targets {
            predecessors[to].push(from);
        }
    }
    let mut idom = vec![None; count];
    idom[root] = Some(root);
    let mut changed = true;
    while changed {
        changed = false;
        for &node in order.iter().skip(1) {
            let mut new: Option<usize> = None;
            for &pred in &predecessors[node] {
                if idom[pred].is_none() {
                    continue;
                }
                new = Some(match new {
                    None => pred,
                    Some(mut a) => {
                        let mut b = pred;
                        while a != b {
                            while rank[a] > rank[b] {
                                a = idom[a].expect("processed");
                            }
                            while rank[b] > rank[a] {
                                b = idom[b].expect("processed");
                            }
                        }
                        a
                    }
                });
            }
            if new.is_some() && idom[node] != new {
                idom[node] = new;
                changed = true;
            }
        }
    }
    idom[root] = None;
    idom
}

impl DominatorTree {
    /// The dominators of `function`'s blocks.
    pub fn dominators(graph: &ControlFlowGraph, function: &Function) -> Self {
        let members: BTreeSet<BlockId> = function.blocks.iter().copied().collect();
        let blocks = &function.blocks;
        let index = |block: BlockId| blocks.binary_search(&block).expect("a member");
        let successors: Vec<Vec<usize>> = blocks
            .iter()
            .map(|&block| {
                inside(graph, &members, block)
                    .0
                    .into_iter()
                    .map(index)
                    .collect()
            })
            .collect();
        let idom = immediate_dominators(blocks.len(), index(function.entry), &successors);
        Self::collect(blocks, &idom)
    }

    /// The post-dominators of `function`'s blocks.
    pub fn post_dominators(graph: &ControlFlowGraph, function: &Function) -> Self {
        let members: BTreeSet<BlockId> = function.blocks.iter().copied().collect();
        let blocks = &function.blocks;
        let index = |block: BlockId| blocks.binary_search(&block).expect("a member");
        // The reversed graph, entered at a node standing for the function's exit.
        let exit = blocks.len();
        let mut reversed = vec![Vec::new(); blocks.len() + 1];
        for &block in blocks {
            let (next, leaves) = inside(graph, &members, block);
            for to in next {
                reversed[index(to)].push(index(block));
            }
            if leaves {
                reversed[exit].push(index(block));
            }
        }
        let idom = immediate_dominators(blocks.len() + 1, exit, &reversed);
        Self::collect(blocks, &idom[..blocks.len()])
    }

    fn collect(blocks: &[BlockId], idom: &[Option<usize>]) -> Self {
        let immediate = blocks
            .iter()
            .zip(idom)
            .filter_map(|(&block, idom)| Some((block, *blocks.get((*idom)?)?)))
            .collect();
        Self { immediate }
    }

    /// The immediate dominator of `block`, if it has one.
    pub fn immediate(&self, block: BlockId) -> Option<BlockId> {
        self.immediate.get(&block).copied()
    }

    /// Whether `a` dominates `b`; every block dominates itself.
    pub fn dominates(&self, a: BlockId, mut b: BlockId) -> bool {
        loop {
            if a == b {
                return true;
            }
            match self.immediate(b) {
                Some(up) => b = up,
                None => return false,
            }
        }
    }
}
