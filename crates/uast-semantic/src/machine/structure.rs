use super::{BlockId, ControlFlowGraph, DominatorTree, Function, NaturalLoop, Region, Structurer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One function's blocks arranged as nested regions: conditionals, loops, and a
/// `goto` where control flow fits no nesting (plan step L4).
///
/// Each block is placed once, where the block that dominates it puts it: after a
/// block it alone follows, in an arm of a conditional, in the loop it belongs to, or
/// after the loop or conditional it follows. A jump that reaches a block placed
/// elsewhere is a [`Break`](Region::Break) or [`Continue`](Region::Continue) when it
/// leaves or restarts an enclosing loop, and a [`Goto`](Region::Goto) otherwise, as
/// in an irreducible region or a short-circuit condition (`a && b`), whose second
/// test shares the first's `else` arm. A block reached only by a `goto` is placed at
/// the end of the innermost loop holding it, or of the function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Structure {
    /// The function's entry block.
    pub function: BlockId,
    pub body: Vec<Region>,
    /// Its natural loops, in order of header; each is one [`Loop`](Region::Loop).
    pub loops: Vec<NaturalLoop>,
    /// The blocks a [`Goto`](Region::Goto) reaches, which need a label.
    pub labels: BTreeSet<BlockId>,
}

impl Structure {
    /// The structure of `function`, one of `graph`'s functions.
    pub fn build(graph: &ControlFlowGraph, function: &Function) -> Self {
        let dominators = DominatorTree::dominators(graph, function);
        let post_dominators = DominatorTree::post_dominators(graph, function);
        let loops = NaturalLoop::find(graph, function, &dominators);
        let mut structurer =
            Structurer::new(graph, function, &dominators, &post_dominators, &loops);
        let body = structurer.function();
        let labels = structurer.labels();
        Self {
            function: function.entry,
            body,
            loops,
            labels,
        }
    }

    /// The structure of each of `graph`'s functions, in its order.
    pub fn program(graph: &ControlFlowGraph) -> Vec<Self> {
        graph
            .functions
            .iter()
            .map(|function| Self::build(graph, function))
            .collect()
    }

    /// The blocks the regions place, in order: each block of the function once.
    pub fn blocks(&self) -> Vec<BlockId> {
        fn walk(regions: &[Region], out: &mut Vec<BlockId>) {
            for region in regions {
                match region {
                    Region::Block(block) => out.push(*block),
                    Region::If {
                        taken, not_taken, ..
                    } => {
                        walk(taken, out);
                        walk(not_taken, out);
                    }
                    Region::Loop { body, .. } => walk(body, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.body, &mut out);
        out
    }
}
