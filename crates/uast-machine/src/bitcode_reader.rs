use serde::Serialize;
use uast_core::{
    AttributeKey, AttributeValue, InstructionSet, MachineNode, NodeId, NodeType, Span, Tree,
    TreeBuilder, Uast,
};

use crate::MachineCodeError;
use crate::bitcode_walk::{BITCODE_MAGIC, BitcodeWalk, WRAPPER_MAGIC};

/// A reader for LLVM bitcode as GPU toolchains ship it: the DXIL in a Direct3D
/// container and the AIR in a Metal library, read into the `machine` dialect through
/// one LLVM bitstream reader (plan step M9b).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa }
///    ├─ Data                                        (wrapper header, if any; magic)
///    ├─ Section { name | block_id, abbreviation_width, bit_offset? } …
///       ├─ Directive { name | code, abbreviation?, bit_offset, bit_length }
///       │  └─ Immediate { value } …, Data?          (operands; blob)
///       ├─ Instruction { abbreviation?, bit_offset, bit_length }   (INST_* records)
///       │  ├─ Mnemonic { name }
///       │  └─ Immediate { value } …
///       └─ Section …                                (nested blocks)
///    └─ Data?                                       (padding after the bitcode)
/// ```
///
/// Each block is a `Section` named as `llvm-bcanalyzer` names it (`MODULE_BLOCK`,
/// `FUNCTION_BLOCK`), or by its `block_id` where LLVM has no name, with the width of
/// the abbreviation ids inside it. Each record is a `Directive` named by its code
/// (`VERSION`, `TRIPLE`, `INTEGER`), or by `code` where LLVM has no name; in a function
/// block an `INST_*` record is an `Instruction` with that name on its `Mnemonic`. A
/// record's operands are `Immediate`s holding each `value` as its 64 bits, and a blob
/// is `Data` over its bytes. Records are not byte-aligned, so each spans the bytes
/// that hold it and states where in them it starts (`bit_offset`, 0 to 7) and how many
/// bits it takes (`bit_length`); `abbreviation` is the id of the abbreviation that
/// wrote it, absent for an unabbreviated record. Abbreviation definitions are
/// `Directive`s named `DEFINE_ABBREV`, and names a `BLOCKINFO` block gives
/// (`BLOCKNAME`, `SETRECORDNAME`) are used for the blocks and records it describes.
///
/// The names are LLVM 18's, so bitcode from older LLVMs (DXIL is LLVM 3.7) reads with
/// the names that release gives its codes, as `llvm-bcanalyzer` does. Bitcode that
/// does not parse (a field past the end, an undefined abbreviation, a block whose
/// length disagrees with its contents) is an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BitcodeReader {
    isa: InstructionSet,
}

impl BitcodeReader {
    /// A reader for bitcode of `isa` (`dxil`, `air`).
    pub const fn new(isa: InstructionSet) -> Self {
        Self { isa }
    }

    /// Whether `bytes` open as bitcode does, bare or in its wrapper.
    pub fn recognizes(bytes: &[u8]) -> bool {
        bytes.starts_with(&BITCODE_MAGIC) || bytes.starts_with(&WRAPPER_MAGIC)
    }

    /// Reads the bitcode `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, MachineCodeError> {
        let mut builder = TreeBuilder::new();
        let program = self.program_into(&mut builder, bytes, 0)?;
        let language = vec![(AttributeKey::Language.into(), text("code:machine"))];
        let root = builder.push(NodeType::ROOT, span(0, bytes.len()), language, &[program])?;
        Ok(builder.finish(root)?)
    }

    /// Reads the bitcode `bytes` into a `Program` node inside `builder`. The bytes sit
    /// at `offset` in the builder's source, so every span is shifted by it.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
    ) -> Result<NodeId, MachineCodeError> {
        let nodes = BitcodeWalk::nodes(builder, bytes, offset)?;
        let attributes = vec![
            (AttributeKey::Language.into(), text("code:machine")),
            ("isa".to_string(), text(self.isa.as_str())),
        ];
        Ok(builder.push(
            MachineNode::Program.node_type(),
            span(offset, offset + bytes.len()),
            attributes,
            &nodes,
        )?)
    }

    /// Reads the bitcode `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, MachineCodeError> {
        self.read(bytes).map(Uast::Tree)
    }
}

fn text(value: impl Into<String>) -> AttributeValue {
    AttributeValue::Text(value.into())
}

fn span(start: usize, end: usize) -> Span {
    Span {
        start: start as u64,
        end: end as u64,
    }
}

#[cfg(test)]
#[path = "bitcode_reader_tests.rs"]
mod tests;
