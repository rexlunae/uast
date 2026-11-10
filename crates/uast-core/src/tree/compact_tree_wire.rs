use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::compact_kind_cell::CompactKindCell;
use super::compact_source_marker::CompactSourceMarker;
use super::compact_value::CompactValue;
use super::compact_wire_node::CompactWireNode;
use super::{
    CompactFieldId, CompactKind, CompactKindId, CompactNode, CompactTree, DialectId, NodeType, Span,
};

/// The JSON shape of a [`CompactTree`]: a version, the tables, then the
/// nested root (see the format notes on [`CompactTree`]).
#[derive(Serialize, Deserialize)]
pub(crate) struct CompactTreeWire {
    v: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attributes: Vec<String>,
    kinds: Vec<Vec<CompactKindCell>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<String>,
    shapes: Vec<Vec<u32>>,
    root: CompactWireNode,
}

type Shape = (CompactKindId, Option<CompactFieldId>);

impl From<CompactTree> for CompactTreeWire {
    fn from(tree: CompactTree) -> Self {
        // Attribute columns in order of first use.
        let mut columns: Vec<String> = Vec::new();
        for kind in &tree.kinds {
            let keys = kind
                .attributes
                .iter()
                .map(|(k, _)| k)
                .chain(&kind.source_text);
            for key in keys {
                if !columns.contains(key) {
                    columns.push(key.clone());
                }
            }
        }
        let kinds = tree
            .kinds
            .iter()
            .map(|kind| kind_row(kind, &columns))
            .collect();
        // Number (kind, field) pairs most frequent first, ties by first use.
        let mut counts: HashMap<Shape, (usize, usize)> = HashMap::new();
        for (i, node) in tree.nodes.iter().enumerate() {
            counts.entry((node.kind, node.field)).or_insert((0, i)).0 += 1;
        }
        let mut order: Vec<_> = counts.into_iter().collect();
        order.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.1.1.cmp(&b.1.1)));
        let number: HashMap<Shape, u32> = order
            .iter()
            .enumerate()
            .map(|(i, (shape, _))| (*shape, i as u32))
            .collect();
        let shapes = order
            .iter()
            .map(|((kind, field), _)| match field {
                Some(f) => vec![kind.0, f.0],
                None => vec![kind.0],
            })
            .collect();
        let ends = tree.subtree_ends();
        let node_shapes = tree
            .nodes
            .iter()
            .map(|n| number[&(n.kind, n.field)])
            .collect();
        Self {
            v: CompactTree::VERSION,
            attributes: columns,
            kinds,
            fields: tree.fields,
            shapes,
            root: CompactWireNode::Out {
                nodes: tree.nodes,
                shapes: node_shapes,
                ends,
            },
        }
    }
}

/// A kind as a row: its type, then its value in each column, trailing
/// absences trimmed.
fn kind_row(kind: &CompactKind, columns: &[String]) -> Vec<CompactKindCell> {
    let mut row = vec![match kind.node_type.name() {
        Some(name) => CompactKindCell::Value(CompactValue::Text(name.to_string())),
        None => CompactKindCell::Type(kind.node_type.dialect.registry_id(), kind.node_type.type_id),
    }];
    for column in columns {
        let cell = if kind.source_text.contains(column) {
            CompactKindCell::Value(CompactValue::Source(CompactSourceMarker {}))
        } else {
            match kind.attribute(column) {
                Some(value) => CompactKindCell::Value(CompactValue::from(value)),
                None => CompactKindCell::Absent(()),
            }
        };
        row.push(cell);
    }
    while matches!(row.last(), Some(CompactKindCell::Absent(()))) {
        row.pop();
    }
    row
}

/// Reads a kind row back against the attribute columns.
fn read_kind(row: Vec<CompactKindCell>, columns: &[String]) -> Result<CompactKind, String> {
    let mut cells = row.into_iter();
    let node_type = match cells.next() {
        Some(CompactKindCell::Value(CompactValue::Text(name))) => {
            NodeType::from_name(&name).ok_or_else(|| format!("unknown node type {name:?}"))?
        }
        Some(CompactKindCell::Type(dialect, type_id)) => NodeType {
            dialect: DialectId::from_registry_id(dialect),
            type_id,
        },
        _ => return Err("a kind starts with its node type".into()),
    };
    let mut attributes = Vec::new();
    let mut source_text = Vec::new();
    for (i, cell) in cells.enumerate() {
        let key = columns
            .get(i)
            .ok_or_else(|| format!("a kind has more cells than the {} columns", columns.len()))?;
        match cell {
            CompactKindCell::Absent(()) => {}
            CompactKindCell::Value(value) => match value.into_attribute() {
                Some(value) => attributes.push((key.clone(), value)),
                None => source_text.push(key.clone()),
            },
            CompactKindCell::Type(..) => return Err(format!("attribute {key:?} is not a value")),
        }
    }
    attributes.sort_by(|a, b| a.0.cmp(&b.0));
    source_text.sort();
    Ok(CompactKind {
        node_type,
        attributes,
        source_text,
    })
}

