use super::{
    BasicBlock, Behaviour, BlockId, CallSite, ControlEffect, Destination, Edge, EdgeKind, Effect,
    Function, LiftedProgram, Place, ProgramLayout, Target,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use uast_core::{NodeId, Tree};

/// The basic blocks of one lifted `Program`, the edges between them, and the functions
/// they make up (plan step L2).
///
/// Function entries come from the tree: labels that directives name as functions
/// (`.type f, @function`, `.globl`, `.ent`, `.thumb_func`, MASM's `PROC`), every
/// symbol a disassembler placed, the entry point of an enclosing executable, and the
/// target of every direct call. A program with none of these is entered at its first
/// instruction.
///
/// Direct branches are resolved through labels in assembly text and through
/// instruction addresses in a tree read from bytes. Indirect branches and jump tables
/// stay [`Unresolved`](Destination::Unresolved): the graph records what the code
/// says, not a guess at what a table holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlFlowGraph {
    /// The `Program` node.
    pub program: NodeId,
    /// Every block, in program order; together they cover every instruction once.
    pub blocks: Vec<BasicBlock>,
    /// Every function, in order of entry.
    pub functions: Vec<Function>,
}

fn known(program: &LiftedProgram, index: usize) -> Option<&Effect> {
    match &program.instructions[index].behaviour {
        Behaviour::Known(effect) => Some(effect),
        Behaviour::Opaque(_) => None,
    }
}

/// Whether the instruction's control transfer ends a block.
fn ends_block(effect: &Effect) -> bool {
    matches!(
        effect.control,
        ControlEffect::Jump(_) | ControlEffect::Return(_) | ControlEffect::Halt
    )
}

