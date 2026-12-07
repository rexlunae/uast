//! STL, ASCII and binary.

use uast_core::{AttributeKey, MeshNode, TokenKind};

use crate::emitter::{Emitter, text};
use crate::lexeme::Lexeme;
use crate::lexeme_kind::LexemeKind;
use crate::line_lexer::LineLexer;
use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits};

/// The bytes before the first facet of a binary STL: an 80-byte header and a
/// little-endian facet count.
const HEADER: usize = 84;
/// One binary facet: a normal and three corners of three `f32`s, and a
/// two-byte attribute word.
const FACET: usize = 50;

/// The facet count a binary header declares.
fn declared_facets(bytes: &[u8]) -> Option<u32> {
    let count = bytes.get(80..HEADER)?;
    Some(u32::from_le_bytes([count[0], count[1], count[2], count[3]]))
}

/// Whether `bytes` are exactly as long as the binary STL their header
/// declares: the verdict that tells a binary STL from text.
pub(crate) fn binary_length_matches(bytes: &[u8]) -> bool {
    declared_facets(bytes)
        .is_some_and(|count| HEADER as u64 + FACET as u64 * u64::from(count) == bytes.len() as u64)
}

/// Whether a file that opens with `solid` is text: the next line, after
/// spaces, is a facet or the end of the solid. A binary header may open with
/// `solid` too, so the word alone does not decide.
fn looks_like_text(bytes: &[u8]) -> bool {
    let mut lexer = LineLexer::new(bytes, 0);
    let Some(first) = lexer.line() else {
        return false;
    };
    if !first
        .iter()
        .find(|lexeme| lexeme.kind == LexemeKind::Word)
        .is_some_and(|word| word.is(bytes, "solid"))
    {
        return false;
    }
    let next = std::iter::from_fn(|| lexer.lexeme()).find(|lexeme| lexeme.kind == LexemeKind::Word);
    match next {
        Some(word) => word.is(bytes, "facet") || word.is(bytes, "endsolid"),
        None => bytes.len() < HEADER,
    }
}

pub(crate) fn read(bytes: &[u8], limits: MeshLimits) -> Result<MeshDocument, MeshError> {
    if !binary_length_matches(bytes) && looks_like_text(bytes) {
        read_text(bytes, limits)
    } else {
        read_binary(bytes, limits)
    }
}

fn read_binary(bytes: &[u8], limits: MeshLimits) -> Result<MeshDocument, MeshError> {
    let count = declared_facets(bytes).ok_or(MeshError::Truncated {
        expected: HEADER as u64,
        actual: bytes.len() as u64,
    })?;
    let expected = HEADER as u64 + FACET as u64 * u64::from(count);
    if (bytes.len() as u64) < expected {
        return Err(MeshError::Truncated {
            expected,
            actual: bytes.len() as u64,
        });
    }
    let mut out = Emitter::new(
        bytes,
        limits,
        vec![text(
            AttributeKey::ByteOrder,
            uast_core::ByteOrder::Little.name(),
        )],
    );
    out.declare(u64::from(count))?;

    out.open(MeshNode::Header, Vec::new());
    out.token(TokenKind::Other, 0, 80, vec![text("role", "header")])?;
    out.token(
        TokenKind::Number,
        80,
        HEADER,
        vec![text("value", count.to_string()), text("role", "count")],
    )?;
    out.close()?;

    let float =
        |at: usize| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    for facet in 0..count as usize {
        out.item()?;
        let start = HEADER + facet * FACET;
        out.open(MeshNode::Face, Vec::new());
        let mut corners = Vec::with_capacity(3);
        for part in 0..4 {
            let at = start + part * 12;
            out.open(
                if part == 0 {
                    MeshNode::Normal
                } else {
                    MeshNode::Vertex
                },
                Vec::new(),
            );
            let mut position = [0.0; 3];
            for (axis, coordinate) in position.iter_mut().enumerate() {
                let value = float(at + axis * 4);
                *coordinate = f64::from(value);
                out.token(
                    TokenKind::Number,
                    at + axis * 4,
                    at + axis * 4 + 4,
                    vec![text("value", value.to_string())],
                )?;
            }
            out.close()?;
            if part > 0 {
                corners.push(out.vertices.len());
                out.vertex(position);
            }
        }
        let word = u16::from_le_bytes([bytes[start + 48], bytes[start + 49]]);
        out.token(
            TokenKind::Number,
            start + 48,
            start + FACET,
            vec![text("value", word.to_string()), text("role", "attribute")],
        )?;
        out.close()?;
        out.faces.push(corners);
    }
    let end = expected as usize;
    if end < bytes.len() {
        out.token(
            TokenKind::Other,
            end,
            bytes.len(),
            vec![text("role", "trailing")],
        )?;
    }
    out.attribute((
        "length_matches".to_string(),
        uast_core::AttributeValue::Flag(end == bytes.len()),
    ));
    out.finish(MeshFormat::Stl)
}

/// The words of a line and where its content starts and ends.
struct Line {
    lexemes: Vec<Lexeme>,
    words: Vec<usize>,
}

impl Line {
    fn new(lexemes: Vec<Lexeme>) -> Self {
        let words = lexemes
            .iter()
            .enumerate()
            .filter(|(_, lexeme)| lexeme.kind == LexemeKind::Word)
            .map(|(index, _)| index)
            .collect();
        Self { lexemes, words }
    }
}

