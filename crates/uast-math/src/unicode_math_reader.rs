//! Reading plain Unicode math and UnicodeMath into the math dialect.

use serde::{Deserialize, Serialize};
use uast_core::{MathNode, MathVariant, OperatorClass, TableKind, Tree, TreeError};

use crate::{
    LatexSymbol, Lexeme, LexemeKind, LinearNotation, OperatorDictionary, SymbolRole, linear_parser,
};

/// Reads a formula written in plain Unicode — as it appears in prose, code
/// comments and chat (`x² + y² = 1`, `∀ε>0 ∃δ>0`, `√(a²+b²)`) — or in
/// UnicodeMath, the linear format of Unicode Technical Note 28 that Word uses
/// (`a/b`, `x^(n+1)`, `∑_(i=1)^n`, `■(a&b@c&d)`), into a `math` layout tree
/// rooted at `code:unicodemath`.
///
/// Plain Unicode is UnicodeMath without the build-up operators, so one reader
/// serves both. Superscript and subscript characters (`²`, `ⁿ`, `₀`, `ᵢ`) are
/// scripts; mathematical alphanumerics (`𝑥`, `ℝ`) are letters with their style;
/// a run of ASCII letters that names a function (`sin`, `lim`) is the function,
/// and any other run is one identifier per letter, since `xy` is two variables.
/// Brackets around an operand of `/`, `^` or `_` only group.
///
/// Reading is total: a character the notation does not define is an `Error`
/// over its span.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnicodeMathReader;

impl UnicodeMathReader {
    /// The wire form of the language a UnicodeMath formula's root names.
    pub const LANGUAGE: &'static str = "code:unicodemath";

    /// Reads `source` into a layout tree.
    pub fn parse(source: &str) -> Result<Tree, TreeError> {
        linear_parser::parse(
            source,
            &lex(source),
            Self::LANGUAGE,
            LinearNotation::UnicodeMath,
        )
    }
}

fn lex(source: &str) -> Vec<Lexeme> {
    let mut lexemes = Vec::new();
    let mut characters = source.char_indices().peekable();
    while let Some((start, character)) = characters.next() {
        let mut end = start + character.len_utf8();
        let kind = if character.is_whitespace() {
            while let Some(&(at, next)) = characters.peek() {
                if !next.is_whitespace() {
                    break;
                }
                end = at + next.len_utf8();
                characters.next();
            }
            LexemeKind::Space
        } else if character.is_ascii_digit()
            || (character == '.' && source[end..].starts_with(|c: char| c.is_ascii_digit()))
        {
            while let Some(&(at, next)) = characters.peek() {
                let decimal = next == '.'
                    && source[at + 1..].starts_with(|c: char| c.is_ascii_digit())
                    && !source[start..at].contains('.');
                if !next.is_ascii_digit() && !decimal {
                    break;
                }
                end = at + next.len_utf8();
                characters.next();
            }
            leaf(MathNode::Number, &source[start..end], None)
        } else if character.is_ascii_alphabetic() {
            let mut run_end = end;
            let mut lookahead = characters.clone();
            while let Some(&(at, next)) = lookahead.peek() {
                if !next.is_ascii_alphabetic() {
                    break;
                }
                run_end = at + 1;
                lookahead.next();
            }
            match function(&source[start..run_end]) {
                Some(kind) => {
                    end = run_end;
                    characters = lookahead;
                    kind
                }
                None => leaf(MathNode::Identifier, &source[start..end], None),
            }
        } else if let Some(value) = superscript(character) {
            LexemeKind::Superscript {
                value: value.to_string(),
            }
        } else if let Some(value) = subscript(character) {
            LexemeKind::Subscript {
                value: value.to_string(),
            }
        } else if let Some((base, variant)) = MathVariant::fold(character) {
            let kind = if base.is_ascii_digit() {
                MathNode::Number
            } else {
                MathNode::Identifier
            };
            leaf(kind, &base.to_string(), Some(variant))
        } else {
            match character {
                '^' => LexemeKind::Sup,
                '_' => LexemeKind::Sub,
                '/' => LexemeKind::Over,
                '\'' | '′' | '″' | '‴' | '⁗' => LexemeKind::Prime {
                    value: if character == '\'' {
                        "′".into()
                    } else {
                        character.to_string()
                    },
                },
                '√' => LexemeKind::Root { index: None },
                '∛' => LexemeKind::Root {
                    index: Some("3".into()),
                },
                '∜' => LexemeKind::Root {
                    index: Some("4".into()),
                },
                '■' => LexemeKind::Table {
                    kind: TableKind::Matrix,
                },
                '█' => LexemeKind::Table {
                    kind: TableKind::Aligned,
                },
                '@' => LexemeKind::RowSeparator,
                '&' => LexemeKind::CellSeparator,
                '〖' => LexemeKind::Open {
                    value: String::new(),
                    visible: false,
                },
                '〗' => LexemeKind::Close {
                    value: String::new(),
                    visible: false,
                },
                '"' => {
                    // Text runs to the closing quote.
                    let mut text_end = None;
                    for (at, next) in characters.by_ref() {
                        if next == '"' {
                            text_end = Some(at);
                            end = at + 1;
                            break;
                        }
                        end = at + next.len_utf8();
                    }
                    let inner_end = text_end.unwrap_or(end);
                    leaf(MathNode::Text, &source[start + 1..inner_end], None)
                }
                _ => operator(character),
            }
        };
        lexemes.push(Lexeme::new(start, end, kind));
    }
    lexemes
}

