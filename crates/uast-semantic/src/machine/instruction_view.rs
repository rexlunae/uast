use super::{MemoryOperand, Operand, ShiftKind};
use uast_core::{AttributeKey, AttributeValue, MachineNode, MemoryRole, NodeId, Tree};

/// An `Instruction` node read into the parts the lifting tables match on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstructionView {
    /// The mnemonic, in lower case.
    pub(crate) mnemonic: String,
    /// The mnemonic's dotted modifiers (`.ne` in `b.ne`), in lower case.
    pub(crate) modifiers: Vec<String>,
    pub(crate) operands: Vec<Operand>,
}

/// The text of the leaf at `id`: its `text` attribute (a disassembler's parts carry
/// one), or else the source its span covers.
pub(crate) fn leaf_text(tree: &Tree, source: &[u8], id: NodeId) -> String {
    let node = tree.node(id);
    if let Some(AttributeValue::Text(text)) = node.attribute("text") {
        return text.clone();
    }
    let start = (node.span.start as usize).min(source.len());
    let end = (node.span.end as usize).clamp(start, source.len());
    String::from_utf8_lossy(&source[start..end]).into_owned()
}

fn kind(tree: &Tree, id: NodeId) -> Option<MachineNode> {
    MachineNode::from_type(tree.node(id).node_type)
}

fn name(tree: &Tree, source: &[u8], id: NodeId) -> String {
    match tree.node(id).attribute("name") {
        Some(AttributeValue::Text(name)) => name.to_ascii_lowercase(),
        _ => leaf_text(tree, source, id).to_ascii_lowercase(),
    }
}

fn integer(tree: &Tree, id: NodeId) -> Option<i64> {
    match tree.node(id).attribute("value") {
        Some(AttributeValue::Integer(value)) => Some(*value),
        _ => None,
    }
}

fn flag(tree: &Tree, id: NodeId, key: &str) -> bool {
    matches!(
        tree.node(id).attribute(key),
        Some(AttributeValue::Flag(true))
    )
}

fn role(tree: &Tree, id: NodeId) -> Option<MemoryRole> {
    tree.node(id)
        .attribute(AttributeKey::Role)
        .and_then(AttributeValue::as_text)
        .and_then(MemoryRole::from_name)
}

/// The registers a `Register` node names: one, or a range (`r4-r7`) spelled out when
/// both ends end in numbers with one prefix.
fn registers(tree: &Tree, source: &[u8], id: NodeId) -> Vec<String> {
    let first = name(tree, source, id);
    let Some(AttributeValue::Text(last)) = tree.node(id).attribute("through") else {
        return vec![first];
    };
    let last = last.to_ascii_lowercase();
    let split = |name: &str| {
        let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (prefix, number) = name.split_at(name.len() - digits);
        number.parse::<u32>().ok().map(|n| (prefix.to_string(), n))
    };
    match (split(&first), split(&last)) {
        (Some((prefix, low)), Some((other, high))) if prefix == other && low <= high => {
            (low..=high).map(|n| format!("{prefix}{n}")).collect()
        }
        _ => vec![first, last],
    }
}

/// Whether an `Address`'s text is a relocation expression rather than a symbol: GNU's
/// operators (`%hi(sym)`, `%pcrel_lo(.L1)`) and AArch64's (`:lo12:sym`).
fn is_relocation(text: &str) -> bool {
    text.starts_with('%') || text.starts_with(':')
}

/// The access size an x86 operand-size word states, in bytes.
fn size_word(text: &str) -> Option<u16> {
    Some(match text {
        "byte" => 1,
        "word" => 2,
        "dword" => 4,
        "fword" => 6,
        "qword" => 8,
        "tbyte" | "tword" => 10,
        "xmmword" | "oword" => 16,
        "ymmword" => 32,
        "zmmword" => 64,
        _ => return None,
    })
}

impl InstructionView {
    /// Reads the `Instruction` node at `id` of `tree`, whose source is `source`.
    pub(crate) fn read(tree: &Tree, source: &[u8], id: NodeId) -> Self {
        let mut view = Self {
            mnemonic: String::new(),
            modifiers: Vec::new(),
            operands: Vec::new(),
        };
        for &child in &tree.node(id).children {
            match kind(tree, child) {
                Some(MachineNode::Mnemonic) => view.mnemonic = name(tree, source, child),
                Some(MachineNode::Modifier) => view
                    .modifiers
                    .push(leaf_text(tree, source, child).to_ascii_lowercase()),
                Some(MachineNode::Operand) => view.operands.push(operand(tree, source, child)),
                _ => {}
            }
        }
        view
    }
}

