//! The walk from an XML tree to a layout tree.

use uast_core::{
    AttributeValue, LimitPosition, MathDisplay, MathNode, MathVariant, NodeId, NodeType,
    OperatorClass, OperatorForm, ScriptPosition, TableKind, TokenKind, Tree, TreeError, XmlNode,
};
use uast_xml::XmlDocument;

use super::item::Item;
use crate::MathmlReader;
use crate::OperatorDictionary;
use crate::layout_builder::{Attributes, LayoutBuilder, text};
use crate::mathml_entity::mathml_entity;

/// How deep elements may nest: the XML reader's own bound, kept here so the
/// walk's recursion is bounded whatever the reader allows.
const DEPTH_LIMIT: usize = 256;

/// Converts one XML document into a layout tree over the same source.
pub(super) struct Converter<'d, 'a> {
    document: &'d XmlDocument<'a>,
    out: LayoutBuilder,
    depth: usize,
    /// How many `Error` nodes have been built, so a caller can tell whether
    /// converting something built one (an `Error` cannot hold another).
    errors: usize,
}

impl<'d, 'a> Converter<'d, 'a> {
    pub(super) fn new(document: &'d XmlDocument<'a>) -> Self {
        Self {
            document,
            out: LayoutBuilder::new(),
            depth: 0,
            errors: 0,
        }
    }

    /// An `Error` node, counted.
    fn error(
        &mut self,
        start: usize,
        end: usize,
        message: &str,
        children: &[NodeId],
    ) -> Result<NodeId, TreeError> {
        self.errors += 1;
        self.out.error(start, end, message, children)
    }

