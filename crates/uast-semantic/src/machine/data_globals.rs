use super::LiftedProgram;
use super::data_layout::{DataObject, data_objects, integer};
use super::instruction_view::leaf_text;
use crate::{
    Expression, ExpressionKind, Global, Literal, Signedness, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeSet, HashMap};
use uast_core::{ByteOrder, InstructionSet, MachineNode, NodeId, Span, Tree};

/// Which part of a data object's address an `Address` node stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The address itself (`sym`, `sym+4`, `sym(%rip)`).
    Whole,
    /// Its low `bits`, sign-extended when `signed` (`%lo(sym)`, `:lo12:sym`,
    /// `:lower16:sym`).
    Low { bits: u16, signed: bool },
    /// The address less its low part, in place (`%hi(sym)` as `lui` loads it).
    High { bits: u16, signed: bool },
    /// Bits 16 to 31 (`:upper16:sym`).
    Upper16,
}

/// A reference to a data object from an instruction's operand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SymbolUse {
    /// The global holding the object.
    pub(crate) global: String,
    pub(crate) offset: i64,
    pub(crate) part: Part,
}

/// The data objects of a lifted program as semantic globals, and what each
/// `Address` node that names one refers to.
#[derive(Debug, Default)]
pub(crate) struct DataGlobals {
    pub(crate) globals: Vec<Global>,
    pub(crate) types: Vec<TypeDefinition>,
    pub(crate) symbols: HashMap<NodeId, SymbolUse>,
}

fn unsigned(bits: u16) -> ValueType {
    ValueType::Fixed {
        bits,
        signedness: Signedness::Unsigned,
    }
}

fn expression(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

/// A Rust-and-C-friendly spelling of a label: `.L.str` is `L_str`.
fn spelling(label: &str) -> String {
    let mut name: String = label
        .trim_start_matches('.')
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert_str(0, "data_");
    }
    name
}