impl ControlFlowGraph {
    /// The graph of `program`, which was lifted from the `Program` node of `tree`
    /// whose spans index `source`.
    pub fn build(tree: &Tree, source: &[u8], program: &LiftedProgram) -> Self {
        let layout = ProgramLayout::read(tree, source, program.program);
        let count = program.instructions.len();
        // Where `target`, named by the instruction at `from`, leads.
        let place = |target: &Target, from: usize| match target {
            Target::Symbol(node) => {
                match layout.label(
                    &super::instruction_view::leaf_text(tree, source, *node),
                    from,
                ) {
                    Some(index) => Place::Instruction(index),
                    None => Place::Elsewhere(Destination::External(target.clone())),
                }
            }
            Target::Address(address) => match layout.addresses.get(address) {
                Some(&index) => Place::Instruction(index),
                None => Place::Elsewhere(Destination::External(target.clone())),
            },
            Target::Computed(value) => Place::Elsewhere(Destination::Unresolved(value.clone())),
        };

        // Function entries.
        let mut entries: BTreeSet<usize> = layout
            .functions
            .iter()
            .filter_map(|name| layout.labels.get(name).copied())
            .collect();
        entries.extend(layout.entry);
        for index in 0..count {
            if let Some(Effect {
                control: ControlEffect::Call(target),
                ..
            }) = known(program, index)
                && let Place::Instruction(callee) = place(target, index)
            {
                entries.insert(callee);
            }
        }
        if entries.is_empty() && count > 0 {
            entries.insert(0);
        }

        // Leaders: entries, branch targets, and the instruction after each transfer
        // (after its delay slot, when it has one).
        let mut leaders: BTreeSet<usize> = entries.clone();
        if count > 0 {
            leaders.insert(0);
        }
        for index in 0..count {
            let Some(effect) = known(program, index).filter(|effect| ends_block(effect)) else {
                continue;
            };
            if let ControlEffect::Jump(target) = &effect.control
                && let Place::Instruction(to) = place(target, index)
            {
                leaders.insert(to);
            }
            let after = index + 1 + usize::from(effect.delay_slot);
            if after < count {
                leaders.insert(after);
            }
        }
        let starts: Vec<usize> = leaders.into_iter().collect();
        let block_of = |index: usize| BlockId(starts.partition_point(|&start| start <= index) - 1);
        let address = |index: usize| {
            let node = tree.node(program.instructions[index].instruction);
            match node.attribute("address") {
                Some(uast_core::AttributeValue::Integer(address)) => Some(*address as u64),
                _ => None,
            }
        };
        let destination = |place: Place| match place {
            Place::Instruction(index) => Destination::Block(block_of(index)),
            Place::Elsewhere(destination) => destination,
        };

        let blocks: Vec<BasicBlock> = starts
            .iter()
            .enumerate()
            .map(|(id, &start)| {
                let end = starts.get(id + 1).copied().unwrap_or(count);
                // The transfer is the last instruction, or the one before a delay slot.
                let terminator = (start..end).rev().take(2).find(|&index| {
                    known(program, index).is_some_and(|effect| {
                        ends_block(effect)
                            && (index + 1 == end || (effect.delay_slot && index + 2 == end))
                    })
                });
                let mut successors = Vec::new();
                let next = match terminator {
                    None => Some(end),
                    Some(index) => {
                        let effect = known(program, index).expect("a terminator is known");
                        match &effect.control {
                            ControlEffect::Jump(target) => successors.push(Edge {
                                kind: EdgeKind::Branch,
                                destination: destination(place(target, index)),
                            }),
                            ControlEffect::Return(_) => successors.push(Edge {
                                kind: EdgeKind::Branch,
                                destination: Destination::Return,
                            }),
                            _ => {}
                        }
                        effect
                            .guard
                            .is_some()
                            .then_some(index + 1 + usize::from(effect.delay_slot))
                    }
                };
                if let Some(next) = next.filter(|&next| next < count) {
                    successors.push(Edge {
                        kind: EdgeKind::FallThrough,
                        destination: Destination::Block(block_of(next)),
                    });
                }
                BasicBlock {
                    id: BlockId(id),
                    instructions: start..end,
                    address: address(start),
                    terminator,
                    successors,
                }
            })
            .collect();

        let entry_blocks: BTreeSet<BlockId> =
            entries.iter().map(|&index| block_of(index)).collect();
        let functions = entries
            .iter()
            .map(|&entry| {
                let entry_block = block_of(entry);
                let mut reached = BTreeSet::from([entry_block]);
                let mut queue = VecDeque::from([entry_block]);
                let mut calls = Vec::new();
                while let Some(block) = queue.pop_front() {
                    let block = &blocks[block.0];
                    for edge in &block.successors {
                        match &edge.destination {
                            Destination::Block(to)
                                if *to != entry_block && entry_blocks.contains(to) =>
                            {
                                // Into another function: a tail call when it jumps there.
                                if edge.kind == EdgeKind::Branch {
                                    calls.push(CallSite {
                                        instruction: block.terminator.expect("a branch"),
                                        destination: edge.destination.clone(),
                                        tail: true,
                                    });
                                }
                            }
                            Destination::Block(to) => {
                                if reached.insert(*to) {
                                    queue.push_back(*to);
                                }
                            }
                            Destination::External(_) => calls.push(CallSite {
                                instruction: block.terminator.expect("a branch"),
                                destination: edge.destination.clone(),
                                tail: true,
                            }),
                            Destination::Return | Destination::Unresolved(_) => {}
                        }
                    }
                }
                for block in &reached {
                    for index in blocks[block.0].instructions.clone() {
                        if let Some(Effect {
                            control: ControlEffect::Call(target),
                            ..
                        }) = known(program, index)
                        {
                            calls.push(CallSite {
                                instruction: index,
                                destination: destination(place(target, index)),
                                tail: false,
                            });
                        }
                    }
                }
                calls.sort_by_key(|call| call.instruction);
                let (name, aliases) = layout.function_names(entry);
                Function {
                    name,
                    aliases,
                    entry: entry_block,
                    blocks: reached.into_iter().collect(),
                    calls,
                }
            })
            .collect();

        Self {
            program: program.program,
            blocks,
            functions,
        }
    }

    /// The block holding `instruction`, an index into the lifted program's
    /// instructions.
    pub fn block_of(&self, instruction: usize) -> Option<BlockId> {
        let index = self
            .blocks
            .partition_point(|block| block.instructions.start <= instruction);
        let block = self.blocks.get(index.checked_sub(1)?)?;
        block
            .instructions
            .contains(&instruction)
            .then_some(block.id)
    }

    pub fn block(&self, id: BlockId) -> &BasicBlock {
        &self.blocks[id.0]
    }

    /// The blocks with an edge into `id`, in program order.
    pub fn predecessors(&self, id: BlockId) -> Vec<BlockId> {
        self.blocks
            .iter()
            .filter(|block| {
                block
                    .successors
                    .iter()
                    .any(|edge| edge.destination == Destination::Block(id))
            })
            .map(|block| block.id)
            .collect()
    }

    /// The function a label or symbol names, by its name or an alias.
    pub fn function(&self, name: &str) -> Option<&Function> {
        self.functions.iter().find(|function| {
            function.name.as_deref() == Some(name) || function.aliases.iter().any(|a| a == name)
        })
    }
}
