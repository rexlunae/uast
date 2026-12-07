use serde::{Deserialize, Serialize};
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId,
    NodeType, Processor, ProcessorFeature, Span, Tree, TreeBuilder, Uast,
};

use crate::{CapstoneTarget, CrateTarget, MachineCodeError, processor_features};

/// A reader for machine code: bytes decoded into the `machine` dialect.
///
/// The tree has the shape an assembly reader gives the same program's text —
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa, syntax, byte_order? }
///    └─ Instruction { address } | Data { address } …
/// ```
///
/// — so the two can be compared. An `Instruction` spans its encoding bytes and its
/// parts (mnemonic, operands, registers) carry what the decoder printed as `text`,
/// read by the assembly reader, because their bits are rarely a byte range of their
/// own. Bytes that do not decode are kept as `Data` runs, never dropped, and the read
/// resumes at the next position an instruction may start.
///
/// An `address` attribute is an `Integer` holding the address's 64 bits in two's
/// complement, so a high-half address (a kernel's `0xffff_8000_0000_0000`) is stored
/// whole and reads back exactly as `bits as u64`.
///
/// The decoder is Capstone, which reads x86 in all three modes, Arm and Thumb, AArch64,
/// MIPS, PowerPC, SPARC, z/Architecture, RISC-V, SuperH, m68k, the 6800 family, the
/// 6502 family, TMS320C6000, XCore, TriCore, eBPF and the EVM; and for AVR, MSP430,
/// SM83, PIC18, M16C, RX, Hexagon, IA-64, VAX, Z80 and 8051, decoder crates of their
/// own ([`CrateTarget`]).
///
/// A reader [`on`](Self::on) a processor states it on the `Program` and refuses the
/// instructions the processor lacks a feature of: each is `Data { address, needs }`
/// over its bytes, `needs` naming the missing features as LLVM does (`avx512f`,
/// `sve`), and the read goes on after it. Only features the registry records some
/// processor having are refused, and only those the decoder or the mnemonic shows an
/// instruction needs (on x86-64 and AArch64), so an instruction is never refused for
/// what is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineReader {
    isa: InstructionSet,
    byte_order: Option<ByteOrder>,
    address: u64,
    processor: Option<Processor>,
}

impl MachineReader {
    /// A reader for `isa` machine code, loaded at address 0, in the instruction set's
    /// usual byte order.
    pub const fn new(isa: InstructionSet) -> Self {
        Self {
            isa,
            byte_order: None,
            address: 0,
            processor: None,
        }
    }

    /// The same reader for code in byte order `order`. The tree states the order where
    /// it changes meaning (spec 0001 §4.4).
    pub const fn with_byte_order(mut self, order: ByteOrder) -> Self {
        self.byte_order = Some(order);
        self
    }

    /// The same reader for code loaded at `address`, which the instructions' addresses
    /// and any PC-relative targets the decoder prints are counted from.
    pub const fn at(mut self, address: u64) -> Self {
        self.address = address;
        self
    }

    /// The same reader for code that runs on `processor`, which must execute the
    /// reader's instruction set.
    pub const fn on(mut self, processor: Processor) -> Self {
        self.processor = Some(processor);
        self
    }

    /// Whether a decoder here reads `isa` machine code in its usual byte order.
    pub fn decodes(isa: InstructionSet) -> bool {
        CrateTarget::of(isa).is_some()
            || isa
                .byte_order()
                .and_then(|order| CapstoneTarget::of(isa, order))
                .is_some_and(|target| target.build().is_ok())
    }

    fn order(&self) -> Option<ByteOrder> {
        self.byte_order.or(self.isa.byte_order())
    }

