use std::ops::Range;

use serde::{Deserialize, Serialize};
use uast_core::{
    AssemblySyntax, AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, NodeType, Span,
    Tree, TreeBuilder, Uast,
};

use crate::piece::Piece;
use crate::reading::Reading;
use crate::{AsmError, Lexicon, RegisterFile, scanner};

/// A reader for assembly language, for any instruction set and the common syntaxes.
///
/// It reads text into the `machine` dialect, losslessly: every statement and comment
/// is a node spanning its text, and nothing in the source is dropped. The tree is
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa, syntax, byte_order? }
///    ├─ Comment | Label | Directive | Instruction | Error …   (before any section)
///    └─ Section { name }
///       └─ Directive (the switch), then the statements it governs
/// ```
///
/// An `Instruction` holds its `Prefix`es, its `Mnemonic` and the mnemonic's dotted
/// `Modifier`s (`b.eq` is `b` and `.eq`), and an `Operand` per comma-separated operand.
/// An operand holds `Register`s (recognised against the instruction set's register
/// file), `Immediate`s (with their `value` when it is an integer), `Memory` references
/// (bracketed, or `disp(base, index, scale)`, each register and constant in one
/// carrying its [`MemoryRole`](uast_core::MemoryRole) as a `role`), `Address`es
/// (symbols and expressions) and `Modifier`s (`qword ptr`, `lsl`). The reader does not validate mnemonics: what
/// an instruction set accepts is the machine-code reader's question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblyReader {
    isa: InstructionSet,
    syntax: AssemblySyntax,
    byte_order: Option<ByteOrder>,
}

impl AssemblyReader {
    /// A reader for `isa` written in `syntax`.
    pub const fn new(isa: InstructionSet, syntax: AssemblySyntax) -> Self {
        Self {
            isa,
            syntax,
            byte_order: None,
        }
    }

    /// The same reader, for a program built for `order`. The tree states the order
    /// only where it changes meaning (spec 0001 §4.4): for a bi-endian instruction set,
    /// or an order the instruction set does not usually run in.
    pub const fn with_byte_order(mut self, order: ByteOrder) -> Self {
        self.byte_order = Some(order);
        self
    }

    /// The instruction set this reader reads.
    pub const fn isa(&self) -> InstructionSet {
        self.isa
    }

    /// The syntax this reader reads.
    pub const fn syntax(&self) -> AssemblySyntax {
        self.syntax
    }