    fn tree(&self) -> &'d Tree {
        self.document.tree()
    }

    fn span(&self, id: NodeId) -> (usize, usize) {
        let span = self.tree().node(id).span;
        (span.start as usize, span.end as usize)
    }

    fn kind(&self, id: NodeId) -> Option<XmlNode> {
        self.document.kind(id)
    }

    /// The whole document as a `Formula`: the `math` element's content, with
    /// the prolog, the `math` tags and anything after them as tokens. A root
    /// that is another MathML element is the formula's one item.
    pub(super) fn formula(mut self) -> Result<Tree, TreeError> {
        let length = self.document.source().len();
        let root = self.document.root_element();
        let document = self.tree().body().expect("an XML tree has a document body");
        let mut children = Vec::new();
        let mut display = MathDisplay::Inline;
        for &child in &self.tree().node(document).children.clone() {
            if child != root {
                children.push(self.trivia(child)?);
            } else if self.is_mathml(root, "math") {
                if self.attribute(root, "display").as_deref() == Some("block") {
                    display = MathDisplay::Block;
                }
                let items = self.contents(root)?;
                children.extend(self.wrap(root, items)?);
            } else {
                children.push(self.element(root)?);
            }
        }
        let formula = self.out.node(
            MathNode::Formula,
            0,
            length,
            vec![("display".into(), text(display.name()))],
            &children,
        )?;
        self.out.finish(formula, length, MathmlReader::LANGUAGE)
    }

    /// Whether `element` is the MathML element `local`, in the MathML
    /// namespace or in none.
    fn is_mathml(&self, element: NodeId, local: &str) -> bool {
        self.document
            .is(element, Some(MathmlReader::NAMESPACE), local)
            || self.document.is(element, None, local)
    }

    /// The MathML name of an element, or `None` for one in another namespace.
    fn mathml_name(&self, element: NodeId) -> Option<&'a str> {
        match self.document.namespace(element) {
            None => self.document.local_name(element),
            Some(namespace) if namespace == MathmlReader::NAMESPACE => {
                self.document.local_name(element)
            }
            Some(_) => None,
        }
    }

    /// A node that is not an element (white space, a comment, a declaration,
    /// a tag) as one token over its span.
    fn trivia(&mut self, id: NodeId) -> Result<NodeId, TreeError> {
        let (start, end) = self.span(id);
        let kind = match self.kind(id) {
            Some(XmlNode::Comment) => TokenKind::Comment,
            Some(XmlNode::Text) if self.document.slice(id).trim().is_empty() => {
                TokenKind::Whitespace
            }
            _ if self.tree().node(id).node_type == NodeType::TOKEN => {
                match self
                    .tree()
                    .node(id)
                    .attribute("kind")
                    .and_then(AttributeValue::as_text)
                {
                    Some("whitespace") => TokenKind::Whitespace,
                    Some("comment") => TokenKind::Comment,
                    _ => TokenKind::Other,
                }
            }
            _ => TokenKind::Other,
        };
        self.out.token(kind, start, end)
    }

    /// The tags of an element: its start tag (or empty tag) and its end tag.
    fn tags(&self, element: NodeId) -> (NodeId, Option<NodeId>) {
        let children = &self.tree().node(element).children;
        let first = children[0];
        let last = *children.last().expect("an element has a tag");
        let end = (self.kind(last) == Some(XmlNode::EndTag)).then_some(last);
        (first, end)
    }

    /// Where an element's content begins and ends: between its tags, or at
    /// the end of an empty tag.
    fn inside(&self, element: NodeId) -> (usize, usize) {
        let (open, close) = self.tags(element);
        let start = self.span(open).1;
        let end = close.map_or(start, |close| self.span(close).0);
        (start, end)
    }

    /// The content of an element, converted: child elements as nodes, and
    /// white space and comments between them as tokens. Character data where
    /// only elements belong is an `Error`.
    fn contents(&mut self, element: NodeId) -> Result<Vec<Item>, TreeError> {
        self.contents_of(element, None)
    }

    /// The content of an element, as `contents`, where only the elements named
    /// in `allowed` (when given) are read and any other is an `Error` over it,
    /// so a table holds only rows and a row only cells.
    fn contents_of(
        &mut self,
        element: NodeId,
        allowed: Option<&[&str]>,
    ) -> Result<Vec<Item>, TreeError> {
        let mut items = Vec::new();
        let children = self.tree().node(element).children.clone();
        for child in children {
            if let Some(item) = self.child_of(child, allowed)? {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// One child of an element, converted; `None` for its tags.
    fn child(&mut self, child: NodeId) -> Result<Option<Item>, TreeError> {
        self.child_of(child, None)
    }

    /// One child of an element, converted, where only the elements named in
    /// `allowed` (when given) are read.
    fn child_of(
        &mut self,
        child: NodeId,
        allowed: Option<&[&str]>,
    ) -> Result<Option<Item>, TreeError> {
        let (start, end) = self.span(child);
        let before = self.errors;
        let item = |id, structural, faulty| Item {
            id,
            structural,
            faulty,
            start,
        };
        Ok(Some(match self.kind(child) {
            Some(XmlNode::StartTag | XmlNode::EndTag | XmlNode::EmptyTag) => return Ok(None),
            Some(XmlNode::Element) => {
                let fits = allowed.is_none_or(|allowed| {
                    self.mathml_name(child)
                        .is_some_and(|name| allowed.contains(&name))
                });
                let id = if fits {
                    self.element(child)?
                } else {
                    let message = format!("expected {}", allowed.unwrap_or_default().join(" or "));
                    self.unknown(child, &message)?
                };
                item(id, true, self.errors > before)
            }
            Some(XmlNode::Text | XmlNode::CData) => {
                let message = match self.text_value(child) {
                    Err(entity) => format!("unknown entity &{entity};"),
                    Ok(value) if !value.trim().is_empty() => {
                        "text outside a token element".to_string()
                    }
                    Ok(_) => return Ok(Some(item(self.trivia(child)?, false, false))),
                };
                let error = self.error(start, end, &message, &[])?;
                item(error, true, true)
            }
            _ => item(self.trivia(child)?, false, false),
        }))
    }

    /// A child element kept whole as one token, unread.
    fn opaque(&mut self, child: NodeId) -> Result<Item, TreeError> {
        let (start, end) = self.span(child);
        Ok(Item {
            id: self.out.token(TokenKind::Other, start, end)?,
            structural: false,
            faulty: false,
            start,
        })
    }

    /// A node of `kind` over the whole element: its tags, then its converted
    /// content.
    fn structure(
        &mut self,
        element: NodeId,
        kind: MathNode,
        attributes: Attributes,
        items: Vec<Item>,
    ) -> Result<NodeId, TreeError> {
        let (start, end) = self.span(element);
        let children = self.wrap(element, items)?;
        self.out.node(kind, start, end, attributes, &children)
    }

    /// The element's tags as tokens around `items`.
    fn wrap(&mut self, element: NodeId, items: Vec<Item>) -> Result<Vec<NodeId>, TreeError> {
        let (open, close) = self.tags(element);
        let (open_start, open_end) = self.span(open);
        let mut children = vec![self.out.token(TokenKind::Other, open_start, open_end)?];
        children.extend(items.into_iter().map(|item| item.id));
        if let Some(close) = close {
            let (close_start, close_end) = self.span(close);
            children.push(self.out.token(TokenKind::Other, close_start, close_end)?);
        }
        Ok(children)
    }

    /// An element with the wrong content, as an `Error` over it that keeps
    /// what was read inside.
    fn malformed(
        &mut self,
        element: NodeId,
        message: &str,
        items: Vec<Item>,
    ) -> Result<NodeId, TreeError> {
        let (start, end) = self.span(element);
        let faulty = items.iter().any(|item| item.faulty);
        let mut children = self.wrap(element, items)?;
        if !faulty {
            return self.error(start, end, message, &children);
        }
        // An error inside cannot sit under another, so the `Error` is the
        // start tag's alone and a `Row` keeps what was read.
        let (open_start, open_end) = self.span(self.tags(element).0);
        children[0] = self.error(open_start, open_end, message, &children[..1])?;
        self.out
            .node(MathNode::Row, start, end, Vec::new(), &children)
    }

    /// The content of an element that takes an inferred row (`msqrt`,
    /// `mstyle`, `mtd`, …) as one structural node: the one element inside it,
    /// or a `Row` of them all.
    fn inferred_row(&mut self, element: NodeId, items: Vec<Item>) -> Result<Vec<Item>, TreeError> {
        if items.iter().filter(|item| item.structural).count() == 1 {
            return Ok(items);
        }
        let (start, end) = self.inside(element);
        let faulty = items.iter().any(|item| item.faulty);
        let ids: Vec<NodeId> = items.into_iter().map(|item| item.id).collect();
        let row = self.out.node(MathNode::Row, start, end, Vec::new(), &ids)?;
        Ok(vec![Item {
            id: row,
            structural: true,
            faulty,
            start,
        }])
    }

    /// One element, converted.
    fn element(&mut self, element: NodeId) -> Result<NodeId, TreeError> {
        if self.depth >= DEPTH_LIMIT {
            let (start, end) = self.span(element);
            return self.error(start, end, "elements nest too deeply", &[]);
        }
        self.depth += 1;
        let result = self.element_inner(element);
        self.depth -= 1;
        result
    }

    fn element_inner(&mut self, element: NodeId) -> Result<NodeId, TreeError> {
        let Some(name) = self.mathml_name(element) else {
            return self.unknown(element, "an element outside the MathML namespace");
        };
        match name {
            "mi" | "mn" | "mo" | "mtext" | "ms" | "mglyph" => self.token_element(element, name),
            "mspace" => {
                let (start, end) = self.span(element);
                let width = self
                    .attribute(element, "width")
                    .map_or(0, |width| eighteenths(&width));
                self.out.space(start, end, width)
            }
            "math" | "mrow" | "mpadded" | "mphantom" | "menclose" | "maction" => {
                let items = self.contents(element)?;
                self.structure(element, MathNode::Row, Vec::new(), items)
            }
            "merror" => {
                let items = self.contents(element)?;
                self.malformed(element, "an merror element", items)
            }
            "mstyle" => {
                let items = self.contents(element)?;
                let variant = self.variant(element);
                match variant {
                    Some(variant) => {
                        let items = self.inferred_row(element, items)?;
                        let attributes = vec![("variant".into(), text(variant.name()))];
                        self.structure(element, MathNode::Styled, attributes, items)
                    }
                    None => self.structure(element, MathNode::Row, Vec::new(), items),
                }
            }
            "msqrt" => {
                let items = self.contents(element)?;
                let items = self.inferred_row(element, items)?;
                self.structure(element, MathNode::Radical, Vec::new(), items)
            }
            "mroot" => self.fixed(
                element,
                MathNode::Radical,
                vec![("index".into(), AttributeValue::Integer(1))],
                2,
            ),
            "mfrac" => {
                let thickness = self.attribute(element, "linethickness");
                let attributes = match thickness {
                    Some(thickness) if is_zero_length(&thickness) => {
                        vec![("line".into(), AttributeValue::Flag(false))]
                    }
                    _ => Vec::new(),
                };
                self.fixed(element, MathNode::Fraction, attributes, 2)
            }
            "msub" | "msup" | "msubsup" => {
                let (position, count) = match name {
                    "msub" => (ScriptPosition::Sub, 2),
                    "msup" => (ScriptPosition::Sup, 2),
                    _ => (ScriptPosition::SubSup, 3),
                };
                let attributes = vec![("position".into(), text(position.name()))];
                self.fixed(element, MathNode::Script, attributes, count)
            }
            "munder" | "mover" | "munderover" => {
                // Each attribute names the script it governs, by its place
                // among the element's children.
                let (position, count, accents): (_, _, &[(&str, usize)]) = match name {
                    "munder" => (LimitPosition::Under, 2, &[("accentunder", 1)]),
                    "mover" => (LimitPosition::Over, 2, &[("accent", 1)]),
                    _ => (
                        LimitPosition::UnderOver,
                        3,
                        &[("accentunder", 1), ("accent", 2)],
                    ),
                };
                let scripts = self.document.child_elements(element);
                let accent = accents.iter().any(|&(attribute, index)| {
                    match self.attribute(element, attribute).as_deref().map(str::trim) {
                        Some("true") => true,
                        Some(_) => false,
                        // Unset, the script decides: an accent operator is
                        // one (`<mo>^</mo>` over a letter is a hat).
                        None => scripts
                            .get(index)
                            .is_some_and(|&script| self.is_accent_operator(script)),
                    }
                });
                let attributes = vec![
                    ("position".into(), text(position.name())),
                    ("accent".into(), AttributeValue::Flag(accent)),
                ];
                self.fixed(element, MathNode::UnderOver, attributes, count)
            }
            "mmultiscripts" => self.multiscripts(element),
            "none" | "mprescripts" => {
                // `none` is an empty script; `mprescripts` outside
                // `mmultiscripts` is out of place.
                let items = self.contents(element)?;
                if name == "none" {
                    self.structure(element, MathNode::Row, Vec::new(), items)
                } else {
                    self.malformed(element, "mprescripts outside mmultiscripts", items)
                }
            }
            "mfenced" => self.fenced(element),
            "mtable" => {
                let rows = self.contents_of(element, Some(&["mtr", "mlabeledtr"]))?;
                let attributes = vec![("kind".into(), text(TableKind::Matrix.name()))];
                self.structure(element, MathNode::Table, attributes, rows)
            }
            "mtr" | "mlabeledtr" => {
                let cells = if name == "mlabeledtr" {
                    self.labelled_row(element)?
                } else {
                    self.contents_of(element, Some(&["mtd"]))?
                };
                self.structure(element, MathNode::TableRow, Vec::new(), cells)
            }
            "mtd" => {
                let items = self.contents(element)?;
                self.structure(element, MathNode::TableCell, Vec::new(), items)
            }
            "semantics" => self.semantics(element),
            "annotation" | "annotation-xml" => {
                let (start, end) = self.span(element);
                let token = self.out.token(TokenKind::Other, start, end)?;
                self.error(start, end, "an annotation outside semantics", &[token])
            }
            _ => self.unknown(element, "an element MathML does not define"),
        }
    }

    /// An element this reader does not read, as an `Error` holding one token
    /// over it.
    fn unknown(&mut self, element: NodeId, message: &str) -> Result<NodeId, TreeError> {
        let (start, end) = self.span(element);
        let token = self.out.token(TokenKind::Other, start, end)?;
        self.error(start, end, message, &[token])
    }

    /// An element that takes exactly `count` arguments.
    fn fixed(
        &mut self,
        element: NodeId,
        kind: MathNode,
        attributes: Attributes,
        count: usize,
    ) -> Result<NodeId, TreeError> {
        let items = self.contents(element)?;
        let found = items.iter().filter(|item| item.structural).count();
        if found == count {
            self.structure(element, kind, attributes, items)
        } else {
            let name = self.mathml_name(element).unwrap_or("");
            let message = format!("{name} takes {count} arguments, not {found}");
            self.malformed(element, &message, items)
        }
    }

    /// The children of an `mlabeledtr`: its first cell is the equation's
    /// label, not one of the row's cells, and is kept as a token.
    fn labelled_row(&mut self, element: NodeId) -> Result<Vec<Item>, TreeError> {
        let mut items = Vec::new();
        let mut labelled = false;
        let children = self.tree().node(element).children.clone();
        for child in children {
            if !labelled && self.kind(child) == Some(XmlNode::Element) {
                labelled = true;
                items.push(self.opaque(child)?);
            } else if let Some(item) = self.child_of(child, Some(&["mtd"]))? {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// `mmultiscripts`: a base, pairs of scripts after it, `<mprescripts/>`
    /// and pairs before it.
    fn multiscripts(&mut self, element: NodeId) -> Result<NodeId, TreeError> {
        let mut items = Vec::new();
        let mut scripts = 0;
        let mut prescripts: Option<usize> = None;
        let children = self.tree().node(element).children.clone();
        for child in children {
            if self.kind(child) == Some(XmlNode::Element) && self.is_mathml(child, "mprescripts") {
                items.push(self.opaque(child)?);
                prescripts = Some(scripts);
            } else if let Some(item) = self.child(child)? {
                scripts += usize::from(item.structural);
                items.push(item);
            }
        }
        // `scripts` counts the base and every script.
        let after = prescripts.unwrap_or(scripts);
        let before = scripts - after;
        if after == 0 || !(after - 1).is_multiple_of(2) || !before.is_multiple_of(2) || scripts < 3
        {
            return self.malformed(
                element,
                "mmultiscripts takes a base and pairs of scripts",
                items,
            );
        }
        let attributes = vec![(
            "prescripts".into(),
            AttributeValue::Integer((before / 2) as i64),
        )];
        self.structure(element, MathNode::Prescript, attributes, items)
    }

    /// `mfenced`, which writes its fences and separators as attributes: they
    /// become zero-width `Operator` leaves where they would be drawn.
    fn fenced(&mut self, element: NodeId) -> Result<NodeId, TreeError> {
        let open = self
            .attribute(element, "open")
            .map_or_else(|| "(".to_string(), |value| value.trim().to_string());
        let close = self
            .attribute(element, "close")
            .map_or_else(|| ")".to_string(), |value| value.trim().to_string());
        let separators: Vec<char> = self
            .attribute(element, "separators")
            .unwrap_or_else(|| ",".to_string())
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        let (inside_start, inside_end) = self.inside(element);
        let open_id =
            self.out
                .operator(inside_start, inside_start, &open, OperatorClass::Open, None)?;
        let items = self.contents(element)?;
        let mut row = Vec::new();
        let mut seen = 0;
        for item in items {
            if item.structural {
                if seen > 0 && !separators.is_empty() {
                    let separator = separators[(seen - 1).min(separators.len() - 1)];
                    let at = item.start;
                    row.push(self.out.operator(
                        at,
                        at,
                        &separator.to_string(),
                        OperatorClass::Punctuation,
                        None,
                    )?);
                }
                seen += 1;
            }
            row.push(item.id);
        }
        let row = self
            .out
            .node(MathNode::Row, inside_start, inside_end, Vec::new(), &row)?;
        let close_id =
            self.out
                .operator(inside_end, inside_end, &close, OperatorClass::Close, None)?;
        let items = [open_id, row, close_id].map(|id| Item {
            id,
            structural: true,
            faulty: false,
            start: inside_start,
        });
        self.structure(element, MathNode::Fenced, Vec::new(), items.to_vec())
    }

    /// `semantics`: its first element is the presentation, and the
    /// annotations after it are other encodings of the same formula, kept as
    /// tokens.
    fn semantics(&mut self, element: NodeId) -> Result<NodeId, TreeError> {
        let mut items = Vec::new();
        let mut presented = false;
        let children = self.tree().node(element).children.clone();
        for child in children {
            if self.kind(child) == Some(XmlNode::Element) && presented {
                items.push(self.opaque(child)?);
            } else if let Some(item) = self.child(child)? {
                presented |= item.structural;
                items.push(item);
            }
        }
        self.structure(element, MathNode::Row, Vec::new(), items)
    }

    /// The `mathvariant` an element names, if it names one.
    fn variant(&self, element: NodeId) -> Option<MathVariant> {
        self.attribute(element, "mathvariant")
            .and_then(|name| MathVariant::from_name(name.trim()))
    }

    /// A token element (`mi`, `mn`, `mo`, `mtext`, `ms`) as one leaf over the
    /// whole element, whose `value` is the text it holds with references
    /// resolved and white space collapsed.
    fn token_element(&mut self, element: NodeId, name: &str) -> Result<NodeId, TreeError> {
        let (start, end) = self.span(element);
        let value = match self.characters(element) {
            Ok(value) => value,
            Err(entity) => {
                let message = format!("unknown entity &{entity};");
                return self.error(start, end, &message, &[]);
            }
        };
        let value = collapse(&value);
        match name {
            "mi" => {
                let mut attributes = Vec::new();
                let mut characters = value.chars();
                let (value, folded) = match (characters.next(), characters.next()) {
                    (Some(character), None) => match MathVariant::fold(character) {
                        Some((base, variant)) => (base.to_string(), Some(variant)),
                        None => (value.clone(), None),
                    },
                    _ => (value.clone(), None),
                };
                if let Some(variant) = self.variant(element).or(folded) {
                    attributes.push(("variant".into(), text(variant.name())));
                }
                self.out
                    .leaf(MathNode::Identifier, start, end, &value, attributes)
            }
            "mn" => self
                .out
                .leaf(MathNode::Number, start, end, &value, Vec::new()),
            "mo" => {
                let mut characters = value.chars();
                let single = match (characters.next(), characters.next()) {
                    (Some(character), None) => Some(character),
                    _ => None,
                };
                let fence = self.attribute(element, "fence").as_deref() == Some("true");
                let class = single
                    .and_then(OperatorDictionary::class_of)
                    .or_else(|| single.and_then(invisible_class))
                    .unwrap_or(if fence {
                        OperatorClass::Fence
                    } else {
                        OperatorClass::Ordinary
                    });
                let form = self
                    .attribute(element, "form")
                    .and_then(|form| OperatorForm::from_name(form.trim()));
                self.out.operator(start, end, &value, class, form)
            }
            "mglyph" => {
                let alt = self
                    .attribute(element, "alt")
                    .map(|alt| collapse(&alt))
                    .unwrap_or_default();
                self.out
                    .leaf(MathNode::Identifier, start, end, &alt, Vec::new())
            }
            _ => self
                .out
                .leaf(MathNode::Text, start, end, &value, Vec::new()),
        }
    }

    /// The character data of a token element with every reference resolved,
    /// or the name of the first entity neither XML nor MathML defines. An
    /// `mglyph` inside stands for its `alt` text.
    fn characters(&self, element: NodeId) -> Result<String, String> {
        let mut value = String::new();
        for &child in &self.tree().node(element).children {
            match self.kind(child) {
                Some(XmlNode::CData | XmlNode::Text) => value.push_str(&self.text_value(child)?),
                Some(XmlNode::Element) if self.is_mathml(child, "mglyph") => {
                    value.push_str(&self.attribute(child, "alt").unwrap_or_default());
                }
                _ => {}
            }
        }
        Ok(value)
    }

    /// The decoded value of a `Text` or `CData` node, resolving the MathML
    /// entities the XML reader leaves unknown, or the name of the first entity
    /// neither defines.
    fn text_value(&self, text: NodeId) -> Result<String, String> {
        let node = self.tree().node(text);
        if self.kind(text) != Some(XmlNode::Text)
            || node.attribute("complete") != Some(&AttributeValue::Flag(false))
        {
            return Ok(self.document.value(text).into_owned());
        }
        let mut value = String::new();
        for &piece in &node.children {
            if self.kind(piece) != Some(XmlNode::Reference) {
                value.push_str(self.document.slice(piece));
                continue;
            }
            let known = self
                .tree()
                .node(piece)
                .attribute("value")
                .and_then(AttributeValue::as_text);
            let spelling = self.document.slice(piece);
            let name = spelling.trim_start_matches('&').trim_end_matches(';');
            match known.or_else(|| mathml_entity(name)) {
                Some(text) => value.push_str(text),
                None => return Err(name.to_string()),
            }
        }
        Ok(value)
    }

    /// The value of an attribute (with no namespace) with MathML's entities
    /// resolved; an entity neither XML nor MathML defines stays as written.
    fn attribute(&self, element: NodeId, local: &str) -> Option<String> {
        let attribute = self.document.attribute(element, None, local)?;
        let text = self
            .tree()
            .node(attribute)
            .children
            .iter()
            .copied()
            .find(|&child| self.kind(child) == Some(XmlNode::Text));
        Some(match text {
            Some(text) => self
                .text_value(text)
                .unwrap_or_else(|_| self.document.slice(text).to_string()),
            None => String::new(),
        })
    }

    /// Whether an element is an `mo` holding one accent character, the
    /// operators MathML's dictionary marks as accents when they are scripts.
    fn is_accent_operator(&self, element: NodeId) -> bool {
        if !self.is_mathml(element, "mo") {
            return false;
        }
        let Ok(value) = self.characters(element) else {
            return false;
        };
        let mut characters = value.trim().chars();
        matches!(
            (characters.next(), characters.next()),
            (Some(character), None) if is_accent(character)
        )
    }
}

/// The characters MathML's operator dictionary marks as accents: the spacing
/// diacritics, the over and under bars, arrows, braces and brackets.
fn is_accent(character: char) -> bool {
    matches!(
        character,
        '^' | '~'
            | '`'
            | '¨'
            | '¯'
            | '´'
            | '¸'
            | 'ˆ'
            | 'ˇ'
            | 'ˉ'
            | 'ˊ'
            | 'ˋ'
            | 'ˍ'
            | '˘'
            | '˙'
            | '˚'
            | '˜'
            | '˝'
            | '‾'
            | '_'
            | '←'
            | '→'
            | '↔'
            | '⃗'
            | '⃛'
            | '⃜'
            | '⎴'
            | '⎵'
            | '⏜'
            | '⏝'
            | '⏞'
            | '⏟'
            | '⏠'
            | '⏡'
    )
}

/// The class of an invisible operator, which MathML writes where print leaves
/// a gap: function application and invisible times multiply or apply,
/// the invisible separator separates and the invisible plus adds.
fn invisible_class(character: char) -> Option<OperatorClass> {
    match character {
        '\u{2061}' | '\u{2062}' | '\u{2064}' => Some(OperatorClass::Binary),
        '\u{2063}' => Some(OperatorClass::Punctuation),
        _ => None,
    }
}

/// Token text with leading and trailing white space removed and inner runs
/// collapsed to one space, as MathML renders it.
fn collapse(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a length is zero (`0`, `0px`, `0em`).
fn is_zero_length(length: &str) -> bool {
    let number: String = length
        .trim()
        .chars()
        .take_while(|character| character.is_ascii_digit() || *character == '.')
        .collect();
    !number.is_empty() && number.parse::<f64>().is_ok_and(|value| value == 0.0)
}

/// A MathML length in eighteenths of an em (TeX's math units), the width a
/// `Space` records. Lengths in `ex`, `px` and `pt` are taken at a 16px, 10pt
/// em with a 0.43em ex; a named space is its MathML 3 width.
fn eighteenths(length: &str) -> i64 {
    let length = length.trim();
    let named = match length {
        "veryverythinmathspace" => Some(1),
        "verythinmathspace" => Some(2),
        "thinmathspace" => Some(3),
        "mediummathspace" => Some(4),
        "thickmathspace" => Some(5),
        "verythickmathspace" => Some(6),
        "veryverythickmathspace" => Some(7),
        _ => None,
    };
    if let Some(named) = named {
        return named;
    }
    let split = length
        .find(|character: char| {
            !(character.is_ascii_digit() || matches!(character, '.' | '-' | '+'))
        })
        .unwrap_or(length.len());
    let (number, unit) = length.split_at(split);
    let Ok(number) = number.parse::<f64>() else {
        return 0;
    };
    let ems = match unit.trim() {
        "em" | "" => number,
        "mu" => number / 18.0,
        "ex" => number * 0.43,
        "px" => number / 16.0,
        "pt" => number / 10.0,
        "%" => 0.0,
        _ => 0.0,
    };
    (ems * 18.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::{collapse, eighteenths, is_zero_length};

    #[test]
    fn lengths_in_eighteenths() {
        assert_eq!(eighteenths("1em"), 18);
        assert_eq!(eighteenths("0.1666em"), 3);
        assert_eq!(eighteenths("thickmathspace"), 5);
        assert_eq!(eighteenths("9mu"), 9);
        assert_eq!(eighteenths("wide"), 0);
        assert!(is_zero_length("0"));
        assert!(is_zero_length("0px"));
        assert!(!is_zero_length("thin"));
        assert_eq!(collapse("  a \n b "), "a b");
    }
}
