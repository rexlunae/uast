use super::{
    Abi, Behaviour, BlockId, ControlEffect, ControlFlowGraph, LiftedProgram, Location, Value,
};
use super::{BitOp, Effect};
use std::collections::{BTreeMap, HashMap};

/// The registers known to hold the entry stack pointer plus a constant, by name.
pub(crate) type Frame = BTreeMap<String, i64>;

/// Where the stack pointer, and every register copied from it (a frame pointer), point
/// before each instruction of one function, as offsets from the stack pointer on
/// entry. A register whose offset differs along two paths, or comes from anything but
/// adding a constant, is left out.
pub(crate) struct StackOffsets {
    /// By instruction index.
    pub(crate) before: HashMap<usize, Frame>,
}

/// The offset `value` is from the entry stack pointer, if it is one.
pub(crate) fn offset(value: &Value, frame: &Frame) -> Option<i64> {
    let constant = |value: &Value| match value {
        Value::Constant { value, bits } => {
            let shift = 64 - u32::from((*bits).clamp(1, 64));
            Some(((*value << shift) as i64) >> shift)
        }
        _ => None,
    };
    match value {
        Value::Read(location) => match location.as_ref() {
            Location::Register(register) if register.offset == 0 => {
                frame.get(&register.name).copied()
            }
            _ => None,
        },
        Value::Binary {
            op: BitOp::Add,
            left,
            right,
        } => match (offset(left, frame), offset(right, frame)) {
            (Some(base), None) => Some(base.wrapping_add(constant(right)?)),
            (None, Some(base)) => Some(base.wrapping_add(constant(left)?)),
            _ => None,
        },
        Value::Binary {
            op: BitOp::Subtract,
            left,
            right,
        } => Some(offset(left, frame)?.wrapping_sub(constant(right)?)),
        Value::ZeroExtend { value, .. }
        | Value::SignExtend { value, .. }
        | Value::Truncate { value, .. } => offset(value, frame),
        _ => None,
    }
}

/// `frame` after the instruction with `behaviour`.
pub(crate) fn step(frame: &mut Frame, behaviour: &Behaviour, abi: Abi) {
    match behaviour {
        Behaviour::Known(effect) => step_effect(frame, effect, abi),
        Behaviour::Opaque(opaque) => {
            for register in &opaque.registers {
                frame.remove(&register.name);
            }
        }
    }
}

fn step_effect(frame: &mut Frame, effect: &Effect, abi: Abi) {
    let call = matches!(effect.control, ControlEffect::Call(_));
    let stack = abi.stack_pointer();
    let mut changes = Vec::new();
    for transfer in &effect.transfers {
        let Location::Register(register) = &transfer.destination else {
            continue;
        };
        // A call returns with the stack pointer where it was; its own push of the
        // return address is the callee's to undo.
        if call && register.name == stack {
            continue;
        }
        let mut value = (register.offset == 0)
            .then(|| offset(&transfer.value, frame))
            .flatten();
        if effect.guard.is_some() && value != frame.get(&register.name).copied() {
            value = None;
        }
        changes.push((register.name.clone(), value));
    }
    for (name, value) in changes {
        match value {
            Some(value) => frame.insert(name, value),
            None => frame.remove(&name),
        };
    }
    if call {
        for name in abi.caller_saved() {
            frame.remove(*name);
        }
    }
}

impl StackOffsets {
    /// The offsets through `blocks`, a function's blocks in reverse postorder whose
    /// first is its entry, with each block's predecessors within the function.
    pub(crate) fn compute(
        program: &LiftedProgram,
        graph: &ControlFlowGraph,
        blocks: &[BlockId],
        predecessors: &HashMap<BlockId, Vec<BlockId>>,
        abi: Abi,
    ) -> Self {
        let entry_frame = Frame::from([(abi.stack_pointer().to_string(), 0)]);
        let mut out: HashMap<BlockId, Frame> = HashMap::new();
        let block_in = |block: BlockId, out: &HashMap<BlockId, Frame>| {
            let mut incoming: Vec<&Frame> = predecessors
                .get(&block)
                .into_iter()
                .flatten()
                .filter_map(|from| out.get(from))
                .collect();
            if Some(&block) == blocks.first() {
                incoming.push(&entry_frame);
            }
            let Some((first, rest)) = incoming.split_first() else {
                return Frame::new();
            };
            let mut frame = (*first).clone();
            frame.retain(|name, value| rest.iter().all(|other| other.get(name) == Some(value)));
            frame
        };
        loop {
            let mut changed = false;
            for &block in blocks {
                let mut frame = block_in(block, &out);
                for index in graph.block(block).instructions.clone() {
                    step(&mut frame, &program.instructions[index].behaviour, abi);
                }
                if out.get(&block) != Some(&frame) {
                    out.insert(block, frame);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut before = HashMap::new();
        for &block in blocks {
            let mut frame = block_in(block, &out);
            for index in graph.block(block).instructions.clone() {
                before.insert(index, frame.clone());
                step(&mut frame, &program.instructions[index].behaviour, abi);
            }
        }
        Self { before }
    }
}
