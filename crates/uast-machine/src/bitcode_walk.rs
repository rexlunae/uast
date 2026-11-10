use uast_core::{AttributeValue, MachineNode, NodeId, Span, TreeBuilder};

use crate::MachineCodeError;
use crate::abbreviation_op::AbbreviationOp;
use crate::bit_cursor::BitCursor;
use crate::bitcode_names::{block_name, record_name};
use crate::bitcode_record::BitcodeRecord;
use crate::block_info::BlockInfo;

/// The magic number of the wrapper some bitcode is written in (Darwin, Metal).
pub(crate) const WRAPPER_MAGIC: [u8; 4] = [0xde, 0xc0, 0x17, 0x0b];
/// The magic number LLVM IR bitcode opens with: `BC` `0xC0DE`.
pub(crate) const BITCODE_MAGIC: [u8; 4] = [b'B', b'C', 0xc0, 0xde];

/// The `BLOCKINFO` block's id.
const BLOCKINFO: u64 = 0;
/// The function block, whose `INST_*` records are instructions.
const FUNCTION_BLOCK: u64 = 12;
/// How deep blocks may nest before the stream is taken as malformed.
const MAX_DEPTH: usize = 64;

fn malformed(what: impl std::fmt::Display) -> MachineCodeError {
    MachineCodeError::Decoder(format!("malformed LLVM bitstream: {what}"))
}

fn text(value: impl Into<String>) -> AttributeValue {
    AttributeValue::Text(value.into())
}

/// A walk over one LLVM bitstream, building its blocks and records into a tree.
pub(crate) struct BitcodeWalk<'a, 'b> {
    builder: &'b mut TreeBuilder,
    cursor: BitCursor<'a>,
    /// Where the stream's bytes sit in the builder's source.
    offset: usize,
    /// What `BLOCKINFO` has said so far, by block id.
    infos: Vec<BlockInfo>,
}

