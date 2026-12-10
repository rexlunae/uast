//! PLY, the polygon file format, ASCII and binary in both byte orders.

use uast_core::{AttributeKey, AttributeValue, ByteOrder, MeshNode, TokenKind};

use crate::emitter::{Emitter, number, text};
use crate::lexeme::Lexeme;
use crate::lexeme_kind::LexemeKind;
use crate::line_lexer::LineLexer;
use crate::ply_element::PlyElement;
use crate::ply_encoding::PlyEncoding;
use crate::ply_property::PlyProperty;
use crate::ply_scalar::PlyScalar;
use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits};

fn syntax(offset: usize, expected: &'static str) -> MeshError {
    MeshError::Syntax { offset, expected }
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The header, read into the tree; the encoding, the elements, and where the
/// data starts.
fn header(
    out: &mut Emitter<'_>,
    bytes: &[u8],
) -> Result<(PlyEncoding, Vec<PlyElement>, usize), MeshError> {
    let mut lexer = LineLexer::new(bytes, 0);
    let mut encoding = None;
    let mut elements: Vec<PlyElement> = Vec::new();
    out.open(MeshNode::Header, Vec::new());
    let mut first_line = true;
    loop {
        let line = lexer.line().ok_or(MeshError::UnexpectedEnd {
            expected: "`end_header`",
        })?;
        let words: Vec<Lexeme> = line
            .iter()
            .copied()
            .filter(|lexeme| lexeme.kind == LexemeKind::Word)
            .collect();
        let Some(&keyword) = words.first() else {
            out.lexemes(&line)?;
            continue;
        };
        let first = line
            .iter()
            .position(|lexeme| *lexeme == keyword)
            .unwrap_or(0);
        let last = line
            .iter()
            .rposition(|lexeme| lexeme.kind == LexemeKind::Word)
            .unwrap_or(first);
        let content = &line[first..=last];
        let word = |n: usize| words.get(n).map(|lexeme| lexeme.bytes(bytes));
        if first_line && !keyword.is(bytes, "ply") {
            return Err(syntax(keyword.start, "`ply`"));
        }
        out.lexemes(&line[..first])?;
        match keyword.bytes(bytes) {
            b"ply" if first_line => out.lexemes(content)?,
            b"format" => {
                encoding = Some(
                    word(1)
                        .and_then(PlyEncoding::from_name)
                        .ok_or(syntax(keyword.start, "`format` and an encoding"))?,
                );
                if word(2) != Some(b"1.0") {
                    return Err(MeshError::Unsupported {
                        offset: keyword.start,
                        what: "a PLY version other than 1.0",
                    });
                }
                out.open(MeshNode::Statement, vec![text("keyword", "format")]);
                out.lexemes(content)?;
                out.close()?;
            }
            b"comment" | b"obj_info" => {
                out.open(
                    MeshNode::Statement,
                    vec![text("keyword", lossy(keyword.bytes(bytes)))],
                );
                out.lexeme(keyword)?;
                // The rest of the line is free text: one comment token after
                // the space that follows the keyword.
                let mut rest = content[1..].iter().copied();
                if let Some(space) = rest.next() {
                    if space.kind == LexemeKind::Word {
                        out.token(
                            TokenKind::Comment,
                            space.start,
                            last_end(content),
                            Vec::new(),
                        )?;
                    } else {
                        out.lexeme(space)?;
                        if let Some(start) = rest.next() {
                            out.token(
                                TokenKind::Comment,
                                start.start,
                                last_end(content),
                                Vec::new(),
                            )?;
                        }
                    }
                }
                out.close()?;
            }
            b"element" => {
                if words.len() != 3 {
                    return Err(syntax(keyword.start, "`element`, a name and a count"));
                }
                let count = std::str::from_utf8(words[2].bytes(bytes))
                    .ok()
                    .and_then(|count| count.parse::<u64>().ok())
                    .ok_or(MeshError::Number {
                        offset: words[2].start,
                    })?;
                out.declare(
                    elements
                        .iter()
                        .map(|element| element.count)
                        .sum::<u64>()
                        .saturating_add(count),
                )?;
                out.close_to(MeshNode::Header)?;
                let name = lossy(words[1].bytes(bytes));
                out.open(
                    MeshNode::Element,
                    vec![
                        text("name", name.clone()),
                        (
                            "count".to_string(),
                            AttributeValue::Integer(i64::try_from(count).unwrap_or(i64::MAX)),
                        ),
                    ],
                );
                out.lexemes(content)?;
                elements.push(PlyElement {
                    name,
                    count,
                    properties: Vec::new(),
                });
            }
            b"property" => {
                let element = elements
                    .last_mut()
                    .ok_or(syntax(keyword.start, "`element` before its properties"))?;
                let property = match (word(1), words.len()) {
                    (Some(b"list"), 5) => PlyProperty {
                        name: lossy(words[4].bytes(bytes)),
                        scalar: scalar(bytes, words[3])?,
                        count: Some(scalar(bytes, words[2])?).filter(|count| count.is_integer()),
                    },
                    (Some(b"list"), _) => {
                        return Err(syntax(
                            keyword.start,
                            "`property list`, two types and a name",
                        ));
                    }
                    (_, 3) => PlyProperty {
                        name: lossy(words[2].bytes(bytes)),
                        scalar: scalar(bytes, words[1])?,
                        count: None,
                    },
                    _ => return Err(syntax(keyword.start, "`property`, a type and a name")),
                };
                if word(1) == Some(b"list") && property.count.is_none() {
                    return Err(syntax(
                        words[2].start,
                        "an integer type for the list length",
                    ));
                }
                let mut attributes = vec![
                    text("name", property.name.clone()),
                    text("type", lossy(words[words.len() - 2].bytes(bytes))),
                ];
                if property.count.is_some() {
                    attributes.push(text("count", lossy(words[2].bytes(bytes))));
                }
                element.properties.push(property);
                out.open(MeshNode::Property, attributes);
                out.lexemes(content)?;
                out.close()?;
            }
            b"end_header" => {
                out.close_to(MeshNode::Header)?;
                out.lexemes(content)?;
                out.lexemes(&line[last + 1..])?;
                out.close()?;
                let encoding =
                    encoding.ok_or(syntax(keyword.start, "`format` before `end_header`"))?;
                if elements
                    .iter()
                    .any(|element| element.count > 0 && element.properties.is_empty())
                {
                    return Err(syntax(
                        keyword.start,
                        "a property for every element that has instances",
                    ));
                }
                return Ok((encoding, elements, lexer.offset()));
            }
            _ => return Err(syntax(keyword.start, "a PLY header keyword")),
        }
        out.lexemes(&line[last + 1..])?;
        first_line = false;
    }
}

fn last_end(content: &[Lexeme]) -> usize {
    content.last().map_or(0, |lexeme| lexeme.end)
}

fn scalar(bytes: &[u8], word: Lexeme) -> Result<PlyScalar, MeshError> {
    PlyScalar::from_name(word.bytes(bytes)).ok_or(MeshError::Unsupported {
        offset: word.start,
        what: "a PLY type this reader does not know",
    })
}

/// Where the values come from: text, or bytes in one byte order.
enum Values<'a> {
    Ascii {
        lexer: LineLexer<'a>,
        peeked: Option<Lexeme>,
    },
    Binary {
        order: ByteOrder,
        offset: usize,
    },
}

