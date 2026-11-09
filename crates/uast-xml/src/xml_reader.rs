//! The cursor an XML document is read with.

use std::collections::HashMap;

use uast_core::{AttributeValue, NodeId, NodeType, Span, TokenKind, TreeBuilder, XmlNode};

use crate::XmlError;
use crate::open_element::OpenElement;
use crate::opened::Opened;
use crate::pending_attribute::PendingAttribute;

/// How deep elements may nest before the reader gives up: the bound is on the
/// call stack, not on the language.
pub(crate) const DEPTH_LIMIT: usize = 256;

/// How much text one entity reference may expand to, counting nested
/// references, so a document of nested entities cannot multiply itself.
const EXPANSION_LIMIT: usize = 1 << 20;

/// How deep entity references may nest inside replacement text.
const ENTITY_DEPTH_LIMIT: usize = 16;

/// The namespace the `xml` prefix is bound to without a declaration.
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// The namespace `xmlns` attributes are in.
const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";

/// A cursor over the source and the tree it is building.
pub(crate) struct Reader<'a> {
    pub(crate) source: &'a str,
    pub(crate) offset: usize,
    pub(crate) builder: TreeBuilder,
    /// The general entities the internal subset declares, by name, as
    /// replacement text.
    entities: HashMap<String, String>,
    /// One frame per open element: the prefixes it binds (`""` is the default).
    scopes: Vec<Vec<(String, String)>>,
}

