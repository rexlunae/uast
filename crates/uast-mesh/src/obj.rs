//! Wavefront OBJ.

use uast_core::{MeshNode, TokenKind};

use crate::emitter::{Emitter, number, text};
use crate::lexeme::Lexeme;
use crate::lexeme_kind::LexemeKind;
use crate::line_lexer::LineLexer;
use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits};

/// The role of each slot of a face corner, `v/vt/vn`.
const CORNER_ROLES: [&str; 3] = ["vertex", "texture", "normal"];

/// A face corner's vertex index as the file wrote it, kept until every
/// vertex is known, since a positive index may name a vertex written later.
struct Pending {
    face: usize,
    corner: usize,
    index: i64,
    offset: usize,
}

pub(crate) fn read(bytes: &[u8], limits: MeshLimits) -> Result<MeshDocument, MeshError> {
    let mut out = Emitter::new(bytes, limits, Vec::new());
    let mut lexer = LineLexer::new(bytes, 0)
        .with_comments(b'#')
        .with_continuation();
    let mut pending: Vec<Pending> = Vec::new();
    while let Some(line) = lexer.line() {
        let words: Vec<usize> = line
            .iter()
            .enumerate()
            .filter(|(_, lexeme)| lexeme.kind == LexemeKind::Word)
            .map(|(index, _)| index)
            .collect();
        let (Some(&first), Some(&last)) = (words.first(), words.last()) else {
            out.lexemes(&line)?;
            continue;
        };
        let keyword = line[first];
        let content = &line[first..=last];
        let arguments = &line[first + 1..=last];
        let count = words.len() - 1;
        let group = matches!(keyword.bytes(bytes), b"g" | b"o");
        if group {
            out.close_to(MeshNode::Mesh)?;
        }
        out.lexemes(&line[..first])?;
        match keyword.bytes(bytes) {
            b"v" => {
                if count < 3 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: "three coordinates after `v`",
                    });
                }
                out.item()?;
                out.open(MeshNode::Vertex, Vec::new());
                out.lexeme(keyword)?;
                let values = numbers(&mut out, arguments)?;
                out.close()?;
                out.vertex([values[0], values[1], values[2]]);
            }
            b"vn" | b"vt" => {
                out.item()?;
                let kind = if keyword.is(bytes, "vn") {
                    MeshNode::Normal
                } else {
                    MeshNode::TextureCoordinate
                };
                out.open(kind, Vec::new());
                out.lexeme(keyword)?;
                numbers(&mut out, arguments)?;
                out.close()?;
            }
            b"f" => {
                if count < 3 {
                    return Err(MeshError::Syntax {
                        offset: keyword.start,
                        expected: "three corners after `f`",
                    });
                }
                out.item()?;
                out.open(MeshNode::Face, Vec::new());
                out.lexeme(keyword)?;
                let face = out.faces.len();
                for &lexeme in arguments {
                    if lexeme.kind != LexemeKind::Word {
                        out.lexeme(lexeme)?;
                        continue;
                    }
                    let index = corner(&mut out, lexeme)?;
                    pending.push(Pending {
                        face,
                        corner: out.faces.get(face).map_or(0, Vec::len),
                        index,
                        offset: lexeme.start,
                    });
                    if out.faces.len() == face {
                        out.faces.push(Vec::new());
                    }
                    out.faces[face].push(0);
                }
                out.close()?;
            }
            _ => {
                let kind = if group {
                    MeshNode::Group
                } else {
                    MeshNode::Statement
                };
                let keyword_text = String::from_utf8_lossy(keyword.bytes(bytes)).into_owned();
                let mut attributes = vec![text("keyword", keyword_text)];
                if group
                    && let (Some(name_start), Some(name_end)) = (
                        arguments
                            .iter()
                            .find(|lexeme| lexeme.kind == LexemeKind::Word),
                        arguments.last(),
                    )
                {
                    attributes.push(text(
                        "name",
                        String::from_utf8_lossy(&bytes[name_start.start..name_end.end]),
                    ));
                }
                out.open(kind, attributes);
                out.lexemes(content)?;
                if !group {
                    out.close()?;
                }
            }
        }
        out.lexemes(&line[last + 1..])?;
    }
    let total = out.vertices.len() as i64;
    for corner in pending {
        let resolved = match corner.index {
            index if index > 0 && index <= total => index - 1,
            // A negative index counts back from the vertices written so far,
            // which `corner` resolved when it read the face.
            index if index < 0 => index,
            index => {
                return Err(MeshError::IndexOutOfRange {
                    offset: corner.offset,
                    index,
                });
            }
        };
        if resolved < 0 {
            return Err(MeshError::IndexOutOfRange {
                offset: corner.offset,
                index: corner.index,
            });
        }
        out.faces[corner.face][corner.corner] = resolved as usize;
    }
    out.finish(MeshFormat::Obj)
}

/// The numbers among `lexemes`, as number tokens; the spaces between them as
/// whitespace.
fn numbers(out: &mut Emitter<'_>, lexemes: &[Lexeme]) -> Result<Vec<f64>, MeshError> {
    let mut values = Vec::new();
    for &lexeme in lexemes {
        if lexeme.kind == LexemeKind::Word {
            values.push(out.number(lexeme)?);
        } else {
            out.lexeme(lexeme)?;
        }
    }
    Ok(values)
}

/// One face corner, `v`, `v/vt`, `v//vn` or `v/vt/vn`, as number and symbol
/// tokens. Its vertex index, with a negative one already resolved against
/// the vertices written so far (as a positive index less one, or the
/// negative index itself when it reaches past the first vertex).
fn corner(out: &mut Emitter<'_>, lexeme: Lexeme) -> Result<i64, MeshError> {
    let source = out.source;
    let bytes = lexeme.bytes(source);
    let mut vertex = None;
    let mut start = lexeme.start;
    for (slot, part) in bytes.split(|&byte| byte == b'/').enumerate() {
        if slot > 0 {
            out.token(TokenKind::Symbol, start, start + 1, Vec::new())?;
            start += 1;
        }
        let end = start + part.len();
        if slot >= CORNER_ROLES.len() || (part.is_empty() && slot == 0) {
            return Err(MeshError::Syntax {
                offset: start,
                expected: "a corner, `v`, `v/vt`, `v//vn` or `v/vt/vn`",
            });
        }
        if !part.is_empty() {
            let value = number(part)
                .filter(|value| value.fract() == 0.0)
                .ok_or(MeshError::Number { offset: start })?;
            out.token(
                TokenKind::Number,
                start,
                end,
                vec![text("role", CORNER_ROLES[slot])],
            )?;
            if slot == 0 {
                vertex = Some(value as i64);
            }
        }
        start = end;
    }
    let index = vertex.expect("the first slot is never empty");
    if index < 0 {
        let resolved = out.vertices.len() as i64 + index;
        // Stored as a positive one-based index, so the final pass reads it
        // like any other; one that reaches before the first vertex stays
        // negative and is refused there.
        return Ok(if resolved >= 0 { resolved + 1 } else { index });
    }
    Ok(index)
}