impl Values<'_> {
    /// Emits the spaces before the next value into the open node.
    fn space(&mut self, out: &mut Emitter<'_>) -> Result<(), MeshError> {
        if let Self::Ascii { lexer, peeked } = self {
            while peeked.is_none() {
                let Some(lexeme) = lexer.lexeme() else {
                    break;
                };
                if lexeme.kind == LexemeKind::Word {
                    *peeked = Some(lexeme);
                } else {
                    out.lexeme(lexeme)?;
                }
            }
        }
        Ok(())
    }

    /// Reads one value of `scalar` into the open node.
    fn value(
        &mut self,
        out: &mut Emitter<'_>,
        scalar: PlyScalar,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Result<f64, MeshError> {
        self.space(out)?;
        match self {
            Self::Ascii { peeked, .. } => {
                let word = peeked.take().ok_or(MeshError::UnexpectedEnd {
                    expected: "as many values as the header declares",
                })?;
                let value = number(word.bytes(out.source))
                    .ok_or(MeshError::Number { offset: word.start })?;
                if !scalar.holds(value) {
                    return Err(MeshError::Number { offset: word.start });
                }
                out.token(TokenKind::Number, word.start, word.end, attributes)?;
                Ok(value)
            }
            Self::Binary { order, offset } => {
                let start = *offset;
                let end = start + scalar.size();
                let bytes = out.source.get(start..end).ok_or(MeshError::Truncated {
                    expected: end as u64,
                    actual: out.source.len() as u64,
                })?;
                let (value, written) = scalar.decode(bytes, *order);
                let mut attributes = attributes;
                attributes.push(text("value", written));
                out.token(TokenKind::Number, start, end, attributes)?;
                *offset = end;
                Ok(value)
            }
        }
    }
}

