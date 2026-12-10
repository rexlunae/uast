use std::collections::HashMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use uast_asm::AssemblyReader;
use uast_core::{
    AssemblySyntax, AttributeKey, AttributeValue, InstructionSet, MachineNode, NodeId, NodeType,
    Span, Tree, TreeBuilder, Uast,
};
use wasmparser::{DataKind, Encoding, FunctionBody, Operator, Parser, Payload};

use crate::MachineCodeError;
use crate::module_survey::ModuleSurvey;

/// A reader for WebAssembly modules: a binary module read into the `machine` dialect
/// (plan step M6).
///
/// ```text
/// Root { language: code:machine }
/// └─ Program { isa: wasm32 | wasm64, syntax: wat }
///    └─ Section { name, custom? } …
///       ├─ Label { name, index }, Directive { name: local }?, Instruction { address } …
///       └─ Data { address? } …
/// ```
///
/// Each section spans its contents and is named as the text format names it (`type`,
/// `import`, `function`, …, `code`, `data`); a custom section is named `custom` and
/// carries its own name as `custom`. In the code section each function body opens with
/// a `Label` naming the function, by the name section's name where there is one and
/// `func<index>` otherwise, its `index` counting imported functions first as calls do;
/// then a `Directive` over its local declarations, if it has any; then one
/// `Instruction` per operator, spanning the operator's bytes, its `address` its
/// offset in the module (WebAssembly code has no addresses of its own; offsets are what
/// traps and DWARF name). An instruction's parts are its text as `wasm-tools print`
/// writes it, read by the assembly reader in [`AssemblySyntax::Wat`], so a module's
/// binary and the text of its function bodies read into the same nodes. Each segment of
/// the data section is a `Data` over its bytes; an active segment's carries the
/// `memory` it fills and, when its offset is a constant, the `address` it is placed at.
///
/// The instruction set is `wasm64` when a memory or table the module defines or imports
/// is 64-bit, and `wasm32` otherwise. A module that does not parse is an error: unlike a
/// raw run of machine code, a module's structure says where everything lies, so there is
/// no next boundary to resume at. A component is not read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WasmReader;

/// A section being read: its attributes, its contents' range, and its nodes so far.
type Open = (Vec<(String, AttributeValue)>, Range<u64>, Vec<NodeId>);

const SECTION_NAMES: [&str; 14] = [
    "custom",
    "type",
    "import",
    "function",
    "table",
    "memory",
    "global",
    "export",
    "start",
    "element",
    "code",
    "data",
    "datacount",
    "tag",
];

pub(crate) fn decoder(error: impl std::fmt::Display) -> MachineCodeError {
    MachineCodeError::Decoder(error.to_string())
}

fn span(range: &Range<u64>, offset: usize) -> Span {
    Span {
        start: offset as u64 + range.start,
        end: offset as u64 + range.end,
    }
}

fn text(value: impl Into<String>) -> AttributeValue {
    AttributeValue::Text(value.into())
}