    /// Reads `source` into a tree.
    pub fn read(&self, source: &str) -> Result<Tree, AsmError> {
        let lexicon = Lexicon::of(self.isa, self.syntax);
        // AMDGPU's `.amdgpu_metadata` … `.end_amdgpu_metadata` holds a YAML document,
        // kept whole as data. Each document is blanked once its opening directive is
        // found, and the source scanned again, so nothing in the YAML (a `/*` in a
        // scalar) is read as syntax.
        let (masked, pieces, regions) = if self.isa.as_str() == "amdgcn" {
            scan_around_metadata(source, &lexicon)
        } else {
            (
                source.to_string(),
                scanner::scan(source, &lexicon),
                Vec::new(),
            )
        };
        let (original, source) = (source, masked.as_str());
        let mut regions = regions.into_iter();
        // Statements are read from the source with its comments blanked, byte for byte,
        // so a comment a statement spans (one inside a PTX declaration's parentheses)
        // is never read as its syntax, and every span still points into `source`.
        let blanked = blank_comments(source, &pieces);
        let switchable = matches!(self.isa.as_str(), "x86" | "x86-64" | "x86-16" | "iamcu")
            && matches!(self.syntax, AssemblySyntax::Gnu | AssemblySyntax::Intel);
        let intel = Lexicon::of(self.isa, AssemblySyntax::Intel);
        let att = Lexicon::of(self.isa, AssemblySyntax::Gnu);
        let mut builder = TreeBuilder::new();
        let mut reading = Reading {
            source: &blanked,
            isa: self.isa,
            lexicon: &lexicon,
            registers: RegisterFile::of(self.isa),
            builder: &mut builder,
            detached: false,
            depth: 0,
            pending: Vec::new(),
            operation: String::new(),
            switched: None,
        };

        // Statements before the first section switch belong to the program; each switch
        // opens a section that runs to the next.
        let mut top: Vec<NodeId> = Vec::new();
        let mut section: Option<(String, usize, Vec<NodeId>)> = None;
        let mut first_start = None;
        let mut last_end = 0;
        let mut notes = if lexicon.sass {
            sass_notes(source, &pieces)
        } else if self.isa.as_str() == "amdgcn" {
            objdump_notes(source, &pieces)
        } else {
            Vec::new()
        };
        for (index, piece) in pieces.into_iter().enumerate() {
            let opens_metadata = matches!(&piece, Piece::Statement(range)
                if source[range.clone()].trim() == ".amdgpu_metadata");
            let (range, nodes, opens, ends) = match piece {
                Piece::Comment(range) => {
                    let comment = reading.leaf(MachineNode::Comment, &range, Vec::new())?;
                    (range, vec![comment], None, false)
                }
                Piece::Statement(range) => {
                    if let Some(note) = notes.get_mut(index) {
                        reading.pending = std::mem::take(note);
                    }
                    let statement = reading.statement(range.clone())?;
                    // `.intel_syntax noprefix` and `.att_syntax` switch how the x86
                    // statements after them are written.
                    if let Some(to) = switchable
                        .then(|| syntax_switch(&source[range.clone()]))
                        .flatten()
                    {
                        reading.lexicon = if to == AssemblySyntax::Intel {
                            &intel
                        } else {
                            &att
                        };
                        reading.switched = (to != self.syntax).then_some(to);
                    }
                    // A note is for an instruction; a directive or label leaves it.
                    reading.pending.clear();
                    let mut nodes = statement.nodes;
                    let mut range = range;
                    // The region is taken even when it is empty, keeping the next in step.
                    if opens_metadata
                        && let Some(region) = regions.next()
                        && let Some(document) = trimmed(original, region)
                    {
                        nodes.push(yaml_document(&mut reading, &document)?);
                        // The statement reaches over its document, so a section holding it does.
                        range.end = range.end.max(document.end);
                    }
                    (range, nodes, statement.section, statement.ends_section)
                }
            };
            if let Some(name) = opens {
                if let Some(open) = section.take() {
                    top.push(close_section(&mut reading, open, last_end)?);
                }
                section = Some((name, range.start, nodes));
            } else if let Some((_, _, members)) = section.as_mut() {
                members.extend(nodes);
            } else {
                top.extend(nodes);
            }
            first_start.get_or_insert(range.start);
            last_end = range.end;
            // MASM `name ENDS` closes its segment here; what follows is outside it.
            if ends && let Some(open) = section.take() {
                top.push(close_section(&mut reading, open, last_end)?);
            }
        }
        if let Some(open) = section.take() {
            top.push(close_section(&mut reading, open, last_end)?);
        }

        let mut attributes = vec![
            (
                "isa".to_string(),
                AttributeValue::Text(self.isa.as_str().to_string()),
            ),
            (
                "syntax".to_string(),
                AttributeValue::Text(self.syntax.name().to_string()),
            ),
        ];
        if let Some(order) = self
            .byte_order
            .and_then(|order| self.isa.stated_byte_order(order))
        {
            attributes.push((
                Tree::BYTE_ORDER.to_string(),
                AttributeValue::Text(order.name().to_string()),
            ));
        }
        let program_span = match first_start {
            Some(start) => Span {
                start: start as u64,
                end: last_end as u64,
            },
            None => Span::EMPTY,
        };
        let program = reading.builder.push(
            MachineNode::Program.node_type(),
            program_span,
            attributes,
            &top,
        )?;
        let root = reading.builder.push(
            NodeType::ROOT,
            Span {
                start: 0,
                end: source.len() as u64,
            },
            vec![(
                "language".to_string(),
                AttributeValue::Text("code:machine".to_string()),
            )],
            &[program],
        )?;
        Ok(builder.finish(root)?)
    }