/// Whether the translation may name a variable `name` itself: a register, a
/// flag, a temporary (`t3_0`, `a3_0`, `c3`) or a loop.
fn generated(name: &str) -> bool {
    let numbered = |rest: &str, parts: usize| {
        let pieces: Vec<&str> = rest.split('_').collect();
        pieces.len() == parts
            && pieces
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    name.starts_with("flag_")
        || name.strip_prefix('t').is_some_and(|r| numbered(r, 2))
        || name.strip_prefix('a').is_some_and(|r| numbered(r, 2))
        || name.strip_prefix('c').is_some_and(|r| numbered(r, 1))
        || name.strip_prefix("loop_").is_some_and(|r| numbered(r, 1))
}

impl DataGlobals {
    /// The data of `lifted`'s program. `taken` holds the names the translation
    /// already uses (registers, functions), which no global may hide behind.
    pub(crate) fn read(
        tree: &Tree,
        source: &[u8],
        lifted: &LiftedProgram,
        taken: &BTreeSet<String>,
    ) -> Self {
        let order = lifted.byte_order.unwrap_or(ByteOrder::Little);
        let objects = data_objects(tree, source, lifted.program, lifted.isa, order);
        let mut result = Self::default();
        let mut names: HashMap<String, String> = HashMap::new();
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (label, object) in &objects {
            let mut name = spelling(label);
            while taken.contains(&name) || generated(&name) || used.contains(&name) {
                name.push('_');
            }
            used.insert(name.clone());
            names.insert(label.clone(), name.clone());
            let (value_type, value) = result.value(object, order);
            result.globals.push(Global {
                name,
                value_type,
                value,
                span: Span::EMPTY,
                constant: false,
            });
        }
        for id in tree.subtree_ids(lifted.program) {
            let text = match MachineNode::from_type(tree.node(id).node_type) {
                Some(MachineNode::Address) => leaf_text(tree, source, id),
                // AT&T's `$sym`.
                Some(MachineNode::Immediate) => match leaf_text(tree, source, id).strip_prefix('$')
                {
                    Some(rest) => rest.to_string(),
                    None => continue,
                },
                _ => continue,
            };
            if let Some((label, offset, part)) = reference(text.trim(), lifted.isa)
                && let Some(global) = names.get(label)
            {
                result.symbols.insert(
                    id,
                    SymbolUse {
                        global: global.clone(),
                        offset,
                        part,
                    },
                );
            }
        }
        result
    }

    /// The type and initial value of a global holding `object`: one value, or an
    /// array of values as wide as the directives wrote them. A big-endian
    /// program's data is kept as bytes, so its loads read the bytes it wrote
    /// whatever order the host keeps wider values in.
    fn value(&mut self, object: &DataObject, order: ByteOrder) -> (ValueType, Expression) {
        let unit = match order {
            ByteOrder::Little if object.bytes.len().is_multiple_of(usize::from(object.unit)) => {
                object.unit
            }
            _ => 1,
        };
        let element = unsigned(unit * 8);
        let values: Vec<u128> = object
            .bytes
            .chunks(usize::from(unit))
            .map(|chunk| {
                chunk
                    .iter()
                    .rev()
                    .fold(0u128, |value, byte| (value << 8) | u128::from(*byte))
            })
            .collect();
        let literal = |value: u128| {
            expression(ExpressionKind::Literal(Literal::Fixed {
                value: value.to_string(),
                bits: unit * 8,
                signedness: Signedness::Unsigned,
            }))
        };
        if let [value] = values.as_slice() {
            return (element, literal(*value));
        }
        let definition = TypeDefinition::Array {
            element,
            length: values.len() as u64,
        };
        let index = self
            .types
            .iter()
            .position(|t| *t == definition)
            .unwrap_or_else(|| {
                self.types.push(definition);
                self.types.len() - 1
            });
        let value_type = ValueType::Aggregate(TypeId(index as u32));
        let value = if values.iter().all(|v| *v == 0) {
            expression(ExpressionKind::Zero(value_type))
        } else {
            expression(ExpressionKind::Array {
                value_type,
                elements: values
                    .into_iter()
                    .enumerate()
                    .map(|(i, v)| (i as u64, literal(v)))
                    .collect(),
            })
        };
        (value_type, value)
    }
}

/// The label, offset and part an `Address` node's text names: `sym`, `sym+8`,
/// `%lo(sym)`, `%hi(sym+4)`, `:lo12:sym`, `:lower16:sym`, `:upper16:sym`.
fn reference(text: &str, isa: InstructionSet) -> Option<(&str, i64, Part)> {
    let low_bits = if isa == InstructionSet::RISCV32 || isa == InstructionSet::RISCV64 {
        Some(12)
    } else if isa == InstructionSet::MIPS || isa == InstructionSet::MIPS64 {
        Some(16)
    } else {
        None
    };
    let (inner, part) = if let Some(rest) = text.strip_prefix("%lo(") {
        let bits = low_bits?;
        (rest.strip_suffix(')')?, Part::Low { bits, signed: true })
    } else if let Some(rest) = text.strip_prefix("%hi(") {
        let bits = low_bits?;
        (rest.strip_suffix(')')?, Part::High { bits, signed: true })
    } else if let Some(rest) = text.strip_prefix(":lo12:") {
        (
            rest,
            Part::Low {
                bits: 12,
                signed: false,
            },
        )
    } else if let Some(rest) = text.strip_prefix(":lower16:") {
        (
            rest,
            Part::Low {
                bits: 16,
                signed: false,
            },
        )
    } else if let Some(rest) = text.strip_prefix(":upper16:") {
        (rest, Part::Upper16)
    } else if text.starts_with(['%', ':']) {
        return None;
    } else {
        (text, Part::Whole)
    };
    let inner = inner.trim();
    let split = inner
        .char_indices()
        .skip(1)
        .filter(|(_, c)| matches!(c, '+' | '-'))
        .map(|(i, _)| i)
        .last();
    let (label, offset) = match split {
        Some(at) => {
            let offset = integer(inner[at + 1..].trim())?;
            let offset = i64::try_from(offset).ok()?;
            let offset = if &inner[at..=at] == "-" {
                -offset
            } else {
                offset
            };
            (inner[..at].trim(), offset)
        }
        None => (inner, 0),
    };
    Some((label, offset, part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references() {
        let riscv = InstructionSet::RISCV64;
        assert_eq!(
            reference("counter", riscv),
            Some(("counter", 0, Part::Whole))
        );
        assert_eq!(reference("bytes+2", riscv), Some(("bytes", 2, Part::Whole)));
        assert_eq!(
            reference("%hi(table-4)", riscv),
            Some((
                "table",
                -4,
                Part::High {
                    bits: 12,
                    signed: true
                }
            ))
        );
        assert_eq!(reference("%pcrel_lo(.L1)", riscv), None);
        assert_eq!(reference("%lo(x)", InstructionSet::AARCH64), None);
        assert_eq!(spelling(".L.str.1"), "L_str_1");
        assert!(generated("t12_0") && generated("flag_carry") && !generated("table"));
    }
}
