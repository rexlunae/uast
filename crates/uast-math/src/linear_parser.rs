//! The parser the linear notations share: lexemes in, a layout tree out.

mod expression;
mod parser;

use uast_core::{MathDisplay, MathNode, Tree, TreeError};

use crate::layout_builder::{LayoutBuilder, text};
use crate::{Lexeme, LexemeKind, LinearNotation};
use expression::Expression;
use parser::Parser;

/// Parses the lexemes of a linear notation into a `math` layout tree whose
/// root names the notation's language.
///
/// The grammar is the one UnicodeMath and AsciiMath share: a row is a sequence
/// of items; an item is a script expression, or two of them around `/` (a
/// fraction); a script expression is a simple expression with `^`, `_`,
/// superscript and subscript characters and primes after it; a simple
/// expression is a leaf, a bracketed group, or a prefix construct with its
/// operands. Brackets around an operand of `/`, `^`, `_` or a prefix construct
/// only group, so they are tokens of a `Row` (`(a+b)/2` divides `a+b`);
/// elsewhere they are seen, so they are the fences of a `Fenced`.
pub(crate) fn parse(
    source: &str,
    lexemes: &[Lexeme],
    notation: LinearNotation,
) -> Result<Tree, TreeError> {
    let mut parser = Parser {
        lexemes,
        index: 0,
        out: LayoutBuilder::new(),
        operand: false,
        partner: partners(lexemes),
        notation,
    };
    let children = parser.row(lexemes.len())?;
    let formula = parser.out.node(
        MathNode::Formula,
        0,
        source.len(),
        vec![("display".into(), text(MathDisplay::Inline.name()))],
        &children,
    )?;
    parser
        .out
        .finish(formula, source.len(), notation.language())
}

/// For each bracket, the index of the bracket that matches it. A closing
/// bracket matches the nearest open one whatever its shape, because an
/// interval is written `(a, b]`. A fence matches the next fence of the same
/// value at the same depth.
fn partners(lexemes: &[Lexeme]) -> Vec<Option<usize>> {
    let mut partner = vec![None; lexemes.len()];
    let mut opens: Vec<usize> = Vec::new();
    // For each open depth, the fences waiting for their match.
    let mut fences: Vec<Vec<usize>> = vec![Vec::new()];
    for (index, lexeme) in lexemes.iter().enumerate() {
        match &lexeme.kind {
            LexemeKind::Open { .. } => {
                opens.push(index);
                fences.push(Vec::new());
            }
            LexemeKind::Close { .. } => {
                if let Some(open) = opens.pop() {
                    partner[open] = Some(index);
                    partner[index] = Some(open);
                    fences.pop();
                }
            }
            LexemeKind::Fence { value } => {
                let waiting = fences.last_mut().expect("a depth");
                let found = waiting.iter().rposition(|&other| {
                    matches!(&lexemes[other].kind, LexemeKind::Fence { value: v } if v == value)
                });
                match found {
                    Some(position) => {
                        let open = waiting.remove(position);
                        waiting.truncate(position);
                        partner[open] = Some(index);
                        partner[index] = Some(open);
                    }
                    None => waiting.push(index),
                }
            }
            _ => {}
        }
    }
    partner
}