    /// Reads one instruction's text into `builder` as an `Instruction` spanning `span`,
    /// with `attributes` of its own, and returns it.
    ///
    /// This is how a disassembler gives decoded bytes the structure an assembly reader
    /// gives text: the instruction spans its encoding in the tree's source, and its parts,
    /// which have no bytes of their own, carry the empty span and the `text` they were
    /// read from. A text that is not one well-formed instruction becomes an `Error` node
    /// carrying the text.
    pub fn instruction_into(
        &self,
        builder: &mut TreeBuilder,
        text: &str,
        span: Span,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, AsmError> {
        let lexicon = Lexicon::of(self.isa, self.syntax);
        let mut reading = Reading {
            source: text,
            isa: self.isa,
            lexicon: &lexicon,
            registers: RegisterFile::of(self.isa),
            builder,
            detached: true,
            depth: 0,
            pending: Vec::new(),
            operation: String::new(),
            switched: None,
        };
        let trimmed = text.trim();
        if trimmed.is_empty() || !crate::reading::balanced(trimmed, lexicon.quoting) {
            let mut attributes = attributes;
            attributes.push(("text".to_string(), AttributeValue::Text(text.to_string())));
            return Ok(reading
                .builder
                .push_leaf(NodeType::ERROR, span, attributes)?);
        }
        let start = text.len() - text.trim_start().len();
        reading.instruction_with(&(start..start + trimmed.len()), attributes, Some(span))
    }

    /// Reads `source` into a tree in the envelope.
    pub fn to_uast(&self, source: &str) -> Result<Uast, AsmError> {
        self.read(source).map(Uast::Tree)
    }
}

/// What the comments around each statement of `nvdisasm` output say about it, by the
/// statement's index in `pieces`: the `address` a `/*0040*/` just before it on its
/// line gives, and the `encoding` the `/* 0x… */` words after it give, joined as the
/// binary reader writes them. The first word is on the statement's line; from Volta
/// on, an instruction is two words and the second is alone on the next line. Before
/// Volta an instruction is one word, and a word alone on a line is a scheduling
/// control word, which belongs to no instruction. The generation is the one the
/// `.headerflags` name (`EF_CUDA_SM70`), and Volta or later when they name none.
fn sass_notes(source: &str, pieces: &[Piece]) -> Vec<Vec<(String, AttributeValue)>> {
    let comment = |index: usize| match pieces.get(index) {
        Some(Piece::Comment(range)) => Some(range.clone()),
        _ => None,
    };
    let inside = |range: &Range<usize>| {
        source[range.clone()]
            .strip_prefix("/*")
            .and_then(|rest| rest.strip_suffix("*/"))
            .map(str::trim)
    };
    let per_instruction = match source.find("EF_CUDA_SM").map(|at| &source[at + 10..]) {
        Some(rest) => {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            match digits.parse::<u32>() {
                Ok(sm) if sm < 70 => 1,
                _ => 2,
            }
        }
        None => 2,
    };
    let mut notes = vec![Vec::new(); pieces.len()];
    for (index, piece) in pieces.iter().enumerate() {
        let Piece::Statement(statement) = piece else {
            continue;
        };
        let note = &mut notes[index];
        if let Some(before) = index.checked_sub(1).and_then(comment)
            && !source[before.end..statement.start].contains('\n')
            && let Some(hex) = inside(&before)
            && !hex.is_empty()
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && let Ok(address) = i64::from_str_radix(hex, 16)
        {
            note.push(("address".to_string(), AttributeValue::Integer(address)));
        }
        let mut words: Vec<&str> = Vec::new();
        let mut previous_end = statement.end;
        let mut next = index + 1;
        while words.len() < per_instruction
            && let Some(after) = comment(next)
        {
            let Some(word) = inside(&after).filter(|word| {
                word.strip_prefix("0x").is_some_and(|hex| {
                    hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit())
                })
            }) else {
                break;
            };
            let lines = source[previous_end..after.start].matches('\n').count();
            if lines != usize::from(!words.is_empty()) {
                break;
            }
            words.push(word);
            previous_end = after.end;
            next += 1;
        }
        if !words.is_empty() {
            note.push((
                "encoding".to_string(),
                AttributeValue::Text(words.join(" ")),
            ));
        }
    }
    notes
}

