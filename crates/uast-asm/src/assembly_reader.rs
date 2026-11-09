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
        let pieces = scanner::scan(source, &lexicon);
        // Statements are read from the source with its comments blanked, byte for byte,
        // so a comment a statement spans (one inside a PTX declaration's parentheses)
        // is never read as its syntax, and every span still points into `source`.
        let blanked = blank_comments(source, &pieces);
        let mut builder = TreeBuilder::new();
        let mut reading = Reading {
            source: &blanked,
            isa: self.isa,
            lexicon: &lexicon,
            registers: RegisterFile::of(self.isa),
            builder: &mut builder,
            detached: false,
            depth: 0,
        };

        // Statements before the first section switch belong to the program; each switch
        // opens a section that runs to the next.
        let mut top: Vec<NodeId> = Vec::new();
        let mut section: Option<(String, usize, Vec<NodeId>)> = None;
        let mut first_start = None;
        let mut last_end = 0;
        for piece in pieces {
            let (range, nodes, opens, ends) = match piece {
                Piece::Comment(range) => {
                    let comment = reading.leaf(MachineNode::Comment, &range, Vec::new())?;
                    (range, vec![comment], None, false)
                }
                Piece::Statement(range) => {
                    let statement = reading.statement(range.clone())?;
                    (
                        range,
                        statement.nodes,
                        statement.section,
                        statement.ends_section,
                    )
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

/// `source` with the bytes of each comment in `pieces` replaced by spaces, line breaks
/// kept, so every offset still names the same place.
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
