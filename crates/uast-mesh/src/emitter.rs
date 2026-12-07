//! Builds a mesh tree as a reader walks the file.

use uast_core::{
    AttributeKey, AttributeName, AttributeValue, MeshNode, NodeId, NodeType, Span, TokenKind, Tree,
    TreeBuilder,
};

use crate::frame::Frame;
use crate::lexeme::Lexeme;
use crate::lexeme_kind::LexemeKind;
use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits};

/// The tree under construction, the stack of open nodes, and the geometry
/// read so far.
pub(crate) struct Emitter<'a> {
    pub(crate) source: &'a [u8],
    builder: TreeBuilder,
    frames: Vec<Frame>,
    pub(crate) vertices: Vec<[f64; 3]>,
    pub(crate) faces: Vec<Vec<usize>>,
    limits: MeshLimits,
    items: u64,
    last_start: usize,
}

/// A text attribute.
pub(crate) fn text(key: impl AttributeName, value: impl Into<String>) -> (String, AttributeValue) {
    (
        key.attribute_name().to_owned(),
        AttributeValue::Text(value.into()),
    )
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

/// The number a word spells, if it spells one.
pub(crate) fn number(bytes: &[u8]) -> Option<f64> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

impl<'a> Emitter<'a> {
    pub(crate) fn new(
        source: &'a [u8],
        limits: MeshLimits,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Self {
        Self {
            source,
            builder: TreeBuilder::new(),
            frames: vec![Frame::new(MeshNode::Mesh, attributes)],
            vertices: Vec::new(),
            faces: Vec::new(),
            limits,
            items: 0,
            last_start: 0,
        }
    }

    /// Checks a count a header declares against the limit, before reading it.
    pub(crate) fn declare(&self, count: u64) -> Result<(), MeshError> {
        let total = self.items.saturating_add(count);
        if total > self.limits.max_items {
            return Err(MeshError::TooLarge {
                declared: total,
                limit: self.limits.max_items,
            });
        }
        Ok(())
    }

    /// Counts one item against the limit.
    pub(crate) fn item(&mut self) -> Result<(), MeshError> {
        self.declare(1)?;
        self.items += 1;
        Ok(())
    }

    /// A token over `start..end`, added to the open node.
    pub(crate) fn token(
        &mut self,
        kind: TokenKind,
        start: usize,
        end: usize,
        mut attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, MeshError> {
        attributes.push(text("kind", kind.as_str()));
        self.last_start = start;
        let id = self
            .builder
            .push_leaf(NodeType::TOKEN, span(start, end), attributes)?;
        self.top().add(id, start, end);
        Ok(id)
    }

    /// Where the last token started, for an error about it.
    pub(crate) fn last_start(&self) -> usize {
        self.last_start
    }

    /// A lexeme as a token: a word that spells a number is a number.
    pub(crate) fn lexeme(&mut self, lexeme: Lexeme) -> Result<NodeId, MeshError> {
        self.lexeme_with(lexeme, Vec::new())
    }

    pub(crate) fn lexeme_with(
        &mut self,
        lexeme: Lexeme,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<NodeId, MeshError> {
        let kind = if lexeme.kind == LexemeKind::Word && number(lexeme.bytes(self.source)).is_some()
        {
            TokenKind::Number
        } else {
            lexeme.kind.token_kind()
        };
        self.token(kind, lexeme.start, lexeme.end, attributes)
    }

    /// Every lexeme of `lexemes` as a token of the open node.
    pub(crate) fn lexemes(&mut self, lexemes: &[Lexeme]) -> Result<(), MeshError> {
        for &lexeme in lexemes {
            self.lexeme(lexeme)?;
        }
        Ok(())
    }

    /// A word that must be a number, as a number token; its value.
    pub(crate) fn number(&mut self, lexeme: Lexeme) -> Result<f64, MeshError> {
        self.number_with(lexeme, Vec::new())
    }

    pub(crate) fn number_with(
        &mut self,
        lexeme: Lexeme,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<f64, MeshError> {
        let value = number(lexeme.bytes(self.source)).ok_or(MeshError::Number {
            offset: lexeme.start,
        })?;
        self.token(TokenKind::Number, lexeme.start, lexeme.end, attributes)?;
        Ok(value)
    }

    /// Opens a node; what is added next goes inside it.
    pub(crate) fn open(&mut self, kind: MeshNode, attributes: Vec<(String, AttributeValue)>) {
        self.frames.push(Frame::new(kind, attributes));
    }

    /// The kind of the innermost open node.
    pub(crate) fn open_kind(&self) -> MeshNode {
        self.frames
            .last()
            .map_or(MeshNode::Mesh, |frame| frame.kind)
    }

    /// Adds an attribute to the innermost open node.
    pub(crate) fn attribute(&mut self, attribute: (String, AttributeValue)) {
        self.top().attributes.push(attribute);
    }

    /// Closes the innermost open node and adds it to its parent. A node
    /// spans its first child to its last.
    pub(crate) fn close(&mut self) -> Result<NodeId, MeshError> {
        let frame = self.frames.pop().expect("a node is open");
        let start = frame.start.unwrap_or(frame.end);
        let id = self.builder.push(
            frame.kind.node_type(),
            span(start, frame.end),
            frame.attributes,
            &frame.children,
        )?;
        self.top().add(id, start, frame.end);
        Ok(id)
    }

    /// Closes every open node down to `kind`, leaving it open.
    pub(crate) fn close_to(&mut self, kind: MeshNode) -> Result<(), MeshError> {
        while self.frames.len() > 1 && self.open_kind() != kind {
            self.close()?;
        }
        Ok(())
    }

    fn top(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("the mesh is always open")
    }

    /// A position, for the geometry view.
    pub(crate) fn vertex(&mut self, position: [f64; 3]) {
        self.vertices.push(position);
    }

    /// Closes every node and the mesh, puts it under a root in `format`'s
    /// language, and returns the tree with the geometry it holds.
    pub(crate) fn finish(mut self, format: MeshFormat) -> Result<MeshDocument, MeshError> {
        while self.frames.len() > 1 {
            self.close()?;
        }
        let frame = self.frames.pop().expect("the mesh is open");
        let whole = span(0, self.source.len());
        let mesh = self.builder.push(
            MeshNode::Mesh.node_type(),
            whole,
            frame.attributes,
            &frame.children,
        )?;
        let root = self.builder.push(
            NodeType::ROOT,
            whole,
            vec![text(AttributeKey::Language, format.language().to_string())],
            &[mesh],
        )?;
        let tree: Tree = self.builder.finish(root)?;
        Ok(MeshDocument {
            format,
            tree,
            vertices: self.vertices,
            faces: self.faces,
        })
    }
}