    /// Reads `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, MachineCodeError> {
        let mut builder = TreeBuilder::new();
        let program = self.program_into(&mut builder, bytes, 0, &[])?;
        let whole = span(0, bytes.len());
        let language = vec![(
            AttributeKey::Language.into(),
            AttributeValue::Text("code:machine".to_string()),
        )];
        let root = builder.push(NodeType::ROOT, whole, language, &[program])?;
        Ok(builder.finish(root)?)
    }

    /// Decodes `bytes` into a `Program` node inside `builder`, for a container that
    /// holds code among other things (an executable's text section).
    ///
    /// The bytes sit at `offset` in the builder's source, so every span is shifted by
    /// it. Each `(address, name)` in `labels` becomes a `Label` before the instruction
    /// at that address, as a symbol table names it; a label at no instruction boundary
    /// is left out rather than splitting an instruction. The program states its
    /// language, `code:machine`, so that inside a container it opens the machine
    /// dialect as an embedded language.
    pub fn program_into(
        &self,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
        labels: &[(u64, String)],
    ) -> Result<NodeId, MachineCodeError> {
        let order = self
            .order()
            .ok_or(MachineCodeError::Unsupported(self.isa))?;
        if let Some(processor) = self.processor
            && processor.isa() != self.isa
        {
            return Err(MachineCodeError::ForeignProcessor(processor, self.isa));
        }
        if let Some(target) = CrateTarget::of(self.isa) {
            // These decoders read the byte orders the registry gives their instruction
            // sets (IA-64 fetches its bundles little-endian in either).
            if !self.isa.byte_orders().contains(&order) {
                return Err(MachineCodeError::Unsupported(self.isa));
            }
            return self.crate_into(target, order, builder, bytes, offset, labels);
        }
        let target =
            CapstoneTarget::of(self.isa, order).ok_or(MachineCodeError::Unsupported(self.isa))?;
        let mut capstone = target.build()?;
        if self.processor.is_some() {
            capstone.set_detail(true)?;
        }
        let assembly = AssemblyReader::new(self.isa, target.syntax());
        let step = target.step();
        let mut labels: Vec<&(u64, String)> = labels.iter().collect();
        labels.sort_by_key(|(address, _)| *address);
        let mut next_label = 0;

        let mut items: Vec<NodeId> = Vec::new();
        let mut position = 0usize;
        let mut data_start: Option<usize> = None;
        while position < bytes.len() {
            // Decode a whole run at once, not one instruction at a time: the decoder
            // carries state from one instruction to the next (a Thumb `it` block makes
            // the instructions after it conditional) that a fresh start would lose. A
            // run ends at bytes that will not decode, which are skipped one smallest
            // instruction at a time, so the read finds the next boundary it can.
            let run_address = self.address.wrapping_add(position as u64);
            let decoded = capstone.disasm_all(&bytes[position..], run_address)?;
            let mut consumed = 0usize;
            for instruction in decoded.iter() {
                let at = position + consumed;
                let length = instruction.len().max(1);
                if let Some(start) = data_start.take() {
                    items.push(self.data(builder, offset, start, at)?);
                }
                let address = instruction.address();
                push_labels(builder, &labels, &mut next_label, address, &mut items)?;
                let span = span(offset + at, offset + at + length);
                if let Some(needs) = self.lacking(&capstone, instruction)? {
                    let attributes = vec![
                        (
                            "address".to_string(),
                            AttributeValue::Integer(address as i64),
                        ),
                        ("needs".to_string(), AttributeValue::Text(needs)),
                    ];
                    items.push(builder.push_leaf(
                        MachineNode::Data.node_type(),
                        span,
                        attributes,
                    )?);
                    consumed += length;
                    continue;
                }
                let text = match (instruction.mnemonic(), instruction.op_str()) {
                    (Some(mnemonic), Some(operands)) if !operands.is_empty() => {
                        format!("{mnemonic} {operands}")
                    }
                    (Some(mnemonic), _) => mnemonic.to_string(),
                    (None, _) => String::new(),
                };
                let attributes = vec![(
                    "address".to_string(),
                    AttributeValue::Integer(address as i64),
                )];
                items.push(assembly.instruction_into(builder, &text, span, attributes)?);
                consumed += length;
            }
            position += consumed;
            if position < bytes.len() {
                data_start.get_or_insert(position);
                position = (position + step).min(bytes.len());
            }
        }
        if let Some(start) = data_start {
            items.push(self.data(builder, offset, start, bytes.len())?);
        }

        self.program(builder, items, target.syntax(), order, offset, bytes.len())
    }

    /// The features of `instruction` the reader's processor lacks, joined by commas, or
    /// `None` when it lacks none or the reader is on no processor.
    fn lacking(
        &self,
        capstone: &capstone::Capstone,
        instruction: &capstone::Insn<'_>,
    ) -> Result<Option<String>, MachineCodeError> {
        let Some(processor) = self.processor else {
            return Ok(None);
        };
        let detail = capstone.insn_detail(instruction)?;
        let groups: Vec<String> = detail
            .groups()
            .iter()
            .filter_map(|&group| capstone.group_name(group))
            .collect();
        let missing: Vec<&str> = processor_features::needed(
            self.isa,
            &groups,
            instruction.mnemonic().unwrap_or(""),
            instruction.op_str().unwrap_or(""),
            instruction.bytes(),
        )
        .into_iter()
        .filter(|&feature| processor.lacks(feature))
        .map(ProcessorFeature::name)
        .collect();
        Ok((!missing.is_empty()).then(|| missing.join(",")))
    }

    /// Decodes `bytes` with a yaxpeax decoder, one instruction at a time, into a
    /// `Program` node, as [`Self::program_into`] does with Capstone.
    fn crate_into(
        &self,
        target: CrateTarget,
        order: ByteOrder,
        builder: &mut TreeBuilder,
        bytes: &[u8],
        offset: usize,
        labels: &[(u64, String)],
    ) -> Result<NodeId, MachineCodeError> {
        let assembly = AssemblyReader::new(self.isa, target.syntax());
        let mut labels: Vec<&(u64, String)> = labels.iter().collect();
        labels.sort_by_key(|(address, _)| *address);
        let mut next_label = 0;
        let mut items: Vec<NodeId> = Vec::new();
        let mut position = 0usize;
        let mut data_start: Option<usize> = None;
        while position < bytes.len() {
            let address = self.address.wrapping_add(position as u64);
            let Some((length, slots)) = target.decode(&bytes[position..], address) else {
                data_start.get_or_insert(position);
                position += target.skip(&bytes[position..]);
                continue;
            };
            if let Some(start) = data_start.take() {
                items.push(self.data(builder, offset, start, position)?);
            }
            push_labels(builder, &labels, &mut next_label, address, &mut items)?;
            // The instructions of one IA-64 bundle share its bytes and its address.
            let span = span(offset + position, offset + position + length);
            for slot in slots {
                let mut attributes = vec![(
                    "address".to_string(),
                    AttributeValue::Integer(address as i64),
                )];
                attributes.extend(slot.attributes);
                items.push(assembly.instruction_into(builder, &slot.text, span, attributes)?);
            }
            position += length;
        }
        if let Some(start) = data_start {
            items.push(self.data(builder, offset, start, bytes.len())?);
        }
        self.program(builder, items, target.syntax(), order, offset, bytes.len())
    }

    /// The `Program` node over `length` bytes at `offset` holding `items`.
    fn program(
        &self,
        builder: &mut TreeBuilder,
        items: Vec<NodeId>,
        syntax: AssemblySyntax,
        order: ByteOrder,
        offset: usize,
        length: usize,
    ) -> Result<NodeId, MachineCodeError> {
        let mut attributes = vec![
            (
                AttributeKey::Language.into(),
                AttributeValue::Text("code:machine".to_string()),
            ),
            (
                "isa".to_string(),
                AttributeValue::Text(self.isa.as_str().to_string()),
            ),
            (
                "syntax".to_string(),
                AttributeValue::Text(syntax.name().to_string()),
            ),
        ];
        if let Some(processor) = self.processor {
            attributes.push((
                "processor".to_string(),
                AttributeValue::Text(processor.as_str().to_string()),
            ));
        }
        if let Some(order) = self.isa.stated_byte_order(order) {
            attributes.push((
                AttributeKey::ByteOrder.to_string(),
                AttributeValue::Text(order.name().to_string()),
            ));
        }
        let whole = span(offset, offset + length);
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
        Ok(builder.push_leaf(
            MachineNode::Data.node_type(),
            span(offset + start, offset + end),
            attributes,
        )?)
    }
}

/// Pushes a `Label` for each of `labels`, from `next` on, at `address`, passing over
/// those before it, which fall inside an instruction.
fn push_labels(
    builder: &mut TreeBuilder,
    labels: &[&(u64, String)],
    next: &mut usize,
    address: u64,
    items: &mut Vec<NodeId>,
) -> Result<(), MachineCodeError> {
    while let Some((label_address, name)) = labels.get(*next).copied()
        && *label_address <= address
    {
        if *label_address == address {
            let named = vec![("name".to_string(), AttributeValue::Text(name.clone()))];
            items.push(builder.push_leaf(MachineNode::Label.node_type(), Span::EMPTY, named)?);
        }
        *next += 1;
    }
    Ok(())
}

fn span(start: usize, end: usize) -> Span {
    Span {
        start: start as u64,
        end: end as u64,
    }
}

#[cfg(test)]
#[path = "machine_reader_tests.rs"]
mod tests;
