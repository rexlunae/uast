use super::instruction_view::leaf_text;
use std::collections::{HashMap, HashSet};
use uast_core::{AttributeValue, MachineNode, NodeId, Tree};

/// Directives that place data, so a label just before one names data, not code.
#[rustfmt::skip]
const DATA_DIRECTIVES: &[&str] = &[
    ".byte", ".short", ".hword", ".half", ".word", ".long", ".int", ".quad", ".dword",
    ".xword", ".octa", ".2byte", ".4byte", ".8byte", ".uleb128", ".sleb128", ".ascii",
    ".asciz", ".string", ".zero", ".space", ".skip", ".fill", ".float", ".single",
    ".double", ".incbin", ".comm", ".lcomm", ".dc", ".ds", ".dcb", ".nword",
    // NASM and MASM.
    "db", "dw", "dd", "dq", "dt", "resb", "resw", "resd", "resq", "byte", "word", "dword",
    "qword", "sbyte", "sword", "sdword", "real4", "real8",
];

/// Directives that switch sections, so a label before one names nothing in this run.
const SECTION_DIRECTIVES: &[&str] = &[
    ".section",
    ".text",
    ".data",
    ".bss",
    ".rodata",
    "section",
    "segment",
    ".previous",
];

/// MASM and NASM directives the reader gives a label for the name before them
/// (`f ENDP`, `x EQU 5`), which names no instruction.
const NAMING_DIRECTIVES: &[&str] = &["endp", "ends", "endm", "equ", "textequ", "struct", "macro"];

/// Directives whose arguments name functions (or global symbols, which are functions
/// whenever they label code).
const FUNCTION_DIRECTIVES: [&str; 7] = [
    ".globl", ".global", ".ent", ".func", "global", "public", ".weak",
];

/// Where the labels, addresses and function entries of one `Program` fall among its
/// instructions, which are numbered in tree order as the lifter numbers them.
#[derive(Debug, Default)]
pub(crate) struct ProgramLayout {
    /// The instruction each code label names. A label followed by data, or by a
    /// section switch, before any instruction names none.
    pub(crate) labels: HashMap<String, usize>,
    /// The labels at each instruction, in order.
    pub(crate) names: HashMap<usize, Vec<String>>,
    /// The labels that name functions: `.type name, @function`, `.globl`, `.ent`,
    /// `.thumb_func`, MASM's `name PROC`, and every symbol a disassembler placed.
    pub(crate) functions: HashSet<String>,
    /// The instructions each GNU numeric label (`1:`) names, in order, for `1b` and
    /// `1f`.
    pub(crate) numeric: HashMap<String, Vec<usize>>,
    /// The instruction at each address, in a tree read from bytes.
    pub(crate) addresses: HashMap<u64, usize>,
    /// The executable's entry point, when an enclosing image states one.
    pub(crate) entry: Option<usize>,
}

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::from_type(tree.node(id).node_type)
}