/// A printed line without its comments: `br_if 0 (;@1;)` is `br_if 0`, and
/// `block ;; label = @1` is `block`.
fn uncommented(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while !rest.is_empty() {
        if rest.starts_with(";;") {
            break;
        }
        if let Some(after) = rest.strip_prefix("(;") {
            rest = after.find(";)").map_or("", |end| &after[end + 2..]);
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl WasmReader {
    /// A reader for WebAssembly modules.
    pub const fn new() -> Self {
        Self
    }

    /// Reads the module `bytes` into a tree.
    pub fn read(&self, bytes: &[u8]) -> Result<Tree, MachineCodeError> {
        let mut builder = TreeBuilder::new();
        let program = self.program_into(&mut builder, bytes, 0)?;
        let whole = span(&(0..bytes.len() as u64), 0);
        let language = vec![(AttributeKey::Language.into(), text("code:machine"))];
        let root = builder.push(NodeType::ROOT, whole, language, &[program])?;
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
        let module = ModuleSurvey::of(bytes)?;
        let isa: InstructionSet = if module.wide { "wasm64" } else { "wasm32" }
            .parse()
            .map_err(decoder)?;
        let mut printed = String::new();
        let lines: HashMap<u64, String> = wasmprinter::Config::new()
            .offsets_and_lines(bytes, &mut printed)
            .map_err(decoder)?
            .filter_map(|(at, line)| at.map(|at| (at, line.trim().to_string())))
            .collect();
        let assembly = AssemblyReader::new(isa, AssemblySyntax::Wat);

        let mut sections = Vec::new();
        let mut open: Option<Open> = None;
        let mut function = module.imported_functions;
        for payload in Parser::new(0).parse_all(bytes) {
            let payload = payload.map_err(decoder)?;
            if let Payload::Version {
                encoding: Encoding::Component,
                ..
            } = payload
            {
                return Err(decoder("a component, not a module"));
            }
            if let Some((id, range)) = payload.as_section() {
                if let Some((attributes, range, members)) = open.take() {
                    sections.push(Self::section(
                        builder, offset, attributes, &range, &members,
                    )?);
                }
                let name = SECTION_NAMES
                    .get(usize::from(id))
                    .copied()
                    .unwrap_or("unknown");
                let mut attributes = vec![("name".to_string(), text(name))];
                if let Payload::CustomSection(custom) = &payload {
                    attributes.push(("custom".to_string(), text(custom.name())));
                }
                open = Some((attributes, range, Vec::new()));
            }
            let Some((_, _, members)) = open.as_mut() else {
                continue;
            };
            match payload {
                Payload::CodeSectionEntry(body) => {
                    members.extend(Self::function(
                        builder, &assembly, &lines, &module, function, &body, offset,
                    )?);
                    function += 1;
                }
                Payload::DataSection(reader) => {
                    for segment in reader {
                        let segment = segment.map_err(decoder)?;
                        let end = segment.range.end;
                        let range = end - segment.data.len() as u64..end;
                        let mut attributes = Vec::new();
                        if let DataKind::Active {
                            memory_index,
                            offset_expr,
                        } = &segment.kind
                        {
                            // With several memories, an offset is only a place together
                            // with the memory it is in.
                            attributes.push((
                                "memory".to_string(),
                                AttributeValue::Integer(i64::from(*memory_index)),
                            ));
                            let mut operators = offset_expr.get_operators_reader();
                            let placed = match operators.read().map_err(decoder)? {
                                Operator::I32Const { value } => Some(i64::from(value as u32)),
                                Operator::I64Const { value } => Some(value),
                                _ => None,
                            };
                            if let Some(address) = placed {
                                attributes.push((
                                    "address".to_string(),
                                    AttributeValue::Integer(address),
                                ));
                            }
                        }
                        members.push(builder.push_leaf(
                            MachineNode::Data.node_type(),
                            span(&range, offset),
                            attributes,
                        )?);
                    }
                }
                _ => {}
            }
        }
        if let Some((attributes, range, members)) = open.take() {
            sections.push(Self::section(
                builder, offset, attributes, &range, &members,
            )?);
        }

        let attributes = vec![
            (AttributeKey::Language.into(), text("code:machine")),
            ("isa".to_string(), text(isa.as_str())),
            ("syntax".to_string(), text(AssemblySyntax::Wat.name())),
        ];
        let whole = span(&(0..bytes.len() as u64), offset);
        Ok(builder.push(
            MachineNode::Program.node_type(),
            whole,
            attributes,
            &sections,
        )?)
    }

    /// Reads the module `bytes` into a tree in the envelope.
    pub fn to_uast(&self, bytes: &[u8]) -> Result<Uast, MachineCodeError> {
        self.read(bytes).map(Uast::Tree)
    }

    fn section(
        builder: &mut TreeBuilder,
        offset: usize,
        attributes: Vec<(String, AttributeValue)>,
        range: &Range<u64>,
        members: &[NodeId],
    ) -> Result<NodeId, MachineCodeError> {
        let kind = MachineNode::Section.node_type();
        Ok(builder.push(kind, span(range, offset), attributes, members)?)
    }

    /// One function body: its label, its locals, and an instruction per operator.
    fn function(
        builder: &mut TreeBuilder,
        assembly: &AssemblyReader,
        lines: &HashMap<u64, String>,
        module: &ModuleSurvey,
        index: u32,
        body: &FunctionBody<'_>,
        offset: usize,
    ) -> Result<Vec<NodeId>, MachineCodeError> {
        let name = module
            .names
            .get(&index)
            .cloned()
            .unwrap_or_else(|| format!("func{index}"));
        let attributes = vec![
            ("name".to_string(), text(name)),
            (
                "index".to_string(),
                AttributeValue::Integer(i64::from(index)),
            ),
        ];
        let mut nodes =
            vec![builder.push_leaf(MachineNode::Label.node_type(), Span::EMPTY, attributes)?];

        let mut operators = body.get_operators_reader().map_err(decoder)?;
        let mut decoded = Vec::new();
        while !operators.eof() {
            let (operator, at) = operators.read_with_offset().map_err(decoder)?;
            decoded.push((matches!(operator, Operator::End), at));
        }
        let end = operators.original_position();
        let start = body.range().start;
        let first = decoded.first().map_or(end, |&(_, at)| at);
        let locals = body.get_locals_reader().map_err(decoder)?;
        if locals.get_count() > 0 {
            // `wasm-tools print` writes the declarations on lines of their own.
            let declared: Vec<&str> = (start + 1..first)
                .filter_map(|at| lines.get(&at).map(String::as_str))
                .collect();
            let attributes = vec![
                ("name".to_string(), text("local")),
                ("text".to_string(), text(uncommented(&declared.join(" ")))),
            ];
            nodes.push(builder.push_leaf(
                MachineNode::Directive.node_type(),
                span(&(start..first), offset),
                attributes,
            )?);
        }
        for (position, &(is_end, at)) in decoded.iter().enumerate() {
            let next = decoded.get(position + 1).map_or(end, |&(_, next)| next);
            let line = lines.get(&at).map(String::as_str).unwrap_or_default();
            // The body's closing `end` is printed as the function's closing parenthesis.
            let printed = if is_end && line == ")" {
                "end".to_string()
            } else {
                uncommented(line)
            };
            let attributes = vec![("address".to_string(), AttributeValue::Integer(at as i64))];
            nodes.push(assembly.instruction_into(
                builder,
                &printed,
                span(&(at..next), offset),
                attributes,
            )?);
        }
        Ok(nodes)
    }
}

#[cfg(test)]
#[path = "wasm_reader_tests.rs"]
mod tests;