fn operand(tree: &Tree, source: &[u8], id: NodeId) -> Operand {
    let children = &tree.node(id).children;
    let kinds: Vec<Option<MachineNode>> = children.iter().map(|&c| kind(tree, c)).collect();
    if let Some(at) = kinds.iter().position(|k| *k == Some(MachineNode::Memory)) {
        let mut memory = memory(tree, source, children[at]);
        for (&child, kind) in children.iter().zip(&kinds) {
            match kind {
                Some(MachineNode::Modifier) => {
                    if let Some(size) = size_word(&leaf_text(tree, source, child).to_lowercase()) {
                        memory.size = Some(size);
                    }
                }
                Some(MachineNode::Register) => memory.segment = Some(name(tree, source, child)),
                _ => {}
            }
        }
        return Operand::Memory(memory);
    }
    // `dword ptr` before a symbol or constant says nothing the lifter needs.
    let (children, kinds): (Vec<NodeId>, Vec<Option<MachineNode>>) = children
        .iter()
        .zip(kinds)
        .filter(|(child, kind)| {
            let child = **child;
            *kind != Some(MachineNode::Modifier)
                || size_word(&leaf_text(tree, source, child).to_lowercase()).is_none()
                    && leaf_text(tree, source, child).to_lowercase() != "ptr"
        })
        .map(|(&child, kind)| (child, kind))
        .unzip();
    match kinds.as_slice() {
        [Some(MachineNode::Register)] => {
            let mut names = registers(tree, source, children[0]);
            if names.len() == 1 {
                Operand::Register(names.remove(0))
            } else {
                Operand::Registers(names)
            }
        }
        [Some(MachineNode::Immediate)] => match integer(tree, children[0]) {
            Some(value) => Operand::Immediate(value),
            // AT&T's `$sym`: the symbol's address.
            None => {
                let text = leaf_text(tree, source, children[0]);
                let symbol = text.strip_prefix('$').is_some_and(|rest| {
                    rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '.')
                });
                if symbol {
                    Operand::Symbol(children[0], text.to_ascii_lowercase())
                } else {
                    Operand::Other
                }
            }
        },
        [Some(MachineNode::Address)] => {
            let text = leaf_text(tree, source, children[0]);
            match text.strip_prefix('*') {
                Some(rest) => Operand::Indirect(rest.trim_start_matches('%').to_lowercase()),
                None if is_relocation(&text) => Operand::Relocation(children[0]),
                None => Operand::Symbol(children[0], text.to_ascii_lowercase()),
            }
        }
        [Some(MachineNode::Modifier)] => {
            ShiftKind::from_text(&leaf_text(tree, source, children[0]))
                .map_or(Operand::Other, |kind| Operand::Shift(kind, None))
        }
        [Some(MachineNode::Modifier), Some(MachineNode::Register)] => {
            match ShiftKind::from_text(&leaf_text(tree, source, children[0])) {
                Some(kind) => Operand::ShiftByRegister(kind, name(tree, source, children[1])),
                None => Operand::Other,
            }
        }
        [Some(MachineNode::Modifier), Some(MachineNode::Immediate)] => {
            match ShiftKind::from_text(&leaf_text(tree, source, children[0])) {
                Some(kind) => Operand::Shift(kind, integer(tree, children[1])),
                None => Operand::Other,
            }
        }
        kinds if !kinds.is_empty() && kinds.iter().all(|k| *k == Some(MachineNode::Register)) => {
            Operand::Registers(
                children
                    .iter()
                    .flat_map(|&child| registers(tree, source, child))
                    .collect(),
            )
        }
        _ => Operand::Other,
    }
}

fn memory(tree: &Tree, source: &[u8], id: NodeId) -> MemoryOperand {
    let mut memory = MemoryOperand {
        scale: 1,
        writeback: flag(tree, id, "writeback"),
        post_index: flag(tree, id, "post_index"),
        ..MemoryOperand::default()
    };
    let mut shift: Option<ShiftKind> = None;
    for &child in &tree.node(id).children {
        let stated = role(tree, child);
        match kind(tree, child) {
            Some(MachineNode::Register) => {
                let register = name(tree, source, child);
                let role = stated.unwrap_or(if memory.base.is_none() {
                    MemoryRole::Base
                } else {
                    MemoryRole::Index
                });
                if role == MemoryRole::Base {
                    memory.base = Some(register);
                } else {
                    memory.index = Some(register);
                    memory.index_negated = flag(tree, child, "negated");
                }
            }
            Some(MachineNode::Immediate) => {
                // A constant the reader could not evaluate (`#offset`) leaves the address
                // unknown, not zero.
                let Some(value) = integer(tree, child) else {
                    memory.unknown = true;
                    continue;
                };
                match stated.unwrap_or(MemoryRole::Displacement) {
                    MemoryRole::Scale => memory.scale = value as u64,
                    MemoryRole::Shift => {
                        memory.index_shift = Some((shift.unwrap_or(ShiftKind::ShiftLeft), value));
                    }
                    _ => memory.displacement = memory.displacement.wrapping_add(value),
                }
            }
            // AT&T marks an indirect jump's operand with `*` (`*(%rax)`, `*.L4(,%rax,8)`),
            // which says nothing more: a jump through memory is always indirect.
            Some(MachineNode::Address) => {
                let text = leaf_text(tree, source, child);
                // A negated term (Arm's `[r1, -r2]`) subtracts, which a symbol cannot.
                if text.starts_with('-') {
                    memory.unknown = true;
                } else if text != "*" {
                    memory.symbol = Some(child);
                    memory.relocation = is_relocation(&text);
                }
            }
            Some(MachineNode::Modifier) => {
                shift = ShiftKind::from_text(&leaf_text(tree, source, child));
                if let Some(kind) = shift {
                    // An extend with no amount (`sxtw`) still applies.
                    memory.index_shift = Some((kind, 0));
                }
            }
            _ => {}
        }
    }
    memory
}