fn is_name_start(character: char) -> bool {
    matches!(character,
        ':' | 'A'..='Z' | '_' | 'a'..='z'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
        | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
        | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
}

fn is_name_char(character: char) -> bool {
    is_name_start(character)
        || matches!(character,
            '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// Whether XML 1.0 allows the character in a document.
fn is_xml_char(character: char) -> bool {
    matches!(character,
        '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// Checks that `name` is a qualified name: a name with no colon, or two
/// non-empty names around one.
fn check_qualified_name(name: &str, offset: usize) -> Result<(), XmlError> {
    let parts: Vec<&str> = name.split(':').collect();
    let valid = parts.len() <= 2
        && parts.iter().all(|part| {
            let mut characters = part.chars();
            characters.next().is_some_and(is_name_start) && characters.all(is_name_char)
        });
    if valid {
        Ok(())
    } else {
        Err(XmlError::Syntax {
            offset,
            expected: "a qualified name: at most one colon, with a name on each side",
        })
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// The character `&#…;` names, given what lies between `&#` and `;`.
fn character_reference(number: &str) -> Option<char> {
    let parsed = match number.strip_prefix('x') {
        Some(hex) if !hex.is_empty() && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
            u32::from_str_radix(hex, 16).ok()
        }
        None if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) => {
            number.parse().ok()
        }
        _ => None,
    };
    parsed
        .and_then(char::from_u32)
        .filter(|character| is_xml_char(*character))
}

/// Line-end normalization (XML 1.0 §2.11): `\r\n` and a lone `\r` become `\n`.
fn normalize_line_ends(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

impl<'a> Reader<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            builder: TreeBuilder::new(),
            entities: HashMap::new(),
            scopes: Vec::new(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.offset..]
    }

    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset).copied()
    }

    fn starts_with(&self, text: &str) -> bool {
        self.rest().starts_with(text)
    }

    fn syntax(&self, expected: &'static str) -> XmlError {
        if self.offset >= self.source.len() {
            XmlError::UnexpectedEnd { expected }
        } else {
            XmlError::Syntax {
                offset: self.offset,
                expected,
            }
        }
    }

    fn span(start: usize, end: usize) -> Span {
        Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
    }

    /// A token over `start..end`.
    fn token(&mut self, kind: TokenKind, start: usize, end: usize) -> Result<NodeId, XmlError> {
        Ok(self.builder.push_leaf(
            NodeType::TOKEN,
            Self::span(start, end),
            vec![(
                "kind".to_string(),
                AttributeValue::Text(kind.as_str().to_string()),
            )],
        )?)
    }

    /// Consumes `text`, which must be next, as a symbol token.
    fn expect(&mut self, text: &'static str) -> Result<NodeId, XmlError> {
        if !self.starts_with(text) {
            return Err(self.syntax(text));
        }
        let start = self.offset;
        self.offset += text.len();
        self.token(TokenKind::Symbol, start, self.offset)
    }

    fn node(
        &mut self,
        kind: XmlNode,
        start: usize,
        attributes: Vec<(String, AttributeValue)>,
        children: &[NodeId],
    ) -> Result<NodeId, XmlError> {
        Ok(self.builder.push(
            kind.node_type(),
            Self::span(start, self.offset),
            attributes,
            children,
        )?)
    }

    /// Whitespace at the cursor as one token, if there is any.
    fn whitespace(&mut self) -> Result<Option<NodeId>, XmlError> {
        let start = self.offset;
        while self.peek().is_some_and(is_space) {
            self.offset += 1;
        }
        if self.offset == start {
            return Ok(None);
        }
        self.token(TokenKind::Whitespace, start, self.offset)
            .map(Some)
    }

    /// A name at the cursor, as its byte range.
    fn name(&mut self) -> Result<(usize, usize), XmlError> {
        let start = self.offset;
        let mut characters = self.rest().char_indices();
        match characters.next() {
            Some((_, character)) if is_name_start(character) => {}
            _ => return Err(self.syntax("a name")),
        }
        let length = characters
            .find(|&(_, character)| !is_name_char(character))
            .map_or(self.rest().len(), |(index, _)| index);
        self.offset += length;
        Ok((start, self.offset))
    }

    /// Checks that `start..end` holds only characters XML allows.
    fn check_chars(&self, start: usize, end: usize) -> Result<(), XmlError> {
        for (index, character) in self.source[start..end].char_indices() {
            if !is_xml_char(character) {
                return Err(XmlError::IllegalCharacter {
                    offset: start + index,
                });
            }
        }
        Ok(())
    }

    /// The whole document: the prolog, the root element, and what follows.
    pub(crate) fn document(&mut self) -> Result<NodeId, XmlError> {
        let mut children = Vec::new();
        if self.starts_with("\u{FEFF}") {
            self.offset += 3;
            children.push(self.token(TokenKind::Other, 0, 3)?);
        }
        if self.starts_with("<?xml")
            && self
                .source
                .as_bytes()
                .get(self.offset + 5)
                .is_some_and(|byte| is_space(*byte) || *byte == b'?')
        {
            children.push(self.declaration()?);
        }
        let mut root = None;
        let mut doctype = false;
        loop {
            if let Some(space) = self.whitespace()? {
                children.push(space);
            }
            if self.offset >= self.source.len() {
                break;
            }
            if self.starts_with("<!--") {
                children.push(self.comment()?);
            } else if self.starts_with("<?") {
                children.push(self.processing_instruction()?);
            } else if self.starts_with("<!DOCTYPE") {
                if doctype || root.is_some() {
                    return Err(self.syntax("one document type declaration, before the root"));
                }
                doctype = true;
                children.push(self.doctype()?);
            } else if self.peek() == Some(b'<') && root.is_none() {
                let element = self.element()?;
                root = Some(element);
                children.push(element);
            } else if root.is_some() {
                return Err(self.syntax(
                    "only comments, processing instructions and whitespace after the root",
                ));
            } else {
                return Err(self.syntax("the root element"));
            }
        }
        if root.is_none() {
            return Err(XmlError::MissingRoot);
        }
        self.node(XmlNode::Document, 0, Vec::new(), &children)
    }

    /// `<?xml version="1.0" …?>`.
    fn declaration(&mut self) -> Result<NodeId, XmlError> {
        let start = self.offset;
        let mut children = vec![self.expect("<?")?];
        let (name_start, name_end) = self.name()?;
        children.push(self.token(TokenKind::Word, name_start, name_end)?);
        // Pseudo-attributes in the order XML 1.0 §2.8 fixes: `version`, then
        // optionally `encoding`, then optionally `standalone`.
        let mut order = ["version", "encoding", "standalone"].into_iter();
        let mut saw_version = false;
        loop {
            let space = self.whitespace()?;
            if self.starts_with("?>") {
                children.extend(space);
                break;
            }
            if space.is_none() {
                return Err(self.syntax("whitespace before a pseudo-attribute"));
            }
            children.extend(space);
            let pending = self.attribute()?;
            let name = &self.source[pending.name.0..pending.name.1];
            if !order.any(|expected| expected == name) || (!saw_version && name != "version") {
                return Err(XmlError::Syntax {
                    offset: pending.start,
                    expected: "`version`, then `encoding`, then `standalone`, each at most once",
                });
            }
            let valid = match name {
                "version" => pending.value == "1.0",
                "encoding" => {
                    let mut characters = pending.value.chars();
                    characters.next().is_some_and(|c| c.is_ascii_alphabetic())
                        && characters
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                }
                _ => matches!(pending.value.as_str(), "yes" | "no"),
            };
            if !valid {
                return Err(XmlError::Syntax {
                    offset: pending.start,
                    expected: match name {
                        "version" => "`version=\"1.0\"` (this reader reads XML 1.0)",
                        "encoding" => "an encoding name",
                        _ => "`standalone` of `yes` or `no`",
                    },
                });
            }
            saw_version = true;
            let id = self.node_at(
                XmlNode::Attribute,
                pending.start,
                pending.end,
                Vec::new(),
                &pending.children,
            )?;
            children.push(id);
        }
        if !saw_version {
            return Err(XmlError::Syntax {
                offset: start,
                expected: "a version in the XML declaration",
            });
        }
        children.push(self.expect("?>")?);
        self.node(XmlNode::Declaration, start, Vec::new(), &children)
    }

    fn node_at(
        &mut self,
        kind: XmlNode,
        start: usize,
        end: usize,
        attributes: Vec<(String, AttributeValue)>,
        children: &[NodeId],
    ) -> Result<NodeId, XmlError> {
        Ok(self.builder.push(
            kind.node_type(),
            Self::span(start, end),
            attributes,
            children,
        )?)
    }

    /// `<!-- … -->`, one comment token.
    fn comment(&mut self) -> Result<NodeId, XmlError> {
        let start = self.offset;
        let body = start + 4;
        let close = self.source[body..]
            .find("--")
            .ok_or(XmlError::UnexpectedEnd { expected: "-->" })?;
        if !self.source[body + close..].starts_with("-->") {
            return Err(XmlError::Syntax {
                offset: body + close,
                expected: "no `--` inside a comment",
            });
        }
        self.offset = body + close + 3;
        self.check_chars(start, self.offset)?;
        let token = self.token(TokenKind::Comment, start, self.offset)?;
        self.node(XmlNode::Comment, start, Vec::new(), &[token])
    }

    /// `<?target data?>`.
    fn processing_instruction(&mut self) -> Result<NodeId, XmlError> {
        let start = self.offset;
        let mut children = vec![self.expect("<?")?];
        let (name_start, name_end) = self.name()?;
        if self.source[name_start..name_end].eq_ignore_ascii_case("xml") {
            return Err(XmlError::Syntax {
                offset: name_start,
                expected: "a processing-instruction target other than `xml`",
            });
        }
        children.push(self.token(TokenKind::Word, name_start, name_end)?);
        let space = self.whitespace()?;
        let close = self
            .rest()
            .find("?>")
            .ok_or(XmlError::UnexpectedEnd { expected: "?>" })?;
        if close > 0 && space.is_none() {
            return Err(self.syntax("whitespace after the target"));
        }
        children.extend(space);
        if close > 0 {
            let data_start = self.offset;
            self.offset += close;
            self.check_chars(data_start, self.offset)?;
            children.push(self.token(TokenKind::Other, data_start, self.offset)?);
        }
        children.push(self.expect("?>")?);
        self.node(XmlNode::ProcessingInstruction, start, Vec::new(), &children)
    }

    /// `<!DOCTYPE …>`, kept whole; the internal subset's general entities are
    /// collected for reference resolution.
    fn doctype(&mut self) -> Result<NodeId, XmlError> {
        let start = self.offset;
        let bytes = self.source.as_bytes();
        let mut cursor = start + "<!DOCTYPE".len();
        let mut subset: Option<usize> = None;
        let mut quote: Option<u8> = None;
        loop {
            let Some(&byte) = bytes.get(cursor) else {
                return Err(XmlError::UnexpectedEnd { expected: ">" });
            };
            match quote {
                Some(open) if byte == open => quote = None,
                Some(_) => {}
                None => match byte {
                    b'"' | b'\'' => quote = Some(byte),
                    b'[' if subset.is_none() => {
                        let end = self.internal_subset(cursor + 1)?;
                        subset = Some(end);
                        cursor = end;
                    }
                    b'>' => break,
                    _ => {}
                },
            }
            cursor += 1;
        }
        self.offset = cursor + 1;
        self.check_chars(start, self.offset)?;
        let token = self.token(TokenKind::Other, start, self.offset)?;
        self.node(XmlNode::Doctype, start, Vec::new(), &[token])
    }

    /// Scans an internal subset from `from`, recording `<!ENTITY name "text">`
    /// declarations, and returns the offset of its closing `]`.
    fn internal_subset(&mut self, from: usize) -> Result<usize, XmlError> {
        let source = self.source;
        let mut cursor = from;
        loop {
            let rest = &source[cursor..];
            if rest.is_empty() {
                return Err(XmlError::UnexpectedEnd { expected: "]" });
            }
            if rest.starts_with(']') {
                return Ok(cursor);
            }
            if rest.starts_with("<!--") {
                let close = rest
                    .find("-->")
                    .ok_or(XmlError::UnexpectedEnd { expected: "-->" })?;
                cursor += close + 3;
            } else if rest.starts_with("<!ENTITY") {
                cursor = self.entity_declaration(cursor)?;
            } else if rest.starts_with('"') || rest.starts_with('\'') {
                let quote = &rest[..1];
                let close = rest[1..].find(quote).ok_or(XmlError::UnexpectedEnd {
                    expected: "a closing quote",
                })?;
                cursor += close + 2;
            } else {
                cursor += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
    }

    /// One `<!ENTITY …>` at `at`; returns the offset after it. Only internal
    /// general entities are recorded: a parameter entity serves the DTD, and
    /// an external one names a file this reader does not open.
    fn entity_declaration(&mut self, at: usize) -> Result<usize, XmlError> {
        let source = self.source;
        let mut cursor = at + "<!ENTITY".len();
        let skip_space = |cursor: &mut usize| {
            while source
                .as_bytes()
                .get(*cursor)
                .is_some_and(|byte| is_space(*byte))
            {
                *cursor += 1;
            }
        };
        skip_space(&mut cursor);
        let parameter = source[cursor..].starts_with('%');
        if parameter {
            cursor += 1;
            skip_space(&mut cursor);
        }
        let name_start = cursor;
        while source[cursor..].chars().next().is_some_and(is_name_char) {
            cursor += source[cursor..].chars().next().map_or(1, char::len_utf8);
        }
        let name = source[name_start..cursor].to_string();
        skip_space(&mut cursor);
        let value_offset = cursor + 1;
        let value = match source.as_bytes().get(cursor) {
            Some(&quote @ (b'"' | b'\'')) => {
                let close =
                    source[cursor + 1..]
                        .find(quote as char)
                        .ok_or(XmlError::UnexpectedEnd {
                            expected: "a closing quote",
                        })?;
                let value = source[cursor + 1..cursor + 1 + close].to_string();
                cursor += close + 2;
                Some(value)
            }
            _ => None,
        };
        // The declaration ends at the first `>` outside quotes: an external
        // entity's system and public identifiers are quoted and may hold `>`.
        let mut quote: Option<u8> = None;
        loop {
            match (source.as_bytes().get(cursor), quote) {
                (None, _) => return Err(XmlError::UnexpectedEnd { expected: ">" }),
                (Some(&byte), Some(open)) if byte == open => quote = None,
                (Some(&byte @ (b'"' | b'\'')), None) => quote = Some(byte),
                (Some(b'>'), None) => break,
                _ => {}
            }
            cursor += 1;
        }
        if let (false, Some(value)) = (parameter, value) {
            let replacement = self.replacement_text(&value, value_offset)?;
            // The first declaration of an entity binds it (XML 1.0 §4.2).
            self.entities.entry(name).or_insert(replacement);
        }
        Ok(cursor + 1)
    }

    /// An entity's replacement text from its literal value (XML 1.0 §4.5):
    /// line ends normalized and character references expanded, while
    /// references to general entities stay as written, to be expanded where
    /// the entity is used.
    fn replacement_text(&self, literal: &str, offset: usize) -> Result<String, XmlError> {
        let literal = normalize_line_ends(literal);
        let mut result = String::new();
        let mut rest = literal.as_str();
        while let Some(at) = rest.find("&#") {
            result.push_str(&rest[..at]);
            let after = &rest[at + 2..];
            let close = after
                .find(';')
                .ok_or(XmlError::InvalidCharacterReference { offset })?;
            result.push(
                character_reference(&after[..close])
                    .ok_or(XmlError::InvalidCharacterReference { offset })?,
            );
            rest = &after[close + 1..];
        }
        result.push_str(rest);
        Ok(result)
    }

    /// One element and everything in it.
    ///
    /// Open elements are kept on an explicit stack rather than the call
    /// stack, so the depth bound is a choice and not a stack size.
    fn element(&mut self) -> Result<NodeId, XmlError> {
        let mut stack = match self.open_tag()? {
            Opened::Empty(id) => return Ok(id),
            Opened::Open(open) => vec![open],
        };
        loop {
            if self.starts_with("</") {
                let open = stack.pop().expect("an open element");
                let end_start = self.offset;
                let mut end_tag = vec![self.expect("</")?];
                let (end_name_start, end_name_end) = self.name()?;
                if self.source[end_name_start..end_name_end]
                    != self.source[open.name.0..open.name.1]
                {
                    return Err(XmlError::MismatchedTag {
                        offset: end_name_start,
                    });
                }
                end_tag.push(self.token(TokenKind::Word, end_name_start, end_name_end)?);
                end_tag.extend(self.whitespace()?);
                end_tag.push(self.expect(">")?);
                let mut children = open.children;
                children.push(self.node(XmlNode::EndTag, end_start, Vec::new(), &end_tag)?);
                self.scopes.pop();
                let id = self.node(XmlNode::Element, open.start, open.attributes, &children)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(id),
                    None => return Ok(id),
                }
                continue;
            }
            let child = match self.peek() {
                None => {
                    return Err(XmlError::UnexpectedEnd {
                        expected: "an end tag",
                    });
                }
                Some(b'<') if self.starts_with("<!--") => self.comment()?,
                Some(b'<') if self.starts_with("<![CDATA[") => self.cdata()?,
                Some(b'<') if self.starts_with("<?") => self.processing_instruction()?,
                Some(b'<') => {
                    if stack.len() >= DEPTH_LIMIT {
                        return Err(XmlError::DepthLimit { depth: DEPTH_LIMIT });
                    }
                    match self.open_tag()? {
                        Opened::Empty(id) => id,
                        Opened::Open(open) => {
                            stack.push(open);
                            continue;
                        }
                    }
                }
                Some(_) => self.text()?,
            };
            stack
                .last_mut()
                .expect("an open element")
                .children
                .push(child);
        }
    }

    /// A start tag or an empty-element tag, with the namespace scope it opens.
    fn open_tag(&mut self) -> Result<Opened, XmlError> {
        let start = self.offset;
        let mut tag = vec![self.expect("<")?];
        let (name_start, name_end) = self.name()?;
        tag.push(self.token(TokenKind::Word, name_start, name_end)?);

        let mut pending: Vec<PendingAttribute> = Vec::new();
        let mut placement: Vec<Option<NodeId>> = Vec::new();
        let empty = loop {
            let space = self.whitespace()?;
            if self.starts_with("/>") {
                placement.extend(space.map(Some));
                break true;
            }
            if self.starts_with(">") {
                placement.extend(space.map(Some));
                break false;
            }
            if space.is_none() {
                return Err(self.syntax("whitespace, `>` or `/>`"));
            }
            placement.push(space);
            let attribute = self.attribute()?;
            let name = &self.source[attribute.name.0..attribute.name.1];
            if pending
                .iter()
                .any(|other| &self.source[other.name.0..other.name.1] == name)
            {
                return Err(XmlError::DuplicateAttribute {
                    offset: attribute.start,
                });
            }
            pending.push(attribute);
            placement.push(None);
        };

        // Element and attribute names are qualified names: one name, or a
        // prefix and a local name around one colon (Namespaces in XML §3).
        check_qualified_name(&self.source[name_start..name_end], name_start)?;
        for attribute in &pending {
            check_qualified_name(
                &self.source[attribute.name.0..attribute.name.1],
                attribute.name.0,
            )?;
        }

        // Namespace declarations in this tag apply to the tag itself.
        let mut frame = Vec::new();
        for attribute in &pending {
            let name = &self.source[attribute.name.0..attribute.name.1];
            let prefix = if name == "xmlns" {
                Some("")
            } else {
                name.strip_prefix("xmlns:")
            };
            if let Some(prefix) = prefix {
                let value = attribute.value.clone();
                // `xml` is bound to its namespace and nothing else is; `xmlns`
                // and its namespace are never declared (Namespaces in XML §3).
                let reserved = match prefix {
                    "xml" => value != XML_NAMESPACE,
                    "xmlns" => true,
                    _ => value == XML_NAMESPACE || value == XMLNS_NAMESPACE,
                };
                if reserved {
                    return Err(XmlError::ReservedNamespace {
                        offset: attribute.start,
                    });
                }
                frame.push((prefix.to_string(), value));
            }
        }
        self.scopes.push(frame);

        let mut seen_expanded: Vec<(Option<String>, &str)> = Vec::new();
        let mut attribute_ids = Vec::new();
        for attribute in &pending {
            let name = &self.source[attribute.name.0..attribute.name.1];
            let namespace = if name == "xmlns" || name.starts_with("xmlns:") {
                Some(XMLNS_NAMESPACE.to_string())
            } else {
                match name.split_once(':') {
                    Some((prefix, _)) => Some(self.resolve(prefix, attribute.name.0)?),
                    None => None,
                }
            };
            let local = name.split_once(':').map_or(name, |(_, local)| local);
            if seen_expanded.contains(&(namespace.clone(), local)) {
                return Err(XmlError::DuplicateAttribute {
                    offset: attribute.start,
                });
            }
            seen_expanded.push((namespace.clone(), local));
            let attributes = namespace
                .map(|namespace| vec![("namespace".to_string(), AttributeValue::Text(namespace))])
                .unwrap_or_default();
            attribute_ids.push(self.node_at(
                XmlNode::Attribute,
                attribute.start,
                attribute.end,
                attributes,
                &attribute.children,
            )?);
        }
        let mut attribute_ids = attribute_ids.into_iter();
        tag.extend(
            placement
                .into_iter()
                .filter_map(|slot| slot.or_else(|| attribute_ids.next())),
        );

        let qualified = &self.source[name_start..name_end];
        let element_namespace = match qualified.split_once(':') {
            Some((prefix, _)) => Some(self.resolve(prefix, name_start)?),
            None => self.default_namespace(),
        };
        let element_attributes: Vec<(String, AttributeValue)> = element_namespace
            .map(|namespace| vec![("namespace".to_string(), AttributeValue::Text(namespace))])
            .unwrap_or_default();

        if empty {
            tag.push(self.expect("/>")?);
            let tag_id = self.node(XmlNode::EmptyTag, start, Vec::new(), &tag)?;
            self.scopes.pop();
            let id = self.node(XmlNode::Element, start, element_attributes, &[tag_id])?;
            return Ok(Opened::Empty(id));
        }
        tag.push(self.expect(">")?);
        let start_tag = self.node(XmlNode::StartTag, start, Vec::new(), &tag)?;
        Ok(Opened::Open(OpenElement {
            start,
            name: (name_start, name_end),
            attributes: element_attributes,
            children: vec![start_tag],
        }))
    }

    /// The namespace a prefix is bound to in the current scope.
    fn resolve(&self, prefix: &str, offset: usize) -> Result<String, XmlError> {
        if prefix == "xml" {
            return Ok(XML_NAMESPACE.to_string());
        }
        self.scopes
            .iter()
            .rev()
            .flat_map(|frame| frame.iter().rev())
            .find(|(bound, _)| bound == prefix)
            .map(|(_, namespace)| namespace.clone())
            .filter(|namespace| !namespace.is_empty())
            .ok_or(XmlError::UndeclaredPrefix { offset })
    }

    /// The default namespace in scope; `xmlns=""` undeclares it.
    fn default_namespace(&self) -> Option<String> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|frame| frame.iter().rev())
            .find(|(bound, _)| bound.is_empty())
            .map(|(_, namespace)| namespace.clone())
            .filter(|namespace| !namespace.is_empty())
    }

    /// `name="value"` or `name='value'`, read into tokens and a `Text` child.
    fn attribute(&mut self) -> Result<PendingAttribute, XmlError> {
        let start = self.offset;
        let name = self.name()?;
        let mut children = vec![self.token(TokenKind::Word, name.0, name.1)?];
        children.extend(self.whitespace()?);
        children.push(self.expect("=")?);
        children.extend(self.whitespace()?);
        let quote = match self.peek() {
            Some(quote @ (b'"' | b'\'')) => quote,
            _ => return Err(self.syntax("a quoted attribute value")),
        };
        let quote_start = self.offset;
        self.offset += 1;
        children.push(self.token(TokenKind::Symbol, quote_start, self.offset)?);
        let mut value = String::new();
        if let Some((text, decoded)) = self.character_data(Some(quote))? {
            children.push(text);
            value = decoded;
        }
        if self.peek() != Some(quote) {
            return Err(self.syntax("a closing quote"));
        }
        let close = self.offset;
        self.offset += 1;
        children.push(self.token(TokenKind::Symbol, close, self.offset)?);
        Ok(PendingAttribute {
            start,
            end: self.offset,
            name,
            value,
            children,
        })
    }

    /// Character content up to the next markup.
    fn text(&mut self) -> Result<NodeId, XmlError> {
        self.character_data(None)?
            .map(|(id, _)| id)
            .ok_or_else(|| self.syntax("character data"))
    }

    /// A run of character data with its references, ending before `<` in
    /// content or before the closing quote in an attribute value. Returns
    /// `None` for an empty run.
    fn character_data(&mut self, quote: Option<u8>) -> Result<Option<(NodeId, String)>, XmlError> {
        let start = self.offset;
        let mut children = Vec::new();
        let mut value = String::new();
        let mut complete = true;
        let mut literal_start = self.offset;
        loop {
            let byte = self.peek();
            let stop = match (byte, quote) {
                (None, _) => true,
                (Some(b'<'), None) => true,
                (Some(b'<'), Some(_)) => {
                    return Err(self.syntax("no `<` inside an attribute value"));
                }
                (Some(byte), Some(quote)) => byte == quote,
                (Some(b'&'), None) => false,
                _ => false,
            };
            if stop || byte == Some(b'&') {
                if self.offset > literal_start {
                    self.literal(literal_start, quote.is_some(), &mut value, &mut children)?;
                }
                if stop {
                    break;
                }
                let (reference, decoded) = self.reference(quote.is_some())?;
                children.push(reference);
                match decoded {
                    Some(decoded) => value.push_str(&decoded),
                    None => complete = false,
                }
                literal_start = self.offset;
                continue;
            }
            self.offset += self.rest().chars().next().map_or(1, char::len_utf8);
        }
        if children.is_empty() {
            return Ok(None);
        }
        let mut attributes = Vec::new();
        if value != self.source[start..self.offset] {
            attributes.push(("value".to_string(), AttributeValue::Text(value.clone())));
        }
        if !complete {
            attributes.push(("complete".to_string(), AttributeValue::Flag(false)));
        }
        let id = self.node(XmlNode::Text, start, attributes, &children)?;
        Ok(Some((id, value)))
    }

    /// The literal text `start..offset` of a run: one token, and its
    /// contribution to the decoded value.
    fn literal(
        &mut self,
        start: usize,
        in_attribute: bool,
        value: &mut String,
        children: &mut Vec<NodeId>,
    ) -> Result<(), XmlError> {
        let end = self.offset;
        self.check_chars(start, end)?;
        let text = &self.source[start..end];
        if !in_attribute && let Some(at) = text.find("]]>") {
            return Err(XmlError::Syntax {
                offset: start + at,
                expected: "no `]]>` in character data",
            });
        }
        let normalized = normalize_line_ends(text);
        if in_attribute {
            // Attribute-value normalization (XML 1.0 §3.3.3): white space
            // characters written literally become spaces.
            value.extend(normalized.chars().map(|character| match character {
                '\t' | '\n' => ' ',
                other => other,
            }));
        } else {
            value.push_str(&normalized);
        }
        let kind = if text.bytes().all(is_space) {
            TokenKind::Whitespace
        } else {
            TokenKind::Other
        };
        children.push(self.token(kind, start, end)?);
        Ok(())
    }

    /// `&name;`, `&#n;` or `&#xh;`, and what it stands for when that is known.
    fn reference(&mut self, in_attribute: bool) -> Result<(NodeId, Option<String>), XmlError> {
        let start = self.offset;
        // A reference is a name or a number up to `;`; anything else is a bare
        // ampersand, which XML does not allow.
        let close = 1 + self.rest()[1..]
            .find(|character: char| !(is_name_char(character) || character == '#'))
            .unwrap_or(self.rest().len() - 1);
        if !self.rest()[close..].starts_with(';') {
            return Err(XmlError::Syntax {
                offset: start,
                expected: "a reference ending in `;` (a literal ampersand is written `&amp;`)",
            });
        }
        let body = &self.source[start + 1..start + close];
        let decoded = if let Some(number) = body.strip_prefix('#') {
            let character = character_reference(number)
                .ok_or(XmlError::InvalidCharacterReference { offset: start })?;
            Some(character.to_string())
        } else {
            let mut name = body.chars();
            let valid = name.next().is_some_and(is_name_start) && name.all(is_name_char);
            if !valid {
                return Err(XmlError::Syntax {
                    offset: start,
                    expected: "an entity name",
                });
            }
            let mut budget = EXPANSION_LIMIT;
            self.expand(body, start, in_attribute, 0, &mut budget)?
        };
        self.offset = start + close + 1;
        let token = self.token(TokenKind::Other, start, self.offset)?;
        let attributes = decoded
            .clone()
            .map(|value| vec![("value".to_string(), AttributeValue::Text(value))])
            .unwrap_or_default();
        let id = self.node(XmlNode::Reference, start, attributes, &[token])?;
        Ok((id, decoded))
    }

    /// The text an entity stands for, with references in its replacement
    /// text expanded, or `None` when the entity is not known here.
    ///
    /// Replacement text is expanded as text: markup inside an entity's value
    /// is kept as its characters rather than parsed into elements. In an
    /// attribute value it is normalized as the value is (XML 1.0 §3.3.3): its
    /// white space becomes spaces, except a character a reference in it
    /// names, and a `<` in it is an error.
    fn expand(
        &self,
        name: &str,
        offset: usize,
        in_attribute: bool,
        depth: usize,
        budget: &mut usize,
    ) -> Result<Option<String>, XmlError> {
        let predefined = match name {
            "lt" => Some("<"),
            "gt" => Some(">"),
            "amp" => Some("&"),
            "apos" => Some("'"),
            "quot" => Some("\""),
            _ => None,
        };
        if let Some(text) = predefined {
            return Ok(Some(text.to_string()));
        }
        let Some(replacement) = self.entities.get(name) else {
            return Ok(None);
        };
        if depth >= ENTITY_DEPTH_LIMIT {
            return Err(XmlError::EntityExpansion { offset });
        }
        let literal = |text: &str, result: &mut String| -> Result<(), XmlError> {
            if !in_attribute {
                result.push_str(text);
                return Ok(());
            }
            if text.contains('<') {
                return Err(XmlError::Syntax {
                    offset,
                    expected: "no `<` in an entity used in an attribute value",
                });
            }
            result.extend(text.chars().map(|character| match character {
                '\t' | '\n' | '\r' => ' ',
                other => other,
            }));
            Ok(())
        };
        let mut result = String::new();
        let mut rest = replacement.as_str();
        while let Some(at) = rest.find('&') {
            literal(&rest[..at], &mut result)?;
            let after = &rest[at + 1..];
            let Some(close) = after.find(';') else {
                literal(&rest[at..], &mut result)?;
                rest = "";
                break;
            };
            let inner = &after[..close];
            let piece = if let Some(number) = inner.strip_prefix('#') {
                character_reference(number)
                    .map(String::from)
                    .ok_or(XmlError::InvalidCharacterReference { offset })?
            } else {
                match self.expand(inner, offset, in_attribute, depth + 1, budget)? {
                    Some(text) => text,
                    None => return Ok(None),
                }
            };
            result.push_str(&piece);
            rest = &after[close + 1..];
        }
        literal(rest, &mut result)?;
        *budget = budget
            .checked_sub(result.len())
            .ok_or(XmlError::EntityExpansion { offset })?;
        Ok(Some(result))
    }

    /// `<![CDATA[ … ]]>`.
    fn cdata(&mut self) -> Result<NodeId, XmlError> {
        let start = self.offset;
        let mut children = vec![self.expect("<![CDATA[")?];
        let close = self
            .rest()
            .find("]]>")
            .ok_or(XmlError::UnexpectedEnd { expected: "]]>" })?;
        let mut attributes = Vec::new();
        if close > 0 {
            let content_start = self.offset;
            self.offset += close;
            self.check_chars(content_start, self.offset)?;
            let text = &self.source[content_start..self.offset];
            let normalized = normalize_line_ends(text);
            if normalized != text {
                attributes.push(("value".to_string(), AttributeValue::Text(normalized)));
            }
            children.push(self.token(TokenKind::Other, content_start, self.offset)?);
        }
        children.push(self.expect("]]>")?);
        self.node(XmlNode::CData, start, attributes, &children)
    }
}
