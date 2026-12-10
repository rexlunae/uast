use std::collections::HashMap;

use rspirv::binary::Disassemble;
use rspirv::dr::{Instruction, Operand};
use rspirv::grammar::{ExtInstOp, InstructionTable};
use rspirv::spirv::{MAGIC_NUMBER, Op};
use serde::{Deserialize, Serialize};
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId,
    NodeType, Span, Tree, TreeBuilder, Uast,
};

use crate::MachineCodeError;
use crate::spirv_collector::SpirvCollector;

/// A reader for SPIR-V modules: a binary word stream read into the `machine` dialect
/// (plan step M6).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa: spirv, syntax: spirv, version, bound, byte_order? }
///    └─ Instruction { address } …
/// ```
///
/// The five header words are the program's `version` (`"1.5"`) and `bound`, the
/// number every id is below. Each instruction spans its words, its `address` its byte
/// offset in the module, and its parts are its text as `spirv-dis --raw-id` prints it,
/// read by the assembly reader in [`AssemblySyntax::Spirv`]: the id it defines is an
/// `Operand` marked `result`, ids it uses are `Address`es (`%4`), enumerants and masks
/// `Modifier`s and literals `Immediate`s. So a module and its disassembly read into the
/// same nodes. The operand grammar is the Khronos one `rspirv` carries; float
/// constants of 32 and 64 bits print as numbers, and an extended instruction by its
/// name in the sets `rspirv` knows.
///
/// SPIR-V may be written in either byte order, which the magic number tells; a
/// big-endian module states `byte_order: big`. A module that does not parse is an
/// error, as is an opcode the grammar does not know: the read needs each instruction's
/// operand kinds to know which later literals are wide.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpirvReader;

