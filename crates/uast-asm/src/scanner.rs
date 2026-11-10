//! Cutting an assembly source into comments and statements.

use crate::Lexicon;
use crate::piece::Piece;

/// Cuts `source` into comments and statements, in source order.
///
/// A comment runs from its marker to the end of its line, or for a block comment to its
/// closing `*/` on any later line. Statements are what lies between, split at the
/// syntax's separator and trimmed; blank ones are dropped. A comment marker or a
/// separator inside a string or character constant is text.
pub(crate) fn scan(source: &str, lexicon: &Lexicon) -> Vec<Piece> {
    let bytes = source.as_bytes();
    let mut pieces = Vec::new();
    let mut statement_start = 0;
    let mut at_line_start = true;
    let mut index = 0;
    // PTX: how deep in parentheses the statement is, which carries it over line breaks.
    let mut parens = 0i32;

    // PTX: comments inside a declaration's parentheses, which follow its statement.
    let mut inner_comments: Vec<Piece> = Vec::new();

    let flush = |pieces: &mut Vec<Piece>, inner: &mut Vec<Piece>, start: usize, end: usize| {
        let text = &source[start..end];
        let trimmed_start = start + (text.len() - text.trim_start().len());
        let trimmed_end = start + text.trim_end().len();
        if trimmed_start < trimmed_end {
            pieces.push(Piece::Statement(trimmed_start..trimmed_end));
        }
        pieces.append(inner);
    };

    while index < bytes.len() {
        let byte = bytes[index];
        let rest = &source[index..];
        if byte == b'\n' && lexicon.ptx && parens > 0 {
            at_line_start = true;
            index += 1;
            continue;
        }
        if byte == b'\n' {
            parens = 0;
            flush(&mut pieces, &mut inner_comments, statement_start, index);
            statement_start = index + 1;
            at_line_start = true;
            index += 1;
            continue;
        }
        // A comment inside a PTX declaration's parentheses does not end it: the
        // declaration spans it, and the comment follows as a piece of its own.
        let inside = lexicon.ptx && parens > 0;
        if let Some((open, close)) = lexicon.block_comment
            && rest.starts_with(open)
        {
            let end = comment_end(source, index, open, close, lexicon.s_expressions);
            if inside {
                inner_comments.push(Piece::Comment(index..end));
                index = end;
                continue;
            }
            flush(&mut pieces, &mut inner_comments, statement_start, index);
            // A comment that spans lines leaves the reader at the start of a line, with
            // only the comment before it.
            at_line_start |= source[index..end].contains('\n');
            pieces.push(Piece::Comment(index..end));
            index = end;
            statement_start = end;
            continue;
        }
        if lexicon.line_comment_at(rest, at_line_start) {
            let end = rest.find('\n').map_or(bytes.len(), |end| index + end);
            if inside {
                inner_comments.push(Piece::Comment(index..end));
                index = end;
                continue;
            }
            flush(&mut pieces, &mut inner_comments, statement_start, index);
            pieces.push(Piece::Comment(index..end));
            index = end;
            statement_start = end;
            continue;
        }
        // A constant is text: a comment marker or separator inside it is not one. It
        // never runs past its line, so the newline is still seen.
        if let Some((length, _)) = lexicon.quoting.literal_at(source, index) {
            at_line_start = false;
            index += length;
            continue;
        }
        if lexicon.ptx {
            match byte {
                b'(' => parens += 1,
                b')' => parens -= 1,
                // A brace that opens or closes a block is a statement of its own: one
                // that starts a statement, or follows a function's declaration.
                b'{' | b'}' if parens <= 0 => {
                    let pending = &source[statement_start..index];
                    let declaration = byte == b'{'
                        && pending
                            .split_whitespace()
                            .any(|word| word == ".entry" || word == ".func");
                    if pending.trim().is_empty() || declaration {
                        flush(&mut pieces, &mut inner_comments, statement_start, index);
                        pieces.push(Piece::Statement(index..index + 1));
                        statement_start = index + 1;
                        parens = 0;
                    }
                }
                _ => {}
            }
        }
        if lexicon.separator == Some(byte as char) {
            flush(&mut pieces, &mut inner_comments, statement_start, index);
            statement_start = index + 1;
            parens = 0;
        }
        if !byte.is_ascii_whitespace() {
            at_line_start = false;
        }
        // Step over a whole character, so a multi-byte one is never split.
        index += rest.chars().next().map_or(1, char::len_utf8);
    }
    flush(
        &mut pieces,
        &mut inner_comments,
        statement_start,
        bytes.len(),
    );
    pieces
}

