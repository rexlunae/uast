use uast_core::{
    AttributeKey, AttributeValue, NodeId, NodeType, PickleNode, SourceLanguage, Span, Tree,
    TreeBuilder,
};

use crate::big_int::le_of_decimal;
use crate::planned::Planned;
use crate::{PickleError, Protocol, Vertex, VertexId, latin1_text};

/// The objects a pickle holds, as a graph: each object one vertex, which the
/// objects holding it name as a child, however many there are.
///
/// Both ways into a pickle tree go through it. The reader adds a vertex for
/// each value its opcodes push, and a frontend pickling its own objects adds
/// a vertex for each object it meets (a shared one once). The graph then
/// gives the tree, in which each object is defined where pre-order first
/// meets it and a later meeting is a `Ref` to that definition.
#[derive(Debug, Clone, Default)]
pub struct PickleGraph {
    vertices: Vec<Vertex>,
}

impl PickleGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of vertices.
    pub fn len(&self) -> usize {
        self.vertices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// The vertex `id`.
    pub fn vertex(&self, id: VertexId) -> &Vertex {
        &self.vertices[id.index()]
    }

    /// Adds a vertex.
    pub fn add(
        &mut self,
        kind: PickleNode,
        attributes: Vec<(String, AttributeValue)>,
        children: Vec<VertexId>,
    ) -> VertexId {
        let id = VertexId(self.vertices.len() as u32);
        self.vertices.push(Vertex {
            kind,
            attributes,
            children,
        });
        id
    }

    /// Appends `child` to the children of `parent`.
    pub fn push_child(&mut self, parent: VertexId, child: VertexId) {
        self.vertices[parent.index()].children.push(child);
    }

    /// Sets the attribute `key` of `vertex`, replacing what it was.
    pub fn set_attribute(&mut self, vertex: VertexId, key: &str, value: AttributeValue) {
        let attributes = &mut self.vertices[vertex.index()].attributes;
        match attributes.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => attributes.push((key.to_string(), value)),
        }
    }

    pub fn none(&mut self) -> VertexId {
        self.add(PickleNode::None, Vec::new(), Vec::new())
    }

    pub fn boolean(&mut self, value: bool) -> VertexId {
        self.add(
            PickleNode::Bool,
            vec![("value".into(), AttributeValue::Flag(value))],
            Vec::new(),
        )
    }

    pub fn int(&mut self, value: i64) -> VertexId {
        self.add(
            PickleNode::Int,
            vec![("value".into(), AttributeValue::Integer(value))],
            Vec::new(),
        )
    }

    /// An integer given by its decimal digits, with an optional sign: held
    /// as `value` when it fits 64 bits, as `digits` otherwise. `None` when
    /// `digits` is not an integer.
    pub fn int_digits(&mut self, digits: &str) -> Option<VertexId> {
        let digits = digits.trim();
        if let Ok(value) = digits.parse::<i64>() {
            return Some(self.int(value));
        }
        // Checked, and written in one form: no `+`, no leading zeros.
        le_of_decimal(digits)?;
        let (sign, magnitude) = match digits.as_bytes()[0] {
            b'-' => ("-", &digits[1..]),
            b'+' => ("", &digits[1..]),
            _ => ("", digits),
        };
        let magnitude = magnitude.trim_start_matches('0');
        Some(self.add(
            PickleNode::Int,
            vec![(
                "digits".into(),
                AttributeValue::Text(format!("{sign}{magnitude}")),
            )],
            Vec::new(),
        ))
    }

    pub fn float(&mut self, value: f64) -> VertexId {
        self.add(
            PickleNode::Float,
            vec![(
                "bits".into(),
                AttributeValue::Integer(value.to_bits() as i64),
            )],
            Vec::new(),
        )
    }

    pub fn str(&mut self, value: &str) -> VertexId {
        self.add(
            PickleNode::Str,
            vec![("value".into(), AttributeValue::Text(value.to_string()))],
            Vec::new(),
        )
    }

    pub fn bytes(&mut self, value: &[u8]) -> VertexId {
        self.add(
            PickleNode::Bytes,
            vec![("latin1".into(), AttributeValue::Text(latin1_text(value)))],
            Vec::new(),
        )
    }

    pub fn byte_array(&mut self, value: &[u8]) -> VertexId {
        self.add(
            PickleNode::ByteArray,
            vec![("latin1".into(), AttributeValue::Text(latin1_text(value)))],
            Vec::new(),
        )
    }

    /// A container or other vertex of `kind` holding `children`.
    pub fn holding(&mut self, kind: PickleNode, children: Vec<VertexId>) -> VertexId {
        self.add(kind, Vec::new(), children)
    }

    pub fn global(&mut self, module: &str, name: &str) -> VertexId {
        self.add(
            PickleNode::Global,
            vec![
                ("module".into(), AttributeValue::Text(module.to_string())),
                ("name".into(), AttributeValue::Text(name.to_string())),
            ],
            Vec::new(),
        )
    }

    /// Adds the fill `kind` to `object`, after its earlier fills. An
    /// `Extend` or `Update` right after one of its own kind joins it: two
    /// batches of appends are one list of items. The fill they went in.
    pub fn fill(
        &mut self,
        object: VertexId,
        kind: PickleNode,
        children: Vec<VertexId>,
    ) -> VertexId {
        if matches!(kind, PickleNode::Extend | PickleNode::Update)
            && let Some(&last) = self.vertex(object).children.last()
            && self.vertex(last).kind == kind
        {
            self.vertices[last.index()].children.extend(children);
            return last;
        }
        let fill = self.holding(kind, children);
        self.push_child(object, fill);
        fill
    }

    /// The tree of the pickle whose value is `root`, written in `protocol`.
    pub fn into_tree(self, root: VertexId, protocol: Protocol) -> Result<Tree, PickleError> {
        let mut planned: Vec<Planned> = Vec::new();
        let mut defined: Vec<Option<usize>> = vec![None; self.vertices.len()];
        let value = self.plan(root, &mut planned, &mut defined);
        let body = planned.len();
        planned.push(Planned {
            node_type: PickleNode::Pickle.node_type(),
            attributes: vec![(
                "protocol".into(),
                AttributeValue::Integer(i64::from(protocol.number())),
            )],
            children: vec![value],
            target: None,
        });

        // The builder takes children first, so the arena is in post-order;
        // each planned node's place there is known before any is pushed, and
        // a `Ref` can name a node pushed after it (an ancestor).
        let mut order = Vec::with_capacity(planned.len());
        let mut stack = vec![(body, false)];
        while let Some((at, expanded)) = stack.pop() {
            if expanded {
                order.push(at);
                continue;
            }
            stack.push((at, true));
            for &child in planned[at].children.iter().rev() {
                stack.push((child, false));
            }
        }
        let mut place = vec![0u32; planned.len()];
        for (index, &at) in order.iter().enumerate() {
            place[at] = index as u32;
        }

        let mut builder = TreeBuilder::new();
        for &at in &order {
            let node = &mut planned[at];
            let children: Vec<NodeId> = node
                .children
                .iter()
                .map(|&c| NodeId::new(place[c]))
                .collect();
            let mut attributes = std::mem::take(&mut node.attributes);
            if let Some(target) = node.target {
                attributes.push((
                    "target".into(),
                    AttributeValue::NodeRef(NodeId::new(place[target])),
                ));
            }
            builder.push(node.node_type, Span::EMPTY, attributes, &children)?;
        }
        let body = NodeId::new(place[body]);
        let root = builder.push(
            NodeType::ROOT,
            Span::EMPTY,
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(pickle_language().to_string()),
            )],
            &[body],
        )?;
        Ok(builder.finish(root)?)
    }

    /// Plans the subtree of `vertex`: its definition the first time, a
    /// `Ref` to that after (a copy, for a plain value).
    fn plan(
        &self,
        vertex: VertexId,
        planned: &mut Vec<Planned>,
        defined: &mut Vec<Option<usize>>,
    ) -> usize {
        let v = self.vertex(vertex);
        if !v.is_plain()
            && let Some(definition) = defined[vertex.index()]
        {
            planned.push(Planned {
                node_type: PickleNode::Ref.node_type(),
                attributes: Vec::new(),
                children: Vec::new(),
                target: Some(definition),
            });
            return planned.len() - 1;
        }
        let at = planned.len();
        planned.push(Planned {
            node_type: v.kind.node_type(),
            attributes: v.attributes.clone(),
            children: Vec::new(),
            target: None,
        });
        if !v.is_plain() {
            defined[vertex.index()] = Some(at);
        }
        let mut children = Vec::with_capacity(v.children.len());
        for &child in &v.children {
            // Deep graphs grow the stack instead of overflowing it.
            let planned_child = stacker::maybe_grow(64 * 1024, 1024 * 1024, || {
                self.plan(child, planned, defined)
            });
            children.push(planned_child);
        }
        planned[at].children = children;
        at
    }
}

/// The language a pickle tree's root names.
pub(crate) fn pickle_language() -> SourceLanguage {
    "code:pickle"
        .parse()
        .expect("the registry names the pickle dialect")
}
