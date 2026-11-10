use std::collections::HashMap;
use std::fmt;

use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};

use super::compact_value::{CompactValue, SourceMarker};
use super::{CompactKind, CompactNode, CompactTree, DialectId, NodeType, Span};

/// The JSON shape of a [`CompactTree`]: tables, then the nested root.
#[derive(Serialize, Deserialize)]
pub(crate) struct CompactTreeWire {
    v: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attributes: Vec<String>,
    kinds: Vec<Vec<KindPart>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<String>,
    shapes: Vec<Vec<u32>>,
    root: WireNode,
}

/// One cell of a kind row: the type first, then one value per attribute
/// column, `null` where the kind lacks that attribute.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum KindPart {
    Absent(()),
    Value(CompactValue),
    Raw(u16, u8),
}

/// A node in either direction: built from a view to write, or read back.
enum WireNode {
    Out(Box<NodeOut>),
    In(NodeIn),
}

/// What writing needs: the flat view, each position's shape, and where each
/// subtree ends.
struct NodeOut {
    nodes: Vec<CompactNode>,
    shapes: Vec<u32>,
    ends: Vec<usize>,
}

/// A node as read: its integers and its children.
struct NodeIn {
    ints: Vec<i64>,
    children: Vec<NodeIn>,
}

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
        let mut counts: HashMap<(u32, Option<u32>), (usize, usize)> = HashMap::new();
        for (i, node) in tree.nodes.iter().enumerate() {
            counts.entry((node.kind, node.field)).or_insert((0, i)).0 += 1;
        }
        let mut order: Vec<_> = counts.into_iter().collect();
        order.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.1.1.cmp(&b.1.1)));
        let index: HashMap<(u32, Option<u32>), u32> = order
            .iter()
            .enumerate()
            .map(|(i, (shape, _))| (*shape, i as u32))
            .collect();
        let shapes = order
            .iter()
            .map(|((kind, field), _)| match field {
                Some(f) => vec![*kind, *f],
                None => vec![*kind],
            })
            .collect();
        let ends = tree.subtree_ends();
        let node_shapes = tree
            .nodes
            .iter()
            .map(|n| index[&(n.kind, n.field)])
            .collect();
        Self {
            v: CompactTree::VERSION,
            attributes: columns,
            kinds,
            fields: tree.fields,
            shapes,
            root: WireNode::Out(Box::new(NodeOut {
                nodes: tree.nodes,
                shapes: node_shapes,
                ends,
            })),
        }
    }
}

/// A kind as a row: its type, then its value in each column, trailing
/// absences trimmed.
fn kind_row(kind: &CompactKind, columns: &[String]) -> Vec<KindPart> {
    let mut row = vec![match kind.node_type.name() {
        Some(name) => KindPart::Value(CompactValue::Text(name.to_string())),
        None => KindPart::Raw(kind.node_type.dialect.registry_id(), kind.node_type.type_id),
    }];
    for column in columns {
        let cell = if kind.source_text.contains(column) {
            KindPart::Value(CompactValue::Source(SourceMarker {}))
        } else {
            match kind.attribute(column) {
                Some(value) => KindPart::Value(CompactValue::from(value)),
                None => KindPart::Absent(()),
            }
        };
        row.push(cell);
    }
    while matches!(row.last(), Some(KindPart::Absent(()))) {
        row.pop();
    }
    row
}