fn leaf(kind: MathNode, value: &str, variant: Option<MathVariant>) -> LexemeKind {
    LexemeKind::Leaf {
        kind,
        value: value.to_string(),
        variant,
    }
}

/// A character that is not syntax: an operator, a bracket, or a letter.
pub(crate) fn operator(character: char) -> LexemeKind {
    let value = character.to_string();
    if LatexSymbol::names_identifier(character) {
        return leaf(MathNode::Identifier, &value, None);
    }
    match OperatorDictionary::class_of(character) {
        Some(OperatorClass::Open) => LexemeKind::Open {
            value,
            visible: true,
        },
        Some(OperatorClass::Close) => LexemeKind::Close {
            value,
            visible: true,
        },
        Some(OperatorClass::Fence) => LexemeKind::Fence { value },
        Some(class) => LexemeKind::Operator { value, class },
        None if character.is_alphabetic() => leaf(MathNode::Identifier, &value, None),
        None if character.is_numeric() => leaf(MathNode::Number, &value, None),
        None if character.is_control() => LexemeKind::Unknown,
        None => LexemeKind::Operator {
            value,
            class: OperatorClass::Ordinary,
        },
    }
}

/// The function a run of letters names, if it names one.
pub(crate) fn function(run: &str) -> Option<LexemeKind> {
    let symbol = LatexSymbol::lookup(run)?;
    let limits = match symbol.role() {
        SymbolRole::Function => false,
        SymbolRole::LimitFunction => true,
        _ => return None,
    };
    Some(LexemeKind::Function {
        name: run.to_string(),
        limits,
    })
}

/// The character a superscript character raises.
fn superscript(character: char) -> Option<char> {
    Some(match character {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁺' => '+',
        '⁻' => '−',
        '⁼' => '=',
        '⁽' => '(',
        '⁾' => ')',
        'ⁿ' => 'n',
        'ⁱ' => 'i',
        'ᵃ' => 'a',
        'ᵇ' => 'b',
        'ᶜ' => 'c',
        'ᵈ' => 'd',
        'ᵉ' => 'e',
        'ᶠ' => 'f',
        'ᵍ' => 'g',
        'ʰ' => 'h',
        'ʲ' => 'j',
        'ᵏ' => 'k',
        'ˡ' => 'l',
        'ᵐ' => 'm',
        'ᵒ' => 'o',
        'ᵖ' => 'p',
        'ʳ' => 'r',
        'ˢ' => 's',
        'ᵗ' => 't',
        'ᵘ' => 'u',
        'ᵛ' => 'v',
        'ʷ' => 'w',
        'ˣ' => 'x',
        'ʸ' => 'y',
        'ᶻ' => 'z',
        'ᵀ' => 'T',
        _ => return None,
    })
}

/// The character a subscript character lowers.
fn subscript(character: char) -> Option<char> {
    Some(match character {
        '₀' => '0',
        '₁' => '1',
        '₂' => '2',
        '₃' => '3',
        '₄' => '4',
        '₅' => '5',
        '₆' => '6',
        '₇' => '7',
        '₈' => '8',
        '₉' => '9',
        '₊' => '+',
        '₋' => '−',
        '₌' => '=',
        '₍' => '(',
        '₎' => ')',
        'ₐ' => 'a',
        'ₑ' => 'e',
        'ₒ' => 'o',
        'ₓ' => 'x',
        'ₕ' => 'h',
        'ₖ' => 'k',
        'ₗ' => 'l',
        'ₘ' => 'm',
        'ₙ' => 'n',
        'ₚ' => 'p',
        'ₛ' => 's',
        'ₜ' => 't',
        'ᵢ' => 'i',
        'ⱼ' => 'j',
        'ᵣ' => 'r',
        'ᵤ' => 'u',
        'ᵥ' => 'v',
        'ᵦ' => 'β',
        'ᵧ' => 'γ',
        'ᵨ' => 'ρ',
        'ᵩ' => 'φ',
        'ᵪ' => 'χ',
        _ => return None,
    })
}
