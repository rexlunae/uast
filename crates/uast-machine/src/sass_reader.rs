use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeKey, AttributeValue, InstructionSet, MachineNode, NodeId, NodeType, Span, Tree,
    TreeBuilder, Uast,
};

use crate::MachineCodeError;

/// A reader for NVIDIA SASS, the machine code of one GPU generation inside a cubin
/// (plan step M7b).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa: sass, processor: sm_<N>[a] }
///    └─ Label { name } | Instruction { address, encoding } | Data { address, control? } …
/// ```
///
/// No decoder for SASS is published, so the code is located and carried rather than
/// decoded: each instruction word of the generation's width is an `Instruction` over
/// its bytes, with no parts, its `address` its offset from where the code is loaded and
/// its `encoding` the word's bits as `nvdisasm` prints them, a 64-bit hexadecimal
/// number per 8 bytes, low half first. The width and the place of the scheduling
/// control words depend on the generation, which the processor names:
///
/// - Fermi (`sm_20`, `sm_21`): 8-byte instructions, no control words.
/// - Kepler (`sm_30` to `sm_37`): 8-byte words in 64-byte groups whose first word
///   schedules the seven instructions after it.
/// - Maxwell and Pascal (`sm_50` to `sm_62`): 8-byte words in 32-byte groups whose first
///   word schedules the three after it.
/// - Volta and later (`sm_70` up): 16-byte instructions that carry their own
///   scheduling bits.
///
/// A control word is a `Data` leaf with `control` set, since the processor reads it but
/// never executes it. A label goes before the word at its address, so a kernel's symbol,
/// which names the start of its first group, labels the control word that opens it.
/// Bytes past the last whole word are a `Data` leaf without `control`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SassReader {
    sm: u32,
    accelerated: bool,
    address: u64,
}

impl SassReader {
    /// A reader for the code of SM generation `sm` (70 for `sm_70`), loaded at address
    /// 0.
    pub const fn new(sm: u32) -> Self {
        Self {
            sm,
            accelerated: false,
            address: 0,
        }
    }

    /// The reader for a cubin's code, from its ELF header's `e_flags` and the ABI
    /// version in its `e_ident`, or `None` when the flags name no SM generation.
    ///
    /// A cubin of ABI version 8 (CUDA's second ELF ABI, from Blackwell on) keeps the
    /// generation in the flags' second byte and marks an architecture-specific variant
    /// (`sm_100a`) with bit 3; earlier ones keep it in the low byte and mark the variant
    /// (`sm_90a`) with bit 11.
    pub const fn of_cubin(flags: u32, abi_version: u8) -> Option<Self> {
        let (sm, accelerated) = if abi_version >= 8 {
            ((flags >> 8) & 0xff, flags & 0x8 != 0)
        } else {
            (flags & 0xff, flags & 0x800 != 0)
        };
        if sm == 0 {
            return None;
        }
        Some(Self {
            sm,
            accelerated,
            address: 0,
        })
    }

    /// The same reader for an architecture-specific variant (`sm_90a`), whose code runs
    /// on that generation alone.
    pub const fn accelerated(mut self) -> Self {
        self.accelerated = true;
        self
    }

    /// The same reader for code loaded at `address`.
    pub const fn at(mut self, address: u64) -> Self {
        self.address = address;
        self
    }

    /// The SM generation's number.
    pub const fn sm(&self) -> u32 {
        self.sm
    }

    /// The processor the code is for, as CUDA names it: `sm_70`, `sm_90a`.
    pub fn processor(&self) -> String {
        let variant = if self.accelerated { "a" } else { "" };
        format!("sm_{}{variant}", self.sm)
    }

    /// The bytes in one word, and in one group that opens with a control word, if the
    /// generation has them.
    const fn layout(&self) -> (usize, Option<usize>) {
        match self.sm {
            0..30 => (8, None),
            30..50 => (8, Some(64)),
            50..70 => (8, Some(32)),
            _ => (16, None),
        }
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

    /// Reads `bytes` into a `Program` node inside `builder`, for a cubin's code section.
    ///
    /// The bytes sit at `offset` in the builder's source, so every span is shifted by
    /// it. Each `(address, name)` in `labels` becomes a `Label` before the word at that
    /// address; a label inside a word is left out.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
        labels: &[(u64, String)],
    ) -> Result<NodeId, MachineCodeError> {
        let (word, group) = self.layout();
        let mut labels: Vec<&(u64, String)> = labels.iter().collect();
        labels.sort_by_key(|(address, _)| *address);
        let mut next_label = 0;
        let mut items = Vec::new();
        let mut position = 0;
        while position < bytes.len() {
            let address = self.address.wrapping_add(position as u64);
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
            let end = position + word;
            let span = Span {
                start: (offset + position) as u64,
                end: (offset + end.min(bytes.len())) as u64,
            };
            let mut attributes = vec![(
                "address".to_string(),
                AttributeValue::Integer(address as i64),
            )];
            let node = if end > bytes.len() {
                builder.push_leaf(MachineNode::Data.node_type(), span, attributes)?
            } else if group.is_some_and(|group| position.is_multiple_of(group)) {
                attributes.push(("control".to_string(), AttributeValue::Flag(true)));
                builder.push_leaf(MachineNode::Data.node_type(), span, attributes)?
            } else {
                attributes.push((
                    "encoding".to_string(),
                    AttributeValue::Text(encoding(&bytes[position..end])),
                ));
                builder.push_leaf(MachineNode::Instruction.node_type(), span, attributes)?
            };
            items.push(node);
            position = end;
        }

        let attributes = vec![
            (
                AttributeKey::Language.into(),
                AttributeValue::Text("code:machine".to_string()),
            ),
            (
                "isa".to_string(),
                AttributeValue::Text(InstructionSet::SASS.as_str().to_string()),
            ),
            (
                "processor".to_string(),
                AttributeValue::Text(self.processor()),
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
}

/// A word's bits as `nvdisasm` prints them: each 8 bytes a little-endian 64-bit number
/// in hexadecimal, low half first.
fn encoding(word: &[u8]) -> String {
    let mut out = String::new();
    for half in word.as_chunks::<8>().0 {
        if !out.is_empty() {
            out.push(' ');
        }
        let _ = write!(out, "{:#018x}", u64::from_le_bytes(*half));
    }
    out
}

#[cfg(test)]
#[path = "sass_reader_tests.rs"]
mod tests;