fn read_text(bytes: &[u8], limits: MeshLimits) -> Result<MeshDocument, MeshError> {
    let mut out = Emitter::new(bytes, limits, Vec::new());
    let mut lexer = LineLexer::new(bytes, 0);
    let mut corners: Vec<usize> = Vec::new();
    // Where a facet is: 0 before `outer loop`, 1 inside the loop, 2 after
    // `endloop`.
    let mut stage = 0u8;
    while let Some(lexemes) = lexer.line() {
        let line = Line::new(lexemes);
        let (Some(&first), Some(&last)) = (line.words.first(), line.words.last()) else {
            out.lexemes(&line.lexemes)?;
            continue;
        };
        let keyword = line.lexemes[first];
        let lead = &line.lexemes[..first];
        let content = &line.lexemes[first..=last];
        let trail = &line.lexemes[last + 1..];
        let word = |n: usize| line.words.get(n).map(|&index| line.lexemes[index]);
        let expect = |open: MeshNode, wanted: &'static str| {
            if out.open_kind() == open {
                Ok(())
            } else {
                Err(MeshError::Syntax {
                    offset: keyword.start,
                    expected: wanted,
                })
            }
        };
        match keyword.bytes(bytes) {
            b"solid" => {
                expect(MeshNode::Mesh, "`solid` at the top level")?;
                out.lexemes(lead)?;
                let name = content
                    .get(2..)
                    .and_then(|rest| Some((rest.first()?.start, rest.last()?.end)))
                    .map(|(start, end)| String::from_utf8_lossy(&bytes[start..end]).into_owned());
                out.open(
                    MeshNode::Group,
                    name.map(|name| text("name", name)).into_iter().collect(),
                );
                out.lexemes(content)?;
                out.lexemes(trail)?;
            }
            b"endsolid" => {
                expect(MeshNode::Group, "`endsolid` after the facets")?;
                out.lexemes(lead)?;
                out.lexemes(content)?;
                out.close()?;
                out.lexemes(trail)?;
            }
            b"facet" => {
                expect(MeshNode::Group, "`facet` inside a solid")?;
                if !word(1).is_some_and(|w| w.is(bytes, "normal")) || line.words.len() != 5 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: "`facet normal` and three numbers",
                    });
                }
                out.item()?;
                out.lexemes(lead)?;
                out.open(MeshNode::Face, Vec::new());
                let numbers = line.words[2];
                out.lexemes(&line.lexemes[first..numbers])?;
                out.open(MeshNode::Normal, Vec::new());
                coordinates(&mut out, &line.lexemes[numbers..=last])?;
                out.close()?;
                out.lexemes(trail)?;
                corners.clear();
                stage = 0;
            }
            b"outer" | b"endloop" => {
                expect(MeshNode::Face, "a loop inside a facet")?;
                let outer = keyword.is(bytes, "outer");
                let ready = if outer {
                    stage == 0 && word(1).is_some_and(|w| w.is(bytes, "loop"))
                } else {
                    stage == 1 && corners.len() == 3
                };
                if !ready || line.words.len() != usize::from(outer) + 1 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: if outer {
                            "one `outer loop` per facet"
                        } else {
                            "`endloop` after three vertices"
                        },
                    });
                }
                stage += 1;
                out.lexemes(lead)?;
                out.lexemes(content)?;
                out.lexemes(trail)?;
            }
            b"vertex" => {
                expect(MeshNode::Face, "`vertex` inside a facet")?;
                if stage != 1 || corners.len() == 3 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: "three vertices inside `outer loop`",
                    });
                }
                if line.words.len() != 4 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: "`vertex` and three numbers",
                    });
                }
                out.lexemes(lead)?;
                out.open(MeshNode::Vertex, Vec::new());
                out.lexeme(keyword)?;
                let position = coordinates(&mut out, &line.lexemes[first + 1..=last])?;
                out.close()?;
                corners.push(out.vertices.len());
                out.vertex(position);
                out.lexemes(trail)?;
            }
            b"endfacet" => {
                expect(MeshNode::Face, "`endfacet` after a facet")?;
                if stage != 2 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: "a loop of three vertices before `endfacet`",
                    });
                }
                out.lexemes(lead)?;
                out.lexemes(content)?;
                out.close()?;
                out.faces.push(std::mem::take(&mut corners));
                out.lexemes(trail)?;
            }
            _ => {
                return Err(MeshError::Syntax {
                    offset: keyword.start,
                    expected: "an STL keyword",
                });
            }
        }
    }
    match out.open_kind() {
        MeshNode::Mesh => out.finish(MeshFormat::Stl),
        MeshNode::Group => Err(MeshError::UnexpectedEnd {
            expected: "`endsolid`",
        }),
        _ => Err(MeshError::UnexpectedEnd {
            expected: "`endfacet`",
        }),
    }
}

/// Three numbers and the spaces between them, as tokens of the open node;
/// the position they give.
fn coordinates(out: &mut Emitter<'_>, lexemes: &[Lexeme]) -> Result<[f64; 3], MeshError> {
    let mut position = [0.0; 3];
    let mut axis = 0;
    for &lexeme in lexemes {
        if lexeme.kind == LexemeKind::Word {
            position[axis] = out.number(lexeme)?;
            axis += 1;
        } else {
            out.lexeme(lexeme)?;
        }
    }
    Ok(position)
}