/// The end of the block comment that opens with `open` at `start`: past its `close`,
/// or the end of the source when it never closes. WebAssembly's comments nest, so with
/// `nested` each `open` inside needs a `close` of its own.
fn comment_end(source: &str, start: usize, open: &str, close: &str, nested: bool) -> usize {
    let mut depth = 0usize;
    let mut index = start;
    while index < source.len() {
        let rest = &source[index..];
        if rest.starts_with(open) && (nested || depth == 0) {
            depth += 1;
            index += open.len();
        } else if rest.starts_with(close) {
            depth -= 1;
            index += close.len();
            if depth == 0 {
                return index;
            }
        } else {
            index += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    source.len()
}

#[cfg(test)]
mod tests {
    use super::scan;
    use crate::Lexicon;
    use crate::piece::Piece;
    use uast_core::{AssemblySyntax, InstructionSet};

    fn texts(source: &str, isa: InstructionSet, syntax: AssemblySyntax) -> Vec<String> {
        scan(source, &Lexicon::of(isa, syntax))
            .into_iter()
            .map(|piece| match piece {
                Piece::Comment(range) => format!("C:{}", &source[range]),
                Piece::Statement(range) => format!("S:{}", &source[range]),
            })
            .collect()
    }

    #[test]
    fn comments_statements_and_separators_are_cut_apart() {
        let source = "\tmovl $1, %eax # one\n  /* two\nlines */ nop; ret\n.ascii \"a#b;c\"\n";
        assert_eq!(
            texts(source, InstructionSet::X86_64, AssemblySyntax::Gnu),
            [
                "S:movl $1, %eax",
                "C:# one",
                "C:/* two\nlines */",
                "S:nop",
                "S:ret",
                "S:.ascii \"a#b;c\"",
            ]
        );
    }

    #[test]
    fn an_arm_immediate_is_not_a_comment() {
        let source = "# 1 \"t.c\"\n\tmov r0, #4 @ four\n";
        assert_eq!(
            texts(source, InstructionSet::ARM, AssemblySyntax::Gnu),
            ["C:# 1 \"t.c\"", "S:mov r0, #4", "C:@ four"]
        );
    }

    #[test]
    fn a_quoted_marker_is_text() {
        let source = "db ';', 'a#b' ; note\n";
        assert_eq!(
            texts(source, InstructionSet::X86, AssemblySyntax::Nasm),
            ["S:db ';', 'a#b'", "C:; note"]
        );
        let source = "movb $';', %al # semicolon\n";
        assert_eq!(
            texts(source, InstructionSet::X86_64, AssemblySyntax::Gnu),
            ["S:movb $';', %al", "C:# semicolon"]
        );
    }

    #[test]
    fn a_hash_after_a_block_comment_that_ends_a_line_starts_a_comment() {
        let source = "mov r0, #1 /*\n*/# note\n";
        assert_eq!(
            texts(source, InstructionSet::ARM, AssemblySyntax::Gnu),
            ["S:mov r0, #1", "C:/*\n*/", "C:# note"]
        );
    }

    #[test]
    fn intel_syntax_separates_statements_with_semicolons() {
        let source = "mov eax, 1; ret # done\n";
        assert_eq!(
            texts(source, InstructionSet::X86_64, AssemblySyntax::Intel),
            ["S:mov eax, 1", "S:ret", "C:# done"]
        );
    }

    #[test]
    fn webassembly_comments_are_cut_out_of_the_line() {
        let source = "i32.const 1 ;; one\nbr_if 0 (;@1;)\n";
        assert_eq!(
            texts(source, InstructionSet::WASM32, AssemblySyntax::Wat),
            ["S:i32.const 1", "C:;; one", "S:br_if 0", "C:(;@1;)"]
        );
    }

    #[test]
    fn webassembly_comments_nest_and_c_comments_do_not() {
        let source = "i32.const 1 (; a (; b ;) c ;)\ni32.add\n";
        assert_eq!(
            texts(source, InstructionSet::WASM32, AssemblySyntax::Wat),
            ["S:i32.const 1", "C:(; a (; b ;) c ;)", "S:i32.add"]
        );
        let source = "nop /* a /* b */ ret\n";
        assert_eq!(
            texts(source, InstructionSet::X86_64, AssemblySyntax::Gnu),
            ["S:nop", "C:/* a /* b */", "S:ret"]
        );
    }

    #[test]
    fn a_ptx_declaration_runs_over_lines_and_braces_stand_alone() {
        let source = ".func (.param .b32 r) f(\n\t.param .b64 a,\n\t.param .b32 b\n)\n{\n\tret;\n}\n\
                      .entry k() {\n\tmov.v2.u32 {%r1, %r2}, {1, 2};\n}\n";
        assert_eq!(
            texts(source, "ptx".parse().unwrap(), AssemblySyntax::Gnu),
            [
                "S:.func (.param .b32 r) f(\n\t.param .b64 a,\n\t.param .b32 b\n)",
                "S:{",
                "S:ret",
                "S:}",
                "S:.entry k()",
                "S:{",
                "S:mov.v2.u32 {%r1, %r2}, {1, 2}",
                "S:}",
            ]
        );
    }

    #[test]
    fn a_comment_inside_a_ptx_declaration_does_not_end_it() {
        let source = ".entry k(\n .param .u64 x, // input\n /* y */ .param .u32 y\n)\n{\n}\n";
        assert_eq!(
            texts(source, "ptx".parse().unwrap(), AssemblySyntax::Gnu),
            [
                "S:.entry k(\n .param .u64 x, // input\n /* y */ .param .u32 y\n)",
                "C:// input",
                "C:/* y */",
                "S:{",
                "S:}",
            ]
        );
    }

    #[test]
    fn nasm_has_no_separator() {
        let source = "mov eax, 1 ; a; b\n";
        assert_eq!(
            texts(source, InstructionSet::X86, AssemblySyntax::Nasm),
            ["S:mov eax, 1", "C:; a; b"]
        );
    }
}