impl TryFrom<CompactTreeWire> for CompactTree {
    type Error = String;

    fn try_from(wire: CompactTreeWire) -> Result<Self, String> {
        if wire.v != CompactTree::VERSION {
            return Err(format!(
                "compact view version {} is not supported (expected {})",
                wire.v,
                CompactTree::VERSION
            ));
        }
        let mut seen = HashSet::new();
        if let Some(repeat) = wire.attributes.iter().find(|k| !seen.insert(*k)) {
            return Err(format!("attribute column {repeat:?} appears twice"));
        }
        let kinds = wire
            .kinds
            .into_iter()
            .map(|row| read_kind(row, &wire.attributes))
            .collect::<Result<Vec<_>, _>>()?;
        let mut shapes: Vec<Shape> = Vec::with_capacity(wire.shapes.len());
        for shape in &wire.shapes {
            let (kind, field) = match shape.as_slice() {
                [kind] => (*kind, None),
                [kind, field] => (*kind, Some(*field)),
                _ => return Err(format!("shape {shape:?} is not [kind] or [kind, field]")),
            };
            if kind as usize >= kinds.len() {
                return Err(format!("shape {shape:?} names kind {kind}, out of range"));
            }
            if field.is_some_and(|f| f as usize >= wire.fields.len()) {
                return Err(format!("shape {shape:?} names a field out of range"));
            }
            shapes.push((CompactKindId(kind), field.map(CompactFieldId)));
        }
        let nodes = read_nodes(&wire.root, &shapes)?;
        let tree = CompactTree {
            kinds,
            fields: wire.fields,
            nodes,
        };
        tree.check_references()?;
        Ok(tree)
    }
}

/// Flattens the nested nodes into pre-order, without recursion. A leaf's end
/// is its start plus its length; a parent's is its last child's end plus its
/// tail, known once its children are read. Each open parent is held as
/// (position, children left to read, anchor for the next child, tail).
fn read_nodes(root: &CompactWireNode, shapes: &[Shape]) -> Result<Vec<CompactNode>, String> {
    let mut nodes: Vec<CompactNode> = Vec::new();
    let mut open: Vec<(usize, std::slice::Iter<'_, CompactWireNode>, u64, i64)> = Vec::new();
    let mut next: Option<(&CompactWireNode, u64)> = Some((root, 0));
    loop {
        if let Some((node, anchor)) = next.take() {
            let CompactWireNode::In { ints, children } = node else {
                return Err("a view being written cannot be read".into());
            };
            let (shape, gap, last) = match ints.as_slice() {
                [shape, last] => (*shape, 0, *last),
                [shape, gap, last] => (*shape, *gap, *last),
                ints => return Err(format!("node {ints:?} is not [shape, gap?, length]")),
            };
            let &(kind, field) = usize::try_from(shape)
                .ok()
                .and_then(|s| shapes.get(s))
                .ok_or_else(|| format!("node names shape {shape}, out of range"))?;
            let start = offset(anchor, gap)?;
            let count = u32::try_from(children.len())
                .map_err(|_| "a node has too many children".to_string())?;
            let end = if count == 0 {
                offset(start, last)?
            } else {
                start
            };
            nodes.push(CompactNode {
                kind,
                field,
                span: span(start, end)?,
                children: count,
            });
            if count == 0 {
                if let Some(parent) = open.last_mut() {
                    parent.2 = end;
                }
            } else {
                open.push((nodes.len() - 1, children.iter(), start, last));
            }
        }
        let Some(parent) = open.last_mut() else {
            break;
        };
        if let Some(child) = parent.1.next() {
            next = Some((child, parent.2));
            continue;
        }
        let (at, _, last_end, tail) = open.pop().expect("a parent is open");
        let end = offset(last_end, tail)?;
        nodes[at].span = span(nodes[at].span.start, end)?;
        if let Some(parent) = open.last_mut() {
            parent.2 = end;
        }
    }
    Ok(nodes)
}

fn offset(anchor: u64, by: i64) -> Result<u64, String> {
    u64::try_from(i128::from(anchor) + i128::from(by))
        .map_err(|_| format!("offset {by} from {anchor} is out of range"))
}

fn span(start: u64, end: u64) -> Result<Span, String> {
    Span::new(start, end).ok_or_else(|| format!("span {start}..{end} is out of order"))
}
