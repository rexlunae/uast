//! OFF, the Object File Format, and its `COFF`, `NOFF` and `STOFF` variants.

use uast_core::{MeshNode, TokenKind};

use crate::emitter::{Emitter, number, text};
use crate::lexeme::Lexeme;
use crate::lexeme_kind::LexemeKind;
use crate::line_lexer::LineLexer;
use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits};

/// The integer a word spells, if it spells a non-negative one.
fn count(bytes: &[u8]) -> Option<u64> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

pub(crate) fn read(bytes: &[u8], limits: MeshLimits) -> Result<MeshDocument, MeshError> {
    let mut out = Emitter::new(bytes, limits, Vec::new());
    let mut lexer = LineLexer::new(bytes, 0).with_comments(b'#');
    // Whether the keyword has been read, the counts read so far, and how many
    // vertices and faces are still to come.
    let mut keyword_read = false;
    let mut counts: Vec<u64> = Vec::new();
    let mut vertices_left = 0u64;
    let mut faces_left = 0u64;
    let mut vertex_total = 0u64;
    let mut counted = false;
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
        let word = line[first];
        if !keyword_read {
            let name = word.bytes(bytes);
            if !name.ends_with(b"OFF") {
                return Err(MeshError::Syntax {
                    offset: word.start,
                    expected: "`OFF`",
                });
            }
            if name.starts_with(b"n") {
                return Err(MeshError::Unsupported {
                    offset: word.start,
                    what: "an OFF of n dimensions",
                });
            }
            if words
                .get(1)
                .is_some_and(|&index| line[index].is(bytes, "BINARY"))
            {
                return Err(MeshError::Unsupported {
                    offset: word.start,
                    what: "binary OFF",
                });
            }
            keyword_read = true;
            out.lexemes(&line[..first])?;
            out.open(
                MeshNode::Header,
                vec![text("keyword", String::from_utf8_lossy(name))],
            );
            out.lexeme(word)?;
            header_counts(&mut out, &line[first + 1..], &mut counts)?;
        } else if counts.len() < 3 {
            header_counts(&mut out, &line, &mut counts)?;
            if counts.len() < 3 {
                continue;
            }
        } else if vertices_left > 0 {
            if words.len() < 3 {
                return Err(MeshError::Syntax {
                    offset: word.start,
                    expected: "three coordinates",
                });
            }
            out.item()?;
            out.lexemes(&line[..first])?;
            out.open(MeshNode::Vertex, Vec::new());
            let mut values = Vec::new();
            for &lexeme in &line[first..=last] {
                if lexeme.kind == LexemeKind::Word {
                    values.push(out.number(lexeme)?);
                } else {
                    out.lexeme(lexeme)?;
                }
            }
            out.close()?;
            out.vertex([values[0], values[1], values[2]]);
            out.lexemes(&line[last + 1..])?;
            vertices_left -= 1;
        } else if faces_left > 0 {
            out.item()?;
            out.lexemes(&line[..first])?;
            out.open(MeshNode::Face, Vec::new());
            let corners =
                count(word.bytes(bytes)).ok_or(MeshError::Number { offset: word.start })?;
            if (words.len() as u64).saturating_sub(1) < corners {
                return Err(MeshError::Syntax {
                    offset: word.start,
                    expected: "as many vertex indices as the face declares",
                });
            }
            let mut face = Vec::new();
            for (position, &lexeme) in line[first..=last].iter().enumerate() {
                if lexeme.kind != LexemeKind::Word {
                    out.lexeme(lexeme)?;
                    continue;
                }
                let slot = face.len() as u64 + u64::from(position > 0);
                if position == 0 {
                    out.token(
                        TokenKind::Number,
                        lexeme.start,
                        lexeme.end,
                        vec![text("role", "count")],
                    )?;
                } else if slot <= corners {
                    let index = count(lexeme.bytes(bytes)).ok_or(MeshError::Number {
                        offset: lexeme.start,
                    })?;
                    if index >= vertex_total {
                        return Err(MeshError::IndexOutOfRange {
                            offset: lexeme.start,
                            index: index as i64,
                        });
                    }
                    out.token(
                        TokenKind::Number,
                        lexeme.start,
                        lexeme.end,
                        vec![text("role", "vertex")],
                    )?;
                    face.push(index as usize);
                } else {
                    // What follows the indices is the face's colour.
                    number(lexeme.bytes(bytes)).ok_or(MeshError::Number {
                        offset: lexeme.start,
                    })?;
                    out.token(
                        TokenKind::Number,
                        lexeme.start,
                        lexeme.end,
                        vec![text("role", "colour")],
                    )?;
                }
            }
            out.close()?;
            out.faces.push(face);
            out.lexemes(&line[last + 1..])?;
            faces_left -= 1;
        } else {
            return Err(MeshError::Syntax {
                offset: word.start,
                expected: "the end of the file",
            });
        }
        if counts.len() == 3 && !counted {
            counted = true;
            vertex_total = counts[0];
            vertices_left = counts[0];
            faces_left = counts[1];
            out.declare(counts[0].saturating_add(counts[1]))?;
        }
    }
    if !keyword_read {
        return Err(MeshError::UnexpectedEnd { expected: "`OFF`" });
    }
    if counts.len() < 3 {
        return Err(MeshError::UnexpectedEnd {
            expected: "the vertex, face and edge counts",
        });
    }
    if vertices_left > 0 || faces_left > 0 {
        return Err(MeshError::UnexpectedEnd {
            expected: "as many vertices and faces as the header declares",
        });
    }
    out.finish(MeshFormat::Off)
}

/// Reads counts from `lexemes` into the open header, closing it after the
/// third; spaces and line ends after the third go to the mesh.
fn header_counts(
    out: &mut Emitter<'_>,
    lexemes: &[Lexeme],
    counts: &mut Vec<u64>,
) -> Result<(), MeshError> {
    for &lexeme in lexemes {
        if lexeme.kind != LexemeKind::Word {
            out.lexeme(lexeme)?;
            continue;
        }
        if counts.len() == 3 {
            return Err(MeshError::Syntax {
                offset: lexeme.start,
                expected: "a line end after the three counts",
            });
        }
        let value = count(lexeme.bytes(out.source)).ok_or(MeshError::Number {
            offset: lexeme.start,
        })?;
        out.token(TokenKind::Number, lexeme.start, lexeme.end, Vec::new())?;
        counts.push(value);
        if counts.len() == 3 {
            out.close()?;
        }
    }
    Ok(())
}
