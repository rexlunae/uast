//! Reading LaTeX math mode into the math dialect.

mod atom;
mod parser;
mod piece;
mod stop;

use serde::{Deserialize, Serialize};
use uast_core::{MathDisplay, MathNode, TokenKind, Tree, TreeError};

use crate::layout_builder::text;
use atom::Atom;
use parser::Parser;
pub(crate) use parser::is_integral;
use piece::Piece;
use stop::Stop;

/// Reads a formula written in LaTeX math mode into a `math` layout tree:
/// `Root { language: code:latex } › Formula { display } › …`.
///
/// The tree is lossless: every byte of the source is in exactly one leaf, and
/// the commands and braces that build a structure are `Token` children of it.
/// Math mode as `amsmath` writes it is covered — groups, scripts and primes,
/// `\frac` and `\binom`, `\sqrt[n]`, `\left…\middle…\right` and sized
/// delimiters, the matrix, `cases`, `aligned` and `array` environments, big
/// operators and `\limits`, `\operatorname`, font commands, accents,
/// `\overset`, `\text`, spacing, `\not`, and the symbol commands of
/// [`LatexSymbol`]. A formula may be wrapped in `$…$`, `$$…$$`, `\(…\)` or
/// `\[…\]`; the delimiters are tokens and decide `display`.
///
/// Reading is total. Input that is not math mode — an unknown command, a stray
/// `}`, a `&` outside a table, a missing argument — becomes an `Error` node over
/// its span, and the rest of the formula is still read.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatexReader;

impl LatexReader {
    /// The wire form of the language a LaTeX formula's root names.
    pub const LANGUAGE: &'static str = "code:latex";

    /// Reads `source` into a layout tree.
    pub fn parse(source: &str) -> Result<Tree, TreeError> {
        let mut parser = Parser::new(source);
        let mut children = Vec::new();
        let (display, inner) = delimiters(source);
        let (start, end) = inner;
        if start > 0 {
            // White space before an opening delimiter, then the delimiter.
            let open = source[..start].trim_start();
            let leading = start - open.len();
            if leading > 0 {
                children.push(parser.out.token(TokenKind::Whitespace, 0, leading)?);
            }
            children.push(parser.out.token(TokenKind::Symbol, leading, start)?);
        }
        parser.position = start;
        parser.end = end;
        children.extend(parser.items(Stop::End)?);
        if end < source.len() {
            let close = source[end..].trim_end();
            children.push(
                parser
                    .out
                    .token(TokenKind::Symbol, end, end + close.len())?,
            );
            if end + close.len() < source.len() {
                children.push(parser.out.token(
                    TokenKind::Whitespace,
                    end + close.len(),
                    source.len(),
                )?);
            }
        }
        let formula = parser.out.node(
            MathNode::Formula,
            0,
            source.len(),
            vec![("display".into(), text(display.name()))],
            &children,
        )?;
        parser.out.finish(formula, source.len(), Self::LANGUAGE)
    }
}

/// The display a formula's delimiters give it, and the byte range inside them.
/// A formula with no delimiters is inline and is all content.
fn delimiters(source: &str) -> (MathDisplay, (usize, usize)) {
    let trimmed = source.trim();
    let leading = source.len() - source.trim_start().len();
    for (open, close, display) in [
        ("$$", "$$", MathDisplay::Block),
        ("\\[", "\\]", MathDisplay::Block),
        ("\\(", "\\)", MathDisplay::Inline),
        ("$", "$", MathDisplay::Inline),
    ] {
        if trimmed.len() >= open.len() + close.len()
            && trimmed.starts_with(open)
            && trimmed.ends_with(close)
            && !escaped(&trimmed[open.len()..trimmed.len() - close.len()])
        {
            let start = leading + open.len();
            let end = leading + trimmed.len() - close.len();
            return (display, (start, end));
        }
    }
    (MathDisplay::Inline, (0, source.len()))
}

/// Whether the closing delimiter after `inner` is not one: an odd run of
/// backslashes before it makes `$` into `\$`, and takes the backslash of `\)`
/// or `\]` into a `\\` line break.
fn escaped(inner: &str) -> bool {
    inner
        .bytes()
        .rev()
        .take_while(|&byte| byte == b'\\')
        .count()
        % 2
        == 1
}