fn decoder(error: impl std::fmt::Display) -> MachineCodeError {
    MachineCodeError::Decoder(error.to_string())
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

/// An infinity or NaN of the `width`-bit IEEE format with `fraction` fraction bits
/// whose maximum exponent is `exponent`, from its `bits`, written as `spirv-dis` writes it: a
/// hexadecimal float one exponent past the largest finite value, its fraction the NaN's
/// payload (`0x1p+128` is infinity, `-0x1.8p+128` a negative quiet NaN).
fn non_finite(bits: u64, width: u32, fraction: u32, exponent: u32) -> String {
    let sign = if bits >> (width - 1) & 1 == 1 {
        "-"
    } else {
        ""
    };
    let payload = bits & ((1 << fraction) - 1);
    if payload == 0 {
        return format!("{sign}0x1p+{exponent}");
    }
    // The fraction as whole hexadecimal digits, left-aligned, its trailing zeros dropped.
    let digits = fraction.div_ceil(4);
    let aligned = payload << (digits * 4 - fraction);
    let hex = format!("{aligned:0width$x}", width = digits as usize);
    format!("{sign}0x1.{}p+{exponent}", hex.trim_end_matches('0'))
}

impl SpirvReader {
    /// A reader for SPIR-V modules.
    pub const fn new() -> Self {
        Self
    }

    /// Reads the module `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, MachineCodeError> {
        let mut builder = TreeBuilder::new();
        let program = self.program_into(&mut builder, bytes, 0)?;
        let language = vec![(AttributeKey::Language.into(), text("code:machine"))];
        let root = builder.push(NodeType::ROOT, span(0, bytes.len()), language, &[program])?;
        Ok(builder.finish(root)?)
    }

    /// Reads the module `bytes` into a `Program` node inside `builder`, for a container
    /// that holds a module among other things. The bytes sit at `offset` in the
    /// builder's source, so every span is shifted by it; addresses are not, since they
    /// are offsets in the module.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
    ) -> Result<NodeId, MachineCodeError> {
        if bytes.len() < 20 || !bytes.len().is_multiple_of(4) {
            return Err(decoder(
                "a SPIR-V module is whole words, five of them a header",
            ));
        }
        let little: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect();
        let (words, order) = if little[0] == MAGIC_NUMBER {
            (little, ByteOrder::Little)
        } else if little[0] == MAGIC_NUMBER.swap_bytes() {
            let words = little.into_iter().map(u32::swap_bytes).collect();
            (words, ByteOrder::Big)
        } else {
            return Err(decoder("no SPIR-V magic number"));
        };
        let mut collected = SpirvCollector::default();
        rspirv::binary::parse_words(&words, &mut collected).map_err(decoder)?;
        let header = collected
            .header
            .ok_or_else(|| decoder("a SPIR-V module without its header"))?;

        let isa = InstructionSet::SPIRV;
        let assembly = AssemblyReader::new(isa, AssemblySyntax::Spirv);
        let mut floats: HashMap<u32, u32> = HashMap::new();
        let mut sets: HashMap<u32, &'static InstructionTable<ExtInstOp>> = HashMap::new();
        let mut items = Vec::new();
        let mut position = 5;
        for instruction in &collected.instructions {
            let count = words
                .get(position)
                .map(|word| (word >> 16) as usize)
                .filter(|&count| count > 0)
                .ok_or_else(|| decoder("an instruction without words"))?;
            let (start, end) = (position * 4, (position + count) * 4);
            match instruction.class.opcode {
                Op::TypeFloat => {
                    if let (Some(id), Some(Operand::LiteralBit32(width))) =
                        (instruction.result_id, instruction.operands.first())
                    {
                        floats.insert(id, *width);
                    }
                }
                Op::ExtInstImport => {
                    if let (Some(id), Some(Operand::LiteralString(name))) =
                        (instruction.result_id, instruction.operands.first())
                        && let Some(table) = rspirv::grammar::ext_inst_table(name)
                    {
                        sets.insert(id, table);
                    }
                }
                _ => {}
            }
            let printed = Self::printed(instruction, &floats, &sets);
            let attributes = vec![("address".to_string(), AttributeValue::Integer(start as i64))];
            items.push(assembly.instruction_into(
                builder,
                &printed,
                span(offset + start, offset + end),
                attributes,
            )?);
            position += count;
        }
        if position != words.len() {
            return Err(decoder("the words do not end with an instruction"));
        }

        let (major, minor) = header.version();
        let mut attributes = vec![
            (AttributeKey::Language.into(), text("code:machine")),
            ("isa".to_string(), text(isa.as_str())),
            ("syntax".to_string(), text(AssemblySyntax::Spirv.name())),
            ("version".to_string(), text(format!("{major}.{minor}"))),
            (
                "bound".to_string(),
                AttributeValue::Integer(i64::from(header.bound)),
            ),
        ];
        if let Some(order) = isa.stated_byte_order(order) {
            attributes.push((AttributeKey::ByteOrder.to_string(), text(order.name())));
        }
        let whole = span(offset, offset + bytes.len());
        Ok(builder.push(MachineNode::Program.node_type(), whole, attributes, &items)?)
    }

    /// Reads the module `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, MachineCodeError> {
        self.read(bytes).map(Uast::Tree)
    }

    /// `instruction` as `spirv-dis --raw-id` prints it, given the width of each float
    /// type and the table of each extended instruction set imported so far.
    fn printed(
        instruction: &Instruction,
        floats: &HashMap<u32, u32>,
        sets: &HashMap<u32, &'static InstructionTable<ExtInstOp>>,
    ) -> String {
        let mut operands = instruction.operands.clone();
        let mut named = Vec::new();
        match instruction.class.opcode {
            // A float constant's literal is its bits; it is printed as the number.
            Op::Constant | Op::SpecConstant => {
                let width = instruction.result_type.and_then(|ty| floats.get(&ty));
                let number = match (width, operands.first()) {
                    (Some(32), Some(Operand::LiteralBit32(bits))) => {
                        let value = f32::from_bits(*bits);
                        Some(if value.is_finite() {
                            format!("{value:?}")
                        } else {
                            non_finite(u64::from(*bits), 32, 23, 128)
                        })
                    }
                    (Some(64), Some(Operand::LiteralBit64(bits))) => {
                        let value = f64::from_bits(*bits);
                        Some(if value.is_finite() {
                            format!("{value:?}")
                        } else {
                            non_finite(*bits, 64, 52, 1024)
                        })
                    }
                    _ => None,
                };
                if let Some(number) = number {
                    named.push((0, number));
                }
            }
            // `OpExtInst %float %1 Sqrt %x`: the instruction is named in its set.
            Op::ExtInst => {
                if let (Some(Operand::IdRef(set)), Some(Operand::LiteralExtInstInteger(code))) =
                    (operands.first(), operands.get(1))
                    && let Some(found) = sets.get(set).and_then(|table| table.lookup_opcode(*code))
                {
                    named.push((1, found.opname.to_string()));
                }
            }
            _ => {}
        }
        let mut parts = Vec::new();
        if let Some(id) = instruction.result_id {
            parts.push(format!("%{id} ="));
        }
        parts.push(format!("Op{}", instruction.class.opname));
        if let Some(ty) = instruction.result_type {
            parts.push(format!("%{ty}"));
        }
        for (index, operand) in operands.drain(..).enumerate() {
            match named.iter().find(|(at, _)| *at == index) {
                Some((_, name)) => parts.push(name.clone()),
                None => parts.push(operand.disassemble()),
            }
        }
        parts.join(" ")
    }
}

#[cfg(test)]
#[path = "spirv_reader_tests.rs"]
mod tests;