fn text_attribute(tree: &Tree, id: NodeId, key: &str) -> Option<String> {
    match tree.node(id).attribute(key) {
        Some(AttributeValue::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

fn integer_attribute(tree: &Tree, id: NodeId, key: &str) -> Option<u64> {
    match tree.node(id).attribute(key) {
        Some(AttributeValue::Integer(value)) => Some(*value as u64),
        _ => None,
    }
}

impl ProgramLayout {
    pub(crate) fn read(tree: &Tree, source: &[u8], program: NodeId) -> Self {
        let mut layout = Self::default();
        let mut pending: Vec<String> = Vec::new();
        let mut last_label: Option<String> = None;
        let mut thumb_function = false;
        let mut index = 0;
        let mut entry_address = None;
        let mut ancestor = tree.parent_of(program);
        while let Some(id) = ancestor {
            if let Some(address) = integer_attribute(tree, id, "entry") {
                entry_address = Some(address);
                break;
            }
            ancestor = tree.parent_of(id);
        }

        for id in tree.subtree_ids(program).into_iter().skip(1) {
            match kind(tree, id) {
                Some(MachineNode::Label) => {
                    let Some(name) = text_attribute(tree, id, "name") else {
                        continue;
                    };
                    let span = tree.node(id).span;
                    // A disassembler places labels from a symbol table, spanning nothing.
                    if span.start == span.end || std::mem::take(&mut thumb_function) {
                        layout.functions.insert(name.clone());
                    }
                    last_label = Some(name.clone());
                    pending.push(name);
                }
                Some(MachineNode::Instruction) => {
                    for name in pending.drain(..) {
                        if name.bytes().all(|byte| byte.is_ascii_digit()) {
                            layout.numeric.entry(name.clone()).or_default().push(index);
                        }
                        layout.labels.entry(name.clone()).or_insert(index);
                        layout.names.entry(index).or_default().push(name);
                    }
                    if let Some(address) = integer_attribute(tree, id, "address") {
                        layout.addresses.entry(address).or_insert(index);
                    }
                    last_label = None;
                    index += 1;
                }
                Some(MachineNode::Directive) => {
                    let name = text_attribute(tree, id, "name")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let arguments: Vec<String> = tree
                        .node(id)
                        .children
                        .iter()
                        .map(|&child| leaf_text(tree, source, child).trim().to_string())
                        .collect();
                    match name.as_str() {
                        ".type" => {
                            if let [symbol, kind, ..] = arguments.as_slice() {
                                let kind = kind.to_ascii_lowercase();
                                if kind.contains("function") || kind.contains("stt_func") {
                                    layout.functions.insert(symbol.clone());
                                }
                            }
                        }
                        // `.thumb_func f` names its function; bare, it names the next label.
                        ".thumb_func" => match arguments.first() {
                            Some(symbol) => {
                                layout.functions.insert(symbol.clone());
                            }
                            None => thumb_function = true,
                        },
                        "proc" => {
                            if let Some(label) = &last_label {
                                layout.functions.insert(label.clone());
                            }
                        }
                        name if NAMING_DIRECTIVES.contains(&name) => {
                            if last_label.is_some() {
                                pending.pop();
                            }
                        }
                        name if FUNCTION_DIRECTIVES.contains(&name) => {
                            layout.functions.extend(arguments);
                        }
                        name if DATA_DIRECTIVES.contains(&name)
                            || SECTION_DIRECTIVES.contains(&name) =>
                        {
                            pending.clear();
                        }
                        _ => {}
                    }
                }
                Some(MachineNode::Data | MachineNode::Section) => pending.clear(),
                _ => {}
            }
        }
        layout.entry = entry_address.and_then(|address| layout.addresses.get(&address).copied());
        layout
    }

    /// The instruction a label names, for a reference from the instruction at `from`:
    /// the name as written, or else without a `@PLT`-style suffix. A GNU numeric
    /// reference names the nearest definition before (`1b`) or after (`1f`) it.
    pub(crate) fn label(&self, name: &str, from: usize) -> Option<usize> {
        let name = name.trim();
        if let Some(index) = self.labels.get(name) {
            return Some(*index);
        }
        let numeric = name
            .strip_suffix(['b', 'B'])
            .map(|number| (number, true))
            .or_else(|| name.strip_suffix(['f', 'F']).map(|number| (number, false)));
        if let Some((number, backward)) = numeric
            && let Some(definitions) = self.numeric.get(number)
        {
            // A label at the referring instruction is defined before the reference.
            return if backward {
                definitions.iter().rev().find(|&&at| at <= from).copied()
            } else {
                definitions.iter().find(|&&at| at > from).copied()
            };
        }
        name.split_once('@')
            .and_then(|(base, _)| self.labels.get(base).copied())
    }

    /// The name of the function entered at `instruction` (the label that names a
    /// function, or else the first label there) and the other labels there.
    pub(crate) fn function_names(&self, instruction: usize) -> (Option<String>, Vec<String>) {
        let Some(names) = self.names.get(&instruction) else {
            return (None, Vec::new());
        };
        let chosen = names
            .iter()
            .position(|name| self.functions.contains(name))
            .unwrap_or(0);
        let aliases = names
            .iter()
            .enumerate()
            .filter(|&(at, _)| at != chosen)
            .map(|(_, name)| name.clone())
            .collect();
        (names.get(chosen).cloned(), aliases)
    }
}