/// Reads a kind row back against the attribute columns.
fn read_kind(row: Vec<KindPart>, columns: &[String]) -> Result<CompactKind, String> {
    let mut cells = row.into_iter();
    let node_type = match cells.next() {
        Some(KindPart::Value(CompactValue::Text(name))) => {
            NodeType::from_name(&name).ok_or_else(|| format!("unknown node type {name:?}"))?
        }
        Some(KindPart::Raw(dialect, type_id)) => NodeType {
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
            KindPart::Absent(()) => {}
            KindPart::Value(value) => match value.into_attribute() {
                Some(value) => attributes.push((key.clone(), value)),
                None => source_text.push(key.clone()),
            },
            KindPart::Raw(..) => return Err(format!("attribute {key:?} is not a value")),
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
        let mut seen = std::collections::HashSet::new();
        if let Some(repeat) = wire.attributes.iter().find(|k| !seen.insert(*k)) {
            return Err(format!("attribute column {repeat:?} appears twice"));
        }
        let kinds = wire
            .kinds
            .into_iter()
            .map(|row| read_kind(row, &wire.attributes))
            .collect::<Result<Vec<_>, _>>()?;
        let mut shapes = Vec::with_capacity(wire.shapes.len());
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
            shapes.push((kind, field));
        }
        let WireNode::In(root) = wire.root else {
            return Err("a view being written cannot be read".into());
        };
        let nodes = read_nodes(&root, &shapes)?;
        Ok(CompactTree {
            kinds,
            fields: wire.fields,
            nodes,
        })
    }
}

/// An open parent while reading: its position, its remaining children, and
/// the end of the child read last (where the next child's gap starts).
struct Frame<'a> {
    at: usize,
    children: std::slice::Iter<'a, NodeIn>,
    anchor: u64,
    tail: i64,
}

/// Flattens the nested nodes into pre-order, without recursion: a leaf's
/// end is its start plus its length, and a parent's is its last child's end
/// plus its tail, known once its children are read.
fn read_nodes(root: &NodeIn, shapes: &[(u32, Option<u32>)]) -> Result<Vec<CompactNode>, String> {
    let mut nodes: Vec<CompactNode> = Vec::new();
    let mut frames: Vec<Frame<'_>> = Vec::new();
    let mut next: Option<(&NodeIn, u64)> = Some((root, 0));
    loop {
        if let Some((node, anchor)) = next.take() {
            let (shape, gap, last) = match node.ints.as_slice() {
                [shape, last] => (*shape, 0, *last),
                [shape, gap, last] => (*shape, *gap, *last),
                ints => return Err(format!("node {ints:?} is not [shape, gap?, length]")),
            };
            let &(kind, field) = usize::try_from(shape)
                .ok()
                .and_then(|s| shapes.get(s))
                .ok_or_else(|| format!("node names shape {shape}, out of range"))?;
            let start = offset(anchor, gap)?;
            let at = nodes.len();
            let children = u32::try_from(node.children.len())
                .map_err(|_| "a node has too many children".to_string())?;
            let leaf_end = if children == 0 {
                offset(start, last)?
            } else {
                start
            };
            nodes.push(CompactNode {
                kind,
                field,
                span: span(start, leaf_end)?,
                children,
            });
            if children == 0 {
                finish_child(&mut frames, leaf_end);
            } else {
                frames.push(Frame {
                    at,
                    children: node.children.iter(),
                    anchor: start,
                    tail: last,
                });
            }
        }
        let Some(frame) = frames.last_mut() else {
            break;
        };
        if let Some(child) = frame.children.next() {
            next = Some((child, frame.anchor));
            continue;
        }
        let frame = frames.pop().expect("a frame is open");
        let end = offset(frame.anchor, frame.tail)?;
        let start = nodes[frame.at].span.start;
        nodes[frame.at].span = span(start, end)?;
        finish_child(&mut frames, end);
    }
    Ok(nodes)
}

/// Moves the open parent's anchor to the end of the child just read.
fn finish_child(frames: &mut [Frame<'_>], end: u64) {
    if let Some(parent) = frames.last_mut() {
        parent.anchor = end;
    }
}

fn offset(anchor: u64, by: i64) -> Result<u64, String> {
    u64::try_from(i128::from(anchor) + i128::from(by))
        .map_err(|_| format!("offset {by} from {anchor} is out of range"))
}

fn span(start: u64, end: u64) -> Result<Span, String> {
    Span::new(start, end).ok_or_else(|| format!("span {start}..{end} is out of order"))
}

impl Serialize for WireNode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Out(out) if !out.nodes.is_empty() => Written {
                out,
                at: 0,
                anchor: 0,
            }
            .serialize(serializer),
            Self::Out(_) => Err(serde::ser::Error::custom("a compact view has no root")),
            Self::In(_) => Err(serde::ser::Error::custom(
                "a read view is written through CompactTree",
            )),
        }
    }
}

