use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, InstructionSet, MachineNode, NodeId, NodeType,
    Span, Tree, TreeBuilder, Uast,
};

use crate::{AmdgpuGeneration, MachineCodeError};

/// The most dwords one instruction takes: a GFX11 VOP3 with DPP and a literal.
const LONGEST: usize = 4;

/// A reader for AMDGPU machine code, the code of one generation (plan step M8b).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa: amdgcn, syntax: gnu }
///    └─ Label { name } | Instruction { address, encoding, family } | Data { address } …
///       Instruction └─ Mnemonic { text } [:: Mnemonic { text }]
/// ```
///
/// Each instruction is found by the generation's tables ([`AmdgpuGeneration`]): its
/// encoding family, opcode, and length with any literal or SDWA or DPP dword. It spans
/// its bytes, its `encoding` is its dwords as `llvm-objdump` prints them
/// (`0xd1fd0000 0x04010c06`), its `family` names the encoding, and its mnemonic is
/// LLVM's, both of them for a dual-issue VOPD instruction, as the assembly reader
/// reads `a :: b`. Operands are not decoded. A dword the tables do not know is kept
/// in a `Data` run, and the read goes on at the next dword.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmdgpuReader {
    generation: AmdgpuGeneration,
    address: u64,
}

impl AmdgpuReader {
    /// A reader for the code of `generation`, loaded at address 0.
    pub const fn new(generation: AmdgpuGeneration) -> Self {
        Self {
            generation,
            address: 0,
        }
    }

    /// The reader for code built for the processor LLVM names `processor` (`gfx90a`),
    /// if the tables read its generation.
    pub fn of_processor(processor: &str) -> Option<Self> {
        AmdgpuGeneration::of_processor(processor).map(Self::new)
    }

    /// The same reader for code loaded at `address`.
    pub const fn at(mut self, address: u64) -> Self {
        self.address = address;
        self
    }

    /// The generation the reader reads.
    pub const fn generation(&self) -> AmdgpuGeneration {
        self.generation
    }

    /// Reads `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, MachineCodeError> {
        let mut builder = TreeBuilder::new();
        let program = self.program_into(&mut builder, bytes, 0, &[])?;
        let whole = Span {
            start: 0,
            end: bytes.len() as u64,
        };
        let language = vec![(
            AttributeKey::Language.into(),
            AttributeValue::Text("code:machine".to_string()),
        )];
        let root = builder.push(NodeType::ROOT, whole, language, &[program])?;
        Ok(builder.finish(root)?)
    }

    /// Reads `bytes` into a `Program` node inside `builder`, for a code object's code
    /// section.
    ///
    /// The bytes sit at `offset` in the builder's source, so every span is shifted by
    /// it. Each `(address, name)` in `labels` becomes a `Label` before the instruction
    /// at that address; a label inside an instruction is left out.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
        labels: &[(u64, String)],
    ) -> Result<NodeId, MachineCodeError> {
        let assembly = AssemblyReader::new(InstructionSet::AMDGCN, AssemblySyntax::Gnu);
        let dwords: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        let mut labels: Vec<&(u64, String)> = labels.iter().collect();
        labels.sort_by_key(|(address, _)| *address);
        let mut next_label = 0;
        let mut items = Vec::new();
        let mut data_start: Option<usize> = None;
        let mut at = 0;
        while at < dwords.len() {
            let window = &dwords[at..dwords.len().min(at + LONGEST)];
            let Some(instruction) = self.generation.decode(window) else {
                data_start.get_or_insert(at * 4);
                at += 1;
                continue;
            };
            let position = at * 4;
            let address = self.address.wrapping_add(position as u64);
            if let Some(start) = data_start.take() {
                items.push(self.data(builder, offset, start, position)?);
            }
            while let Some((label_address, name)) = labels.get(next_label).copied()
                && *label_address <= address
            {
                if *label_address == address {
                    let named = vec![("name".to_string(), AttributeValue::Text(name.clone()))];
                    items.push(builder.push_leaf(
                        MachineNode::Label.node_type(),
                        Span::EMPTY,
                        named,
                    )?);
                }
                next_label += 1;
            }
            let end = position + instruction.dwords * 4;
            let attributes = vec![
                (
                    "address".to_string(),
                    AttributeValue::Integer(address as i64),
                ),
                (
                    "encoding".to_string(),
                    AttributeValue::Text(encoding(&dwords[at..at + instruction.dwords])),
                ),
                (
                    "family".to_string(),
                    AttributeValue::Text(instruction.family.to_string()),
                ),
            ];
            let span = Span {
                start: (offset + position) as u64,
                end: (offset + end) as u64,
            };
            items.push(assembly.instruction_into(
                builder,
                instruction.mnemonic,
                span,
                attributes,
            )?);
            at += instruction.dwords;
        }
        // Bytes past the last whole dword join any run before them.
        let whole_dwords = dwords.len() * 4;
        if whole_dwords < bytes.len() {
            data_start.get_or_insert(whole_dwords);
        }
        if let Some(start) = data_start {
            items.push(self.data(builder, offset, start, bytes.len())?);
        }

        let attributes = vec![
            (
                AttributeKey::Language.into(),
                AttributeValue::Text("code:machine".to_string()),
            ),
            (
                "isa".to_string(),
                AttributeValue::Text(InstructionSet::AMDGCN.as_str().to_string()),
            ),
            (
                "syntax".to_string(),
                AttributeValue::Text(AssemblySyntax::Gnu.name().to_string()),
            ),
        ];
        let whole = Span {
            start: offset as u64,
            end: (offset + bytes.len()) as u64,
        };
        Ok(builder.push(MachineNode::Program.node_type(), whole, attributes, &items)?)
    }

    /// Reads `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, MachineCodeError> {
        self.read(bytes).map(Uast::Tree)
    }

    fn data(
        &self,
        builder: &mut TreeBuilder,
        offset: usize,
        start: usize,
        end: usize,
    ) -> Result<NodeId, MachineCodeError> {
        let address = self.address.wrapping_add(start as u64);
        let attributes = vec![(
            "address".to_string(),
            AttributeValue::Integer(address as i64),
        )];
        let span = Span {
            start: (offset + start) as u64,
            end: (offset + end) as u64,
        };
        Ok(builder.push_leaf(MachineNode::Data.node_type(), span, attributes)?)
    }
}

/// Dwords as `llvm-objdump` prints them, lower case: `0xd1fd0000 0x04010c06`.
fn encoding(dwords: &[u32]) -> String {
    let mut out = String::new();
    for dword in dwords {
        if !out.is_empty() {
            out.push(' ');
        }
        let _ = write!(out, "{dword:#010x}");
    }
    out
}

#[cfg(test)]
#[path = "amdgpu_reader_tests.rs"]
mod tests;