impl<'a, 'b> BitcodeWalk<'a, 'b> {
    /// The nodes of bitcode `bytes`, which sit at `offset` in the builder's source:
    /// the wrapper header if there is one and the magic number as `Data`, then a
    /// `Section` per top-level block.
    pub(crate) fn nodes(
        builder: &'b mut TreeBuilder,
        bytes: &'a [u8],
        offset: usize,
    ) -> Result<Vec<NodeId>, MachineCodeError> {
        let mut nodes = Vec::new();
        let mut start = 0;
        let mut end = bytes.len();
        if bytes.starts_with(&WRAPPER_MAGIC) {
            let field = |at: usize| {
                bytes
                    .get(at..at + 4)
                    .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]) as usize)
                    .ok_or_else(|| malformed("the wrapper header runs past the bytes"))
            };
            start = field(8)?;
            end = start
                .checked_add(field(12)?)
                .filter(|&end| end <= bytes.len() && start >= 20)
                .ok_or_else(|| malformed("the wrapper places the bitcode past the bytes"))?;
            nodes.push(builder.push_leaf(
                MachineNode::Data.node_type(),
                Self::bytes_span(offset, 0, 20),
                Vec::new(),
            )?);
        }
        let stream = &bytes[start..end];
        if !stream.starts_with(&BITCODE_MAGIC) {
            return Err(malformed("no `BC 0xC0DE` magic"));
        }
        nodes.push(builder.push_leaf(
            MachineNode::Data.node_type(),
            Self::bytes_span(offset, start, start + 4),
            Vec::new(),
        )?);
        let mut walk = BitcodeWalk {
            builder,
            cursor: BitCursor::new(stream),
            offset: offset + start,
            infos: Vec::new(),
        };
        walk.cursor.seek(32).ok_or_else(|| malformed("no stream"))?;
        while walk.cursor.remaining() > 0 {
            // Zero bits to the end are padding.
            let mut rest = walk.cursor;
            if (0..rest.remaining()).all(|_| rest.fixed(1) == Some(0)) {
                break;
            }
            let at = walk.cursor.at();
            match walk.cursor.fixed(2) {
                Some(1) => nodes.push(walk.block(at, 0)?),
                _ => return Err(malformed("a top-level entry that is not a block")),
            }
        }
        // Padding after the last block (blocks end on words, so on bytes), and any
        // bytes the wrapper leaves after the bitcode, are `Data`.
        let padding = start + walk.cursor.at() / 8;
        if padding < bytes.len() {
            nodes.push(walk.builder.push_leaf(
                MachineNode::Data.node_type(),
                Self::bytes_span(offset, padding, bytes.len()),
                Vec::new(),
            )?);
        }
        Ok(nodes)
    }

    fn bytes_span(offset: usize, start: usize, end: usize) -> Span {
        Span {
            start: (offset + start) as u64,
            end: (offset + end) as u64,
        }
    }

    /// The bytes that hold bits `start..end` of the stream.
    fn span(&self, start: usize, end: usize) -> Span {
        Self::bytes_span(self.offset, start / 8, end.div_ceil(8))
    }

    fn info(&mut self, id: u64) -> &mut BlockInfo {
        let index = match self.infos.iter().position(|info| info.id == id) {
            Some(index) => index,
            None => {
                self.infos.push(BlockInfo::new(id));
                self.infos.len() - 1
            }
        };
        &mut self.infos[index]
    }

    /// The block whose `ENTER_SUBBLOCK` id began at bit `start`, read after the id.
    fn block(&mut self, start: usize, depth: usize) -> Result<NodeId, MachineCodeError> {
        if depth > MAX_DEPTH {
            return Err(malformed("blocks nest too deep"));
        }
        let truncated = || malformed("a block runs past the stream");
        let id = self.cursor.vbr(8).ok_or_else(truncated)?;
        let width = self.cursor.vbr(4).ok_or_else(truncated)?;
        if !(1..=32).contains(&width) {
            return Err(malformed("a block's abbreviation width is out of range"));
        }
        let width = width as u32;
        self.cursor.align().ok_or_else(truncated)?;
        let words = self.cursor.fixed(32).ok_or_else(truncated)? as usize;
        let end = words
            .checked_mul(32)
            .and_then(|bits| bits.checked_add(self.cursor.at()))
            .filter(|&end| end <= self.cursor.end())
            .ok_or_else(truncated)?;

        let mut abbreviations = self
            .infos
            .iter()
            .find(|info| info.id == id)
            .map(|info| info.abbreviations.clone())
            .unwrap_or_default();
        // In `BLOCKINFO`, the block the records and abbreviations are about.
        let mut about: Option<u64> = None;
        let mut children = Vec::new();
        loop {
            let at = self.cursor.at();
            let entry = self.cursor.fixed(width).ok_or_else(truncated)?;
            match entry {
                0 => {
                    self.cursor.align().ok_or_else(truncated)?;
                    break;
                }
                1 => children.push(self.block(at, depth + 1)?),
                2 => {
                    let ops = AbbreviationOp::define(&mut self.cursor)
                        .ok_or_else(|| malformed("an abbreviation's definition"))?;
                    if id == BLOCKINFO {
                        let about =
                            about.ok_or_else(|| malformed("an abbreviation before SETBID"))?;
                        self.info(about).abbreviations.push(ops);
                    } else {
                        abbreviations.push(ops);
                    }
                    let attributes = vec![
                        ("name".to_string(), text("DEFINE_ABBREV")),
                        Self::bit_offset(at),
                        Self::bit_length(at, self.cursor.at()),
                    ];
                    let span = self.span(at, self.cursor.at());
                    children.push(self.builder.push_leaf(
                        MachineNode::Directive.node_type(),
                        span,
                        attributes,
                    )?);
                }
                _ => {
                    let record = if entry == 3 {
                        self.unabbreviated()?
                    } else {
                        let ops = abbreviations
                            .get(entry as usize - 4)
                            .ok_or_else(|| malformed("an abbreviation that is not defined"))?;
                        self.abbreviated(ops)?
                    };
                    if id == BLOCKINFO {
                        self.learn(&mut about, &record)?;
                    }
                    let abbreviation = (entry != 3).then_some(entry);
                    children.push(self.record(id, at, abbreviation, &record)?);
                }
            }
            if self.cursor.at() > end {
                return Err(truncated());
            }
        }
        if self.cursor.at() != end {
            return Err(malformed("a block ends before its stated length"));
        }

        let mut attributes = Vec::new();
        match self.block_name(id) {
            Some(name) => attributes.push(("name".to_string(), text(name))),
            None => attributes.push(("block_id".to_string(), AttributeValue::Integer(id as i64))),
        }
        attributes.push((
            "abbreviation_width".to_string(),
            AttributeValue::Integer(i64::from(width)),
        ));
        if !start.is_multiple_of(8) {
            attributes.push(Self::bit_offset(start));
        }
        let span = self.span(start, end);
        Ok(self.builder.push(
            MachineNode::Section.node_type(),
            span,
            attributes,
            &children,
        )?)
    }

    fn block_name(&self, id: u64) -> Option<String> {
        if id != BLOCKINFO
            && let Some(name) = self
                .infos
                .iter()
                .find(|info| info.id == id)
                .and_then(|info| info.name.clone())
        {
            return Some(name);
        }
        block_name(id).map(str::to_string)
    }

    fn record_name(&self, block: u64, code: u64) -> Option<String> {
        if block != BLOCKINFO
            && let Some(name) = self
                .infos
                .iter()
                .find(|info| info.id == block)
                .and_then(|info| info.record_name(code))
        {
            return Some(name.to_string());
        }
        record_name(block, code).map(str::to_string)
    }

    /// Takes in what a `BLOCKINFO` record says: the block it is about, or a name.
    fn learn(
        &mut self,
        about: &mut Option<u64>,
        record: &BitcodeRecord,
    ) -> Result<(), MachineCodeError> {
        let chars = |values: &[(u64, usize, usize)]| -> String {
            values
                .iter()
                .map(|&(value, _, _)| char::from(value as u8))
                .collect()
        };
        match record.code {
            1 => {
                let id = record
                    .values
                    .first()
                    .ok_or_else(|| malformed("SETBID without a block id"))?
                    .0;
                *about = Some(id);
            }
            2 => {
                let about = about.ok_or_else(|| malformed("BLOCKNAME before SETBID"))?;
                self.info(about).name = Some(chars(&record.values));
            }
            3 => {
                let about = about.ok_or_else(|| malformed("SETRECORDNAME before SETBID"))?;
                let (code, name) = record
                    .values
                    .split_first()
                    .ok_or_else(|| malformed("SETRECORDNAME without a code"))?;
                let name = chars(name);
                self.info(about).record_names.push((code.0, name));
            }
            _ => {}
        }
        Ok(())
    }

    fn bit_offset(start: usize) -> (String, AttributeValue) {
        (
            "bit_offset".to_string(),
            AttributeValue::Integer((start % 8) as i64),
        )
    }

    fn bit_length(start: usize, end: usize) -> (String, AttributeValue) {
        (
            "bit_length".to_string(),
            AttributeValue::Integer((end - start) as i64),
        )
    }

    /// An `UNABBREV_RECORD`: its code, operand count and operands, each six-bit VBR.
    fn unabbreviated(&mut self) -> Result<BitcodeRecord, MachineCodeError> {
        let truncated = || malformed("a record runs past the stream");
        let code_start = self.cursor.at();
        let code = self.cursor.vbr(6).ok_or_else(truncated)?;
        let code_bits = (code_start, self.cursor.at());
        // Each operand takes at least six bits, so a count past the stream runs out.
        let count = self.cursor.vbr(6).ok_or_else(truncated)?;
        let mut values = Vec::new();
        for _ in 0..count {
            let start = self.cursor.at();
            let value = self.cursor.vbr(6).ok_or_else(truncated)?;
            values.push((value, start, self.cursor.at()));
        }
        Ok(BitcodeRecord {
            code,
            code_bits,
            values,
            blob: None,
        })
    }

    /// A record written by abbreviation `ops`, whose first operand is its code.
    fn abbreviated(&mut self, ops: &[AbbreviationOp]) -> Result<BitcodeRecord, MachineCodeError> {
        let truncated = || malformed("a record runs past the stream");
        let (first, rest) = ops
            .split_first()
            .ok_or_else(|| malformed("an abbreviation with no operands"))?;
        let code_start = self.cursor.at();
        let code = first
            .scalar(&mut self.cursor)
            .ok_or_else(|| malformed("an abbreviation whose code is not a scalar"))?;
        let code_bits = (code_start, self.cursor.at());
        let mut values = Vec::new();
        let mut blob = None;
        for op in rest {
            match op {
                AbbreviationOp::Array(element) => {
                    // An element may take no bits (a literal), so the count is held to
                    // what the stream could hold were each element a bit.
                    let count = self.cursor.vbr(6).ok_or_else(truncated)?;
                    if count > self.cursor.remaining() as u64 {
                        return Err(truncated());
                    }
                    for _ in 0..count {
                        let start = self.cursor.at();
                        let value = element.scalar(&mut self.cursor).ok_or_else(truncated)?;
                        values.push((value, start, self.cursor.at()));
                    }
                }
                AbbreviationOp::Blob => {
                    let count = self.cursor.vbr(6).ok_or_else(truncated)? as usize;
                    self.cursor.align().ok_or_else(truncated)?;
                    let start = self.cursor.at() / 8;
                    if count > self.cursor.remaining() / 8 {
                        return Err(truncated());
                    }
                    self.cursor
                        .seek(self.cursor.at() + count * 8)
                        .ok_or_else(truncated)?;
                    self.cursor.align().ok_or_else(truncated)?;
                    blob = Some((start, start + count));
                }
                scalar => {
                    let start = self.cursor.at();
                    let value = scalar.scalar(&mut self.cursor).ok_or_else(truncated)?;
                    values.push((value, start, self.cursor.at()));
                }
            }
        }
        Ok(BitcodeRecord {
            code,
            code_bits,
            values,
            blob,
        })
    }

    /// The node of `record` in block `block`, which began at bit `start`: an
    /// `Instruction` for a function's `INST_*` records, otherwise a `Directive`.
    fn record(
        &mut self,
        block: u64,
        start: usize,
        abbreviation: Option<u64>,
        record: &BitcodeRecord,
    ) -> Result<NodeId, MachineCodeError> {
        let name = self.record_name(block, record.code);
        let named = match &name {
            Some(name) => ("name".to_string(), text(name.clone())),
            None => (
                "code".to_string(),
                AttributeValue::Integer(record.code as i64),
            ),
        };
        // Whether a record is an instruction is LLVM's to say by its code, whatever a
        // `BLOCKINFO` block renames it.
        let instruction = block == FUNCTION_BLOCK
            && record_name(block, record.code).is_some_and(|name| name.starts_with("INST_"));
        let mut children = Vec::new();
        if instruction {
            let (code_start, code_end) = record.code_bits;
            let span = self.span(code_start, code_end);
            children.push(self.builder.push_leaf(
                MachineNode::Mnemonic.node_type(),
                span,
                vec![named.clone()],
            )?);
        }
        for &(value, value_start, value_end) in &record.values {
            let attributes = vec![("value".to_string(), AttributeValue::Integer(value as i64))];
            let span = self.span(value_start, value_end);
            children.push(self.builder.push_leaf(
                MachineNode::Immediate.node_type(),
                span,
                attributes,
            )?);
        }
        if let Some((blob_start, blob_end)) = record.blob {
            children.push(self.builder.push_leaf(
                MachineNode::Data.node_type(),
                Self::bytes_span(self.offset, blob_start, blob_end),
                Vec::new(),
            )?);
        }
        let end = self.cursor.at();
        let mut attributes = Vec::new();
        if !instruction {
            attributes.push(named);
        }
        if let Some(abbreviation) = abbreviation {
            attributes.push((
                "abbreviation".to_string(),
                AttributeValue::Integer(abbreviation as i64),
            ));
        }
        attributes.push(Self::bit_offset(start));
        attributes.push(Self::bit_length(start, end));
        let kind = if instruction {
            MachineNode::Instruction
        } else {
            MachineNode::Directive
        };
        let span = self.span(start, end);
        Ok(self
            .builder
            .push(kind.node_type(), span, attributes, &children)?)
    }
}