pub(crate) fn read(bytes: &[u8], limits: MeshLimits) -> Result<MeshDocument, MeshError> {
    let mut out = Emitter::new(bytes, limits, Vec::new());
    let (encoding, elements, data) = header(&mut out, bytes)?;
    let mut values = match encoding {
        PlyEncoding::Ascii => Values::Ascii {
            lexer: LineLexer::new(bytes, data),
            peeked: None,
        },
        PlyEncoding::Binary(order) => {
            out.attribute(text(AttributeKey::ByteOrder, order.name()));
            Values::Binary {
                order,
                offset: data,
            }
        }
    };
    let mut faces_to_check: Vec<(usize, usize)> = Vec::new();
    for element in &elements {
        if element.count == 0 {
            continue;
        }
        values.space(&mut out)?;
        out.open(MeshNode::Data, vec![text("element", element.name.clone())]);
        let kind = match element.name.as_str() {
            "vertex" => MeshNode::Vertex,
            "face" => MeshNode::Face,
            _ => MeshNode::Record,
        };
        // A face's corners are its `vertex_indices` list (or `vertex_index`),
        // or its only list when it has one under another name.
        let lists: Vec<usize> = (0..element.properties.len())
            .filter(|&i| element.properties[i].count.is_some())
            .collect();
        let corner_list = lists
            .iter()
            .copied()
            .find(|&i| {
                matches!(
                    element.properties[i].name.as_str(),
                    "vertex_indices" | "vertex_index"
                )
            })
            .or(if lists.len() == 1 {
                Some(lists[0])
            } else {
                None
            });
        for item in 0..element.count {
            out.item()?;
            if item > 0 {
                values.space(&mut out)?;
            }
            out.open(kind, Vec::new());
            let mut position = [0.0; 3];
            let mut corners: Option<Vec<usize>> = None;
            let mut corner_offset = 0;
            for (slot, property) in element.properties.iter().enumerate() {
                let name = || text("property", property.name.clone());
                match property.count {
                    None => {
                        let value = values.value(&mut out, property.scalar, vec![name()])?;
                        if let Some(axis) = ["x", "y", "z"]
                            .iter()
                            .position(|axis| *axis == property.name)
                        {
                            position[axis] = value;
                        }
                    }
                    Some(count) => {
                        let length =
                            values.value(&mut out, count, vec![name(), text("role", "count")])?;
                        let at = out.last_start();
                        if length < 0.0 {
                            return Err(MeshError::Number { offset: at });
                        }
                        let mut list = Vec::new();
                        for _ in 0..length as u64 {
                            let value = values.value(&mut out, property.scalar, vec![name()])?;
                            list.push(value);
                        }
                        if kind == MeshNode::Face && corner_list == Some(slot) {
                            if list.iter().any(|value| value.fract() != 0.0) {
                                return Err(MeshError::Number { offset: at });
                            }
                            corner_offset = at;
                            corners = Some(
                                list.iter()
                                    .map(|value| {
                                        if *value < 0.0 {
                                            usize::MAX
                                        } else {
                                            *value as usize
                                        }
                                    })
                                    .collect(),
                            );
                        }
                    }
                }
            }
            out.close()?;
            match kind {
                MeshNode::Vertex => out.vertex(position),
                MeshNode::Face => {
                    faces_to_check.push((out.faces.len(), corner_offset));
                    out.faces.push(corners.unwrap_or_default());
                }
                _ => {}
            }
        }
        out.close()?;
    }
    match values {
        Values::Ascii { .. } => {
            values.space(&mut out)?;
            if let Values::Ascii {
                peeked: Some(word), ..
            } = values
            {
                return Err(syntax(word.start, "the end of the data"));
            }
        }
        Values::Binary { offset, .. } => {
            if offset < bytes.len() {
                out.token(
                    TokenKind::Other,
                    offset,
                    bytes.len(),
                    vec![text("role", "trailing")],
                )?;
            }
        }
    }
    let total = out.vertices.len();
    for (face, offset) in faces_to_check {
        if let Some(&index) = out.faces[face].iter().find(|&&index| index >= total) {
            return Err(MeshError::IndexOutOfRange {
                offset,
                index: i64::try_from(index).unwrap_or(-1),
            });
        }
    }
    out.finish(MeshFormat::Ply)
}
