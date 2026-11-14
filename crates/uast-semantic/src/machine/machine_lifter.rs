use super::{
    AArch64, Arm, Behaviour, InstructionSemantics, InstructionView, IsaSemantics, LiftError,
    LiftedProgram, Mips, OpaqueEffect, Operand, RegisterRef, RiscV, X86,
};
use uast_core::{
    AssemblySyntax, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, Tree,
};

/// Lifts the `Program`s of a machine-code tree into register transfers.
///
/// It reads the `machine` dialect, not a decoder's output, so a tree read from assembly
/// text and one read from bytes lift alike. Hand-written tables cover the common
/// integer subset of x86 and x86-64 (AT&T and Intel syntax), AArch64, Arm and Thumb,
/// RISC-V and MIPS; any other instruction, and every instruction of another
/// instruction set, is lifted as an [`OpaqueEffect`].
///
/// `source` is what the tree's spans index: the assembly text, or the bytes a
/// disassembler read (whose instruction parts carry their own `text`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MachineLifter;

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::from_type(tree.node(id).node_type)
}

impl MachineLifter {
    /// Every `Program` in `tree`, lifted, in tree order.
    pub fn lift(tree: &Tree, source: &[u8]) -> Result<Vec<LiftedProgram>, LiftError> {
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| kind(tree, id) == Some(MachineNode::Program))
            .map(|program| Self::program(tree, source, program))
            .collect()
    }

    /// The `Program` at `program`, lifted.
    pub fn program(
        tree: &Tree,
        source: &[u8],
        program: NodeId,
    ) -> Result<LiftedProgram, LiftError> {
        let node = tree.node(program);
        let isa = node
            .attribute("isa")
            .and_then(AttributeValue::as_text)
            .and_then(|name| name.parse::<InstructionSet>().ok())
            .ok_or(LiftError::MissingIsa { program })?;
        // The syntax a node states, parsed here where it leaves the tree.
        let syntax_of = |id: NodeId| match tree.node(id).attribute("syntax") {
            None => Ok(None),
            Some(value) => value
                .as_text()
                .and_then(|name| name.parse::<AssemblySyntax>().ok())
                .map(Some)
                .ok_or(LiftError::InvalidSyntax { node: id }),
        };
        let syntax = syntax_of(program)?.unwrap_or(AssemblySyntax::Gnu);
        let byte_order = tree
            .byte_order_of(program)
            .map_err(|_| LiftError::InvalidByteOrder { program })?
            .or(isa.byte_order());
        let table = byte_order.and_then(|order| Self::table(isa, syntax, order));
        // An instruction a directive switched the syntax for (`.intel_syntax noprefix`
        // in an AT&T file) states its own, and is lifted by that syntax's table.
        let mut switched: Vec<(AssemblySyntax, Option<Box<dyn IsaSemantics>>)> = Vec::new();
        let word = isa.word_bits().unwrap_or(0);
        let instructions = tree
            .subtree_ids(program)
            .into_iter()
            .filter(|&id| kind(tree, id) == Some(MachineNode::Instruction))
            .map(|instruction| {
                let view = InstructionView::read(tree, source, instruction);
                let own = syntax_of(instruction)?.filter(|&own| own != syntax);
                let table = match own {
                    Some(own) => {
                        let at = match switched.iter().position(|(s, _)| *s == own) {
                            Some(at) => at,
                            None => {
                                let table =
                                    byte_order.and_then(|order| Self::table(isa, own, order));
                                switched.push((own, table));
                                switched.len() - 1
                            }
                        };
                        switched[at].1.as_deref()
                    }
                    None => table.as_deref(),
                };
                let behaviour = match table.and_then(|table| table.lift(&view)) {
                    Some(effect) => Behaviour::Known(effect),
                    None => Behaviour::Opaque(Self::opaque(table, &view, word)),
                };
                Ok(InstructionSemantics {
                    instruction,
                    behaviour,
                })
            })
            .collect::<Result<_, LiftError>>()?;
        Ok(LiftedProgram {
            program,
            isa,
            byte_order,
            instructions,
        })
    }

    /// The lifting table for `isa`, if there is one.
    fn table(
        isa: InstructionSet,
        syntax: AssemblySyntax,
        order: ByteOrder,
    ) -> Option<Box<dyn IsaSemantics>> {
        let att = syntax == AssemblySyntax::Gnu;
        Some(match isa {
            InstructionSet::X86 => Box::new(X86 { bits: 32, att }),
            InstructionSet::X86_64 => Box::new(X86 { bits: 64, att }),
            InstructionSet::AARCH64 => Box::new(AArch64 { order }),
            InstructionSet::ARM => Box::new(Arm {
                thumb: false,
                order,
            }),
            InstructionSet::THUMB => Box::new(Arm { thumb: true, order }),
            InstructionSet::RISCV32 => Box::new(RiscV { bits: 32, order }),
            InstructionSet::RISCV64 => Box::new(RiscV { bits: 64, order }),
            InstructionSet::MIPS => Box::new(Mips { bits: 32, order }),
            InstructionSet::MIPS64 => Box::new(Mips { bits: 64, order }),
            _ => return None,
        })
    }

    /// The registers an instruction names, and whether it touches memory.
    fn opaque(table: Option<&dyn IsaSemantics>, view: &InstructionView, word: u16) -> OpaqueEffect {
        let resolve = |name: &str| {
            table
                .and_then(|table| table.register(name))
                .unwrap_or_else(|| RegisterRef::whole(name, word))
        };
        let mut registers: Vec<RegisterRef> = Vec::new();
        let mut accesses_memory = false;
        let mut add = |name: &str| {
            let register = resolve(name);
            if !registers.contains(&register) {
                registers.push(register);
            }
        };
        for operand in &view.operands {
            match operand {
                Operand::Register(name) | Operand::Indirect(name) => add(name),
                Operand::Registers(names) => names.iter().for_each(|name| add(name)),
                Operand::Memory(memory) => {
                    accesses_memory = true;
                    memory
                        .base
                        .iter()
                        .chain(&memory.index)
                        .for_each(|name| add(name));
                }
                _ => {}
            }
        }
        OpaqueEffect {
            registers,
            accesses_memory,
        }
    }
}
