use super::{
    BlockId, ControlFlowGraph, Destination, DominatorTree, EdgeKind, Function, NaturalLoop, Region,
    StructureStep,
};
use std::collections::BTreeSet;

/// Arranges one function's blocks into regions; see [`Structure`](super::Structure).
pub(crate) struct Structurer<'a> {
    graph: &'a ControlFlowGraph,
    function: &'a Function,
    members: BTreeSet<BlockId>,
    dominators: &'a DominatorTree,
    post_dominators: &'a DominatorTree,
    loops: &'a [NaturalLoop],
    placed: BTreeSet<BlockId>,
    labels: BTreeSet<BlockId>,
    /// The loops being structured, outermost first, as indices into `loops`.
    open: Vec<usize>,
}

impl<'a> Structurer<'a> {
    pub(crate) fn new(
        graph: &'a ControlFlowGraph,
        function: &'a Function,
        dominators: &'a DominatorTree,
        post_dominators: &'a DominatorTree,
        loops: &'a [NaturalLoop],
    ) -> Self {
        Self {
            graph,
            function,
            members: function.blocks.iter().copied().collect(),
            dominators,
            post_dominators,
            loops,
            placed: BTreeSet::new(),
            labels: BTreeSet::new(),
            open: Vec::new(),
        }
    }

    /// The function's body.
    pub(crate) fn function(&mut self) -> Vec<Region> {
        let mut body = self.sequence(self.function.entry, None);
        body.extend(self.orphans(None));
        body
    }

    pub(crate) fn labels(self) -> BTreeSet<BlockId> {
        self.labels
    }

    /// The blocks only a `goto` reaches, placed in turn, those of loop `scope` when
    /// one is given and all of them otherwise. Nothing falls into them: the regions
    /// before each end by leaving, jumping or looping.
    fn orphans(&mut self, scope: Option<usize>) -> Vec<Region> {
        let mut out = Vec::new();
        while let Some(block) = self.labels.iter().copied().find(|block| {
            !self.placed.contains(block)
                && scope.is_none_or(|index| self.loops[index].body.contains(block))
        }) {
            out.extend(self.sequence(block, None));
        }
        out
    }

    /// The regions from `start` up to `follow`, where the enclosing region goes on.
    fn sequence(&mut self, start: BlockId, follow: Option<BlockId>) -> Vec<Region> {
        let mut out = Vec::new();
        let mut current = start;
        loop {
            let step = if let Some(index) = self.opening(current) {
                self.open.push(index);
                let mut body = self.sequence(current, None);
                body.extend(self.orphans(Some(index)));
                self.open.pop();
                out.push(Region::Loop {
                    header: current,
                    body,
                });
                match self.loops[index].follow {
                    Some(next) => self.step(current, next, follow),
                    None => StructureStep::Stop,
                }
            } else {
                self.placed.insert(current);
                out.push(Region::Block(current));
                let (taken, not_taken) = self.exits(current);
                match (taken, not_taken) {
                    (None, None) => StructureStep::End(Region::Halt(current)),
                    (Some(only), None) | (None, Some(only)) => match self.inside(&only) {
                        Some(to) => self.step(current, to, follow),
                        None => StructureStep::End(Region::Leave {
                            block: current,
                            destination: only,
                        }),
                    },
                    (Some(taken), Some(not_taken)) => {
                        let join = self.join(current);
                        let arms = join.or(follow);
                        let taken = self.arm(current, taken, arms);
                        let not_taken = self.arm(current, not_taken, arms);
                        out.push(Region::If {
                            block: current,
                            taken,
                            not_taken,
                        });
                        match join {
                            Some(join) => self.step(current, join, follow),
                            None => StructureStep::Stop,
                        }
                    }
                }
            };
            match step {
                StructureStep::Place(next) => current = next,
                StructureStep::Stop => break,
                StructureStep::End(region) => {
                    out.push(region);
                    break;
                }
            }
        }
        out
    }

    /// The loop `block` heads, when it is not being structured already.
    fn opening(&self, block: BlockId) -> Option<usize> {
        self.loops
            .iter()
            .position(|natural| natural.header == block)
            .filter(|index| !self.open.contains(index))
    }

    /// Where the block's branch and its fall-through lead; one of them when both lead
    /// to one place.
    fn exits(&self, block: BlockId) -> (Option<Destination>, Option<Destination>) {
        let successors = &self.graph.block(block).successors;
        let of = |kind: EdgeKind| {
            successors
                .iter()
                .find(|edge| edge.kind == kind)
                .map(|edge| edge.destination.clone())
        };
        let taken = of(EdgeKind::Branch);
        let not_taken = of(EdgeKind::FallThrough);
        if taken == not_taken {
            (taken, None)
        } else {
            (taken, not_taken)
        }
    }

    /// The block of the function `destination` names.
    fn inside(&self, destination: &Destination) -> Option<BlockId> {
        match destination {
            Destination::Block(to) if self.members.contains(to) => Some(*to),
            _ => None,
        }
    }

    /// Where the arms of the conditional ending `block` meet again: its immediate
    /// post-dominator, unless that lies outside the innermost open loop or heads it,
    /// when each arm ends with its own `Break` or `Continue`.
    fn join(&self, block: BlockId) -> Option<BlockId> {
        let join = self.post_dominators.immediate(block)?;
        match self.open.last() {
            Some(&index) => {
                let natural = &self.loops[index];
                (natural.body.contains(&join) && join != natural.header).then_some(join)
            }
            None => Some(join),
        }
    }

    /// One arm of the conditional ending `from`.
    fn arm(
        &mut self,
        from: BlockId,
        destination: Destination,
        follow: Option<BlockId>,
    ) -> Vec<Region> {
        let Some(to) = self.inside(&destination) else {
            return vec![Region::Leave {
                block: from,
                destination,
            }];
        };
        match self.step(from, to, follow) {
            StructureStep::Place(next) => self.sequence(next, follow),
            StructureStep::Stop => Vec::new(),
            StructureStep::End(region) => vec![region],
        }
    }

    /// What control going from `from` to `to` becomes, in a region that goes on at
    /// `follow`.
    fn step(&mut self, from: BlockId, to: BlockId, follow: Option<BlockId>) -> StructureStep {
        if Some(to) == follow {
            return StructureStep::Stop;
        }
        for &index in self.open.iter().rev() {
            let natural = &self.loops[index];
            if to == natural.header {
                return StructureStep::End(Region::Continue(to));
            }
            if Some(to) == natural.follow {
                return StructureStep::End(Region::Break(natural.header));
            }
        }
        let in_loop = self
            .open
            .last()
            .is_none_or(|&index| self.loops[index].body.contains(&to));
        if in_loop && !self.placed.contains(&to) && self.dominators.dominates(from, to) {
            StructureStep::Place(to)
        } else {
            self.labels.insert(to);
            StructureStep::End(Region::Goto(to))
        }
    }
}
