//! The node vocabulary of the machine dialect (registry id 25).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a program in machine code or assembly language.
///
/// One vocabulary serves both forms, so that the tree a disassembler builds from bytes
/// and the tree an assembly reader builds from text have the same shape and can be
/// compared node for node. Only spans differ: in an assembly tree a node spans its
/// text, and in a machine-code tree an [`Instruction`](Self::Instruction) or a
/// [`Data`](Self::Data) run spans its encoding bytes, while the parts of an encoded
/// instruction carry their meaning as attributes, because the bits of an operand are
/// rarely a contiguous byte range.
///
/// The instruction set is an attribute (`isa`) of the [`Program`](Self::Program) or
/// [`Section`](Self::Section) it governs, named by
/// [`InstructionSet`](crate::InstructionSet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MachineNode {
    /// A whole program, object file body or assembly source.
    Program,
    /// A section: a run of code or data with one placement (`.text`, `.data`).
    Section,
    /// A label: a name bound to an address.
    Label,
    /// One instruction: its prefixes, mnemonic, modifiers and operands.
    Instruction,
    /// An instruction prefix (`lock`, `rep`, a REX or VEX byte made explicit).
    Prefix,
    /// The operation an instruction names (`mov`, `ldr`, `v_add_f32`).
    Mnemonic,
    /// A suffix or qualifier on the operation: a condition code, a data type (`.u32`),
    /// a rounding or saturation mode, a cache hint.
    Modifier,
    /// A guard that decides whether the instruction executes (`@p0` in PTX, an Arm
    /// IT-block condition, a GPU lane mask).
    Predicate,
    /// One operand, holding a register, an immediate, a memory reference or an address.
    Operand,
    /// A register (`rax`, `x0`, `%r1`, `v[0:3]`).
    Register,
    /// A constant written into the instruction.
    Immediate,
    /// A memory reference: base, index, scale, displacement, segment, writeback.
    Memory,
    /// A code or data address, given as a symbol, an expression or a number.
    Address,
    /// An assembler directive (`.globl`, `.byte`, `SECTION`), which instructs the
    /// assembler rather than the processor.
    Directive,
    /// Bytes that are data or could not be decoded as an instruction.
    Data,
    /// A comment in assembly text.
    Comment,
}

impl MachineNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 16] = [
        Self::Program,
        Self::Section,
        Self::Label,
        Self::Instruction,
        Self::Prefix,
        Self::Mnemonic,
        Self::Modifier,
        Self::Predicate,
        Self::Operand,
        Self::Register,
        Self::Immediate,
        Self::Memory,
        Self::Address,
        Self::Directive,
        Self::Data,
        Self::Comment,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Program => "Program",
            Self::Section => "Section",
            Self::Label => "Label",
            Self::Instruction => "Instruction",
            Self::Prefix => "Prefix",
            Self::Mnemonic => "Mnemonic",
            Self::Modifier => "Modifier",
            Self::Predicate => "Predicate",
            Self::Operand => "Operand",
            Self::Register => "Register",
            Self::Immediate => "Immediate",
            Self::Memory => "Memory",
            Self::Address => "Address",
            Self::Directive => "Directive",
            Self::Data => "Data",
            Self::Comment => "Comment",
        }
    }

    /// The kind a spec name names, the inverse of [`MachineNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Program => 0x01,
            Self::Section => 0x02,
            Self::Label => 0x03,
            Self::Instruction => 0x04,
            Self::Prefix => 0x05,
            Self::Mnemonic => 0x06,
            Self::Modifier => 0x07,
            Self::Predicate => 0x08,
            Self::Operand => 0x09,
            Self::Register => 0x0A,
            Self::Immediate => 0x0B,
            Self::Memory => 0x0C,
            Self::Address => 0x0D,
            Self::Directive => 0x0E,
            Self::Data => 0x0F,
            Self::Comment => 0x10,
        };

        NodeType::dialect(DialectId::MACHINE, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::MACHINE {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::MachineNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_their_type_ids_and_names() {
        for (index, kind) in MachineNode::ALL.into_iter().enumerate() {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::MACHINE);
            assert_eq!(usize::from(node_type.type_id), index + 1, "ids are dense");
            assert_eq!(MachineNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(MachineNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn foreign_types_are_refused() {
        assert_eq!(
            MachineNode::from_type(NodeType::dialect(DialectId::MACHINE, 0x7F)),
            None
        );
        assert_eq!(MachineNode::from_type(NodeType::core(0x01)), None);
        assert_eq!(MachineNode::from_name("Opcode"), None);
    }
}