/// A YAML document embedded in assembly (AMDGPU's kernel metadata), kept as one
/// `Data { format: yaml }` over its text.
fn yaml_document(reading: &mut Reading<'_, '_>, range: &Range<usize>) -> Result<NodeId, AsmError> {
    let attributes = vec![(
        "format".to_string(),
        AttributeValue::Text("yaml".to_string()),
    )];
    reading.leaf(MachineNode::Data, range, attributes)
}

/// What `llvm-objdump` says about each AMDGPU instruction it prints, by the
/// statement's index in `pieces`: the comment on the statement's line,
/// `// 000000000008: D1FD0000 04010C06`, gives its `address` and its `encoding`, the
/// little-endian dwords written as the binary reader writes them
/// (`0xd1fd0000 0x04010c06`).
fn objdump_notes(source: &str, pieces: &[Piece]) -> Vec<Vec<(String, AttributeValue)>> {
    let mut notes = vec![Vec::new(); pieces.len()];
    for (index, piece) in pieces.iter().enumerate() {
        let (Piece::Statement(statement), Some(Piece::Comment(comment))) =
            (piece, pieces.get(index + 1))
        else {
            continue;
        };
        if source[statement.end..comment.start].contains('\n') {
            continue;
        }
        let Some(text) = source[comment.clone()].strip_prefix("//") else {
            continue;
        };
        let Some((address, rest)) = text.trim().split_once(':') else {
            continue;
        };
        let Ok(address) = i64::from_str_radix(address, 16) else {
            continue;
        };
        let words: Vec<String> = rest
            .split_whitespace()
            .take_while(|word| word.len() == 8 && word.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|word| format!("0x{}", word.to_ascii_lowercase()))
            .collect();
        if words.is_empty() {
            continue;
        }
        notes[index] = vec![
            ("address".to_string(), AttributeValue::Integer(address)),
            (
                "encoding".to_string(),
                AttributeValue::Text(words.join(" ")),
            ),
        ];
    }
    notes
}

/// `source` with the bytes of each comment in `pieces` replaced by spaces, line breaks
/// kept, so every offset still names the same place.
/// `source` scanned with the body of each AMDGPU metadata document blanked: the source,
/// its pieces, and the bodies in order.
///
/// A document opens on the line after a `.amdgpu_metadata` statement, as the scanner
/// reads statements (so one in a comment opens nothing, and one may carry a comment),
/// and closes at the start of the next line the scanner reads as an
/// `.end_amdgpu_metadata` statement, or at the end of the source. The scan stops at
/// each document and starts again on the line after it, so no YAML is read as syntax
/// and each byte is scanned about once.
fn scan_around_metadata(
    source: &str,
    lexicon: &Lexicon,
) -> (String, Vec<Piece>, Vec<Range<usize>>) {
    let mut masked = source.to_string();
    let mut pieces = Vec::new();
    let mut regions: Vec<Range<usize>> = Vec::new();
    let mut after = 0;
    loop {
        let tail: Vec<Piece> = scanner::scan(&masked[after..], lexicon)
            .into_iter()
            .map(|piece| shifted(piece, after))
            .collect();
        let opener = tail.iter().find_map(|piece| match piece {
            Piece::Statement(range) if masked[range.clone()].trim() == ".amdgpu_metadata" => {
                Some(range.end)
            }
            _ => None,
        });
        let Some(opener) = opener else {
            pieces.extend(tail);
            return (masked, pieces, regions);
        };
        let start = masked[opener..]
            .find('\n')
            .map_or(masked.len(), |at| opener + at + 1);
        // What the opener's line holds after it, a comment, is kept.
        pieces.extend(
            tail.into_iter()
                .filter(|piece| piece_range(piece).start < start),
        );
        let mut end = source.len();
        let mut at = start;
        for line in source[start..].split_inclusive('\n') {
            if closes_metadata(line, lexicon) {
                end = at;
                break;
            }
            at += line.len();
        }
        masked = blank_ranges(&masked, std::slice::from_ref(&(start..end)));
        regions.push(start..end);
        after = end;
    }
}