/// The node at position `at`, written with its start relative to `anchor`.
struct Written<'a> {
    out: &'a NodeOut,
    at: usize,
    anchor: u64,
}

impl Serialize for Written<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let node = &self.out.nodes[self.at];
        let gap = signed(node.span.start, self.anchor).map_err(serde::ser::Error::custom)?;
        // A leaf writes its length; a parent writes the bytes between its
        // last child's end and its own, which is usually 0 or 1.
        let last = if node.children == 0 {
            signed(node.span.end, node.span.start)
        } else {
            let mut at = self.at + 1;
            let mut last_end = node.span.start;
            for _ in 0..node.children {
                last_end = self.out.nodes[at].span.end;
                at = self.out.ends[at];
            }
            signed(node.span.end, last_end)
        }
        .map_err(serde::ser::Error::custom)?;
        let parts = 2 + usize::from(gap != 0) + usize::from(node.children > 0);
        let mut seq = serializer.serialize_seq(Some(parts))?;
        seq.serialize_element(&self.out.shapes[self.at])?;
        if gap != 0 {
            seq.serialize_element(&gap)?;
        }
        seq.serialize_element(&last)?;
        if node.children > 0 {
            seq.serialize_element(&Children {
                out: self.out,
                parent: self.at,
            })?;
        }
        seq.end()
    }
}

/// `to - from` as a signed offset.
fn signed(to: u64, from: u64) -> Result<i64, String> {
    i64::try_from(i128::from(to) - i128::from(from))
        .map_err(|_| format!("offset {from}..{to} does not fit"))
}

/// The children of the node at `parent`, each anchored at its predecessor.
struct Children<'a> {
    out: &'a NodeOut,
    parent: usize,
}

impl Serialize for Children<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let parent = &self.out.nodes[self.parent];
        let mut seq = serializer.serialize_seq(Some(parent.children as usize))?;
        let mut at = self.parent + 1;
        let mut anchor = parent.span.start;
        for _ in 0..parent.children {
            seq.serialize_element(&Written {
                out: self.out,
                at,
                anchor,
            })?;
            anchor = self.out.nodes[at].span.end;
            at = self.out.ends[at];
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for WireNode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NodeIn::deserialize(deserializer).map(WireNode::In)
    }
}

impl<'de> Deserialize<'de> for NodeIn {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(NodeVisitor)
    }
}

struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = NodeIn;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a compact node [shape, gap?, length, children?]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<NodeIn, A::Error> {
        let mut ints = Vec::with_capacity(3);
        let mut children = None;
        while let Some(part) = seq.next_element::<Part>()? {
            match part {
                _ if children.is_some() => {
                    return Err(de::Error::custom("children must come last"));
                }
                Part::Int(i) => ints.push(i),
                Part::Children(c) => children = Some(c),
            }
        }
        Ok(NodeIn {
            ints,
            children: children.unwrap_or_default(),
        })
    }
}

/// One element of a node array: an integer or the list of children.
enum Part {
    Int(i64),
    Children(Vec<NodeIn>),
}

impl<'de> Deserialize<'de> for Part {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(PartVisitor)
    }
}

struct PartVisitor;

impl<'de> Visitor<'de> for PartVisitor {
    type Value = Part;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an integer or a list of child nodes")
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Part, E> {
        Ok(Part::Int(v))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Part, E> {
        i64::try_from(v)
            .map(Part::Int)
            .map_err(|_| E::custom(format!("{v} is out of range")))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Part, A::Error> {
        let mut children = Vec::new();
        while let Some(child) = seq.next_element::<NodeIn>()? {
            children.push(child);
        }
        Ok(Part::Children(children))
    }
}