/// Whether the scanner reads `line` as an `.end_amdgpu_metadata` statement, with any
/// comments around it.
fn closes_metadata(line: &str, lexicon: &Lexicon) -> bool {
    let pieces = scanner::scan(line, lexicon);
    let mut statements = pieces.iter().filter_map(|piece| match piece {
        Piece::Statement(range) => Some(line[range.clone()].trim()),
        Piece::Comment(_) => None,
    });
    statements.next() == Some(".end_amdgpu_metadata") && statements.next().is_none()
}

fn piece_range(piece: &Piece) -> &Range<usize> {
    match piece {
        Piece::Comment(range) | Piece::Statement(range) => range,
    }
}

fn shifted(piece: Piece, by: usize) -> Piece {
    match piece {
        Piece::Comment(range) => Piece::Comment(range.start + by..range.end + by),
        Piece::Statement(range) => Piece::Statement(range.start + by..range.end + by),
    }
}

/// `range` of `source` without the whitespace at either end, if anything is left.
fn trimmed(source: &str, range: Range<usize>) -> Option<Range<usize>> {
    let text = &source[range.clone()];
    let start = range.start + (text.len() - text.trim_start().len());
    let end = range.end - (text.len() - text.trim_end().len());
    (start < end).then_some(start..end)
}

/// `source` with the bytes in `ranges` turned to spaces, newlines kept.
fn blank_ranges(source: &str, ranges: &[Range<usize>]) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for range in ranges {
        for byte in &mut bytes[range.clone()] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| source.to_string())
}

fn blank_comments(source: &str, pieces: &[Piece]) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for piece in pieces {
        if let Piece::Comment(range) = piece {
            for byte in &mut bytes[range.clone()] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
    }
    // Whole characters are blanked, each byte of one becoming a space.
    String::from_utf8(bytes).unwrap_or_else(|_| source.to_string())
}

/// Closes an open section: a `Section` from its switch directive to the end of the last
/// statement or comment it governs.
fn close_section(
    reading: &mut Reading<'_, '_>,
    (name, start, members): (String, usize, Vec<NodeId>),
    end: usize,
) -> Result<NodeId, AsmError> {
    let attributes = vec![("name".to_string(), AttributeValue::Text(name))];
    let range: Range<usize> = start..end;
    reading.node(MachineNode::Section, &range, attributes, &members)
}

/// The syntax a GNU `as` statement switches x86 to, if it is `.intel_syntax` (with or
/// without `noprefix`) or `.att_syntax`.
fn syntax_switch(statement: &str) -> Option<AssemblySyntax> {
    match statement
        .split_whitespace()
        .next()?
        .to_ascii_lowercase()
        .as_str()
    {
        ".intel_syntax" => Some(AssemblySyntax::Intel),
        ".att_syntax" => Some(AssemblySyntax::Gnu),
        _ => None,
    }
}
