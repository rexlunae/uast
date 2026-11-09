//! Finding the formulas in prose.

use std::ops::Range;

use uast_core::{MathVariant, OperatorClass, Tree};
use uast_natural_language::Embedder;

use crate::{LatexReader, LatexSymbol, OperatorDictionary, UnicodeMathReader};

/// Finds the formulas written in prose and reads each one into a `math`
/// layout tree, for [`DiscourseParser::parse_embedding`]: a sentence that
/// states an equation then holds the equation's tree.
///
/// Two kinds of formula are found:
///
/// - **TeX**, between `$…$`, `$$…$$`, `\(…\)` or `\[…\]`, read with
///   [`LatexReader`] (the delimiters are tokens of the formula). An escaped
///   `\$` is not a delimiter, and as in Pandoc a `$` opens only before a
///   visible character and closes only after one and not before a digit, so
///   prices (`$5 and $10`) stay words.
/// - **Plain Unicode**, a run of math-like words with at least one character
///   that only mathematics uses (`x² + y² = 1`, `∀ε>0 ∃δ>0`), or a relation
///   between operands in ASCII (`x = 2`), read with [`UnicodeMathReader`].
///   Words of more than one letter end a run unless they name a function
///   (`sin`, `log`), and punctuation that ends the sentence is left out.
///
/// ```
/// use uast_core::{LanguageTag, MathNode};
/// use uast_math::FormulaEmbedder;
/// use uast_natural_language::DiscourseParser;
///
/// let source = "The circle is $x^2 + y^2 = 1$. Its area is πr².";
/// let english: LanguageTag = "en".parse().unwrap();
/// let tree = DiscourseParser::parse_embedding(source, &english, &FormulaEmbedder).unwrap();
/// let formulas: Vec<&str> = tree
///     .pre_order_ids()
///     .into_iter()
///     .filter(|&id| MathNode::from_type(tree.node(id).node_type) == Some(MathNode::Formula))
///     .map(|id| {
///         let span = tree.node(id).span;
///         &source[span.start as usize..span.end as usize]
///     })
///     .collect();
/// assert_eq!(formulas, ["$x^2 + y^2 = 1$", "πr²"]);
/// ```
///
/// [`DiscourseParser::parse_embedding`]: uast_natural_language::DiscourseParser::parse_embedding
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FormulaEmbedder;

impl Embedder for FormulaEmbedder {
    fn find(&self, source: &str) -> Vec<Range<usize>> {
        let tex = tex_formulas(source);
        let mut formulas = tex.clone();
        formulas.extend(unicode_formulas(source, &tex));
        formulas.sort_by_key(|formula| formula.start);
        formulas
    }

    fn read(&self, text: &str) -> Option<Tree> {
        let tex = ["$", "\\(", "\\["]
            .iter()
            .any(|delimiter| text.starts_with(delimiter));
        if tex {
            LatexReader::parse(text).ok()
        } else {
            UnicodeMathReader::parse(text).ok()
        }
    }
}

/// The TeX formulas of `source`, delimiters included.
fn tex_formulas(source: &str) -> Vec<Range<usize>> {
    let bytes = source.as_bytes();
    let mut formulas = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let escaped = escaped(source, at);
        let rest = &source[at..];
        let found = if escaped {
            None
        } else if rest.starts_with("$$") {
            find_closing(source, at + 2, "$$").map(|end| end + 2)
        } else if rest.starts_with("\\[") {
            find_closing(source, at + 2, "\\]").map(|end| end + 2)
        } else if rest.starts_with("\\(") {
            find_closing(source, at + 2, "\\)").map(|end| end + 2)
        } else if rest.starts_with('$') {
            inline_dollar(source, at)
        } else {
            None
        };
        match found {
            Some(end) => {
                formulas.push(at..end);
                at = end;
            }
            None => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    formulas
}

/// Whether the byte at `at` follows an odd run of backslashes.
fn escaped(source: &str, at: usize) -> bool {
    source.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|&&byte| byte == b'\\')
        .count()
        % 2
        == 1
}

/// Where the next unescaped `close` from `from` starts.
fn find_closing(source: &str, from: usize, close: &str) -> Option<usize> {
    let mut at = from;
    while let Some(offset) = source[at..].find(close) {
        let position = at + offset;
        // A closer whose first character is escaped is not a closer: `\$`,
        // and `\\)` (an escaped backslash before a parenthesis) alike.
        if !escaped(source, position) {
            return Some(position);
        }
        at = position + close.len();
    }
    None
}

/// The end of an inline `$…$` opening at `start`, by Pandoc's rules.
fn inline_dollar(source: &str, start: usize) -> Option<usize> {
    let after = source[start + 1..].chars().next()?;
    if after.is_whitespace() || after == '$' {
        return None;
    }
    let mut at = start + 1;
    while let Some(offset) = source[at..].find('$') {
        let position = at + offset;
        let before = source[..position].chars().next_back()?;
        let next = source[position + 1..].chars().next();
        if source[start + 1..position].contains("\n\n") {
            return None;
        }
        if escaped(source, position) {
            at = position + 1;
            continue;
        }
        // The first unescaped `$` decides: it closes the formula or this
        // `$` opens none, so a price ("$5 and $10") never reaches across
        // to the closer of a later formula.
        return (!before.is_whitespace() && !next.is_some_and(|next| next.is_ascii_digit()))
            .then_some(position + 1);
    }
    None
}

/// The runs of plain Unicode math in `source`, outside the TeX formulas.
fn unicode_formulas(source: &str, tex: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut formulas = Vec::new();
    // Words separated by spaces or tabs; a line break, a TeX formula or a
    // word that is not math-like ends a run.
    let mut run: Option<(usize, usize)> = None;
    let mut at = 0;
    let close = |run: Option<(usize, usize)>, formulas: &mut Vec<Range<usize>>| {
        if let Some((start, end)) = run
            && let Some(formula) = trimmed(source, start, end)
        {
            formulas.push(formula);
        }
    };
    while at < source.len() {
        if let Some(formula) = tex.iter().find(|formula| formula.start == at) {
            close(run.take(), &mut formulas);
            at = formula.end;
            continue;
        }
        let character = source[at..].chars().next().expect("a character");
        if character == ' ' || character == '\t' {
            at += 1;
            continue;
        }
        if character.is_whitespace() {
            close(run.take(), &mut formulas);
            at += character.len_utf8();
            continue;
        }
        let next_tex = tex
            .iter()
            .map(|formula| formula.start)
            .find(|&start| start > at)
            .unwrap_or(source.len());
        let end = source[at..]
            .find(|c: char| c.is_whitespace() || c == '$')
            .map_or(source.len(), |offset| at + offset)
            .min(next_tex)
            .max(at + character.len_utf8());
        let word = &source[at..end];
        if math_like(word) {
            run = Some((run.map_or(at, |(start, _)| start), end));
        } else {
            close(run.take(), &mut formulas);
        }
        at = end;
    }
    close(run, &mut formulas);
    formulas
}

/// A run with the punctuation that ends a sentence and unmatched brackets
/// taken off its ends, when what is left is a formula.
fn trimmed(source: &str, mut start: usize, mut end: usize) -> Option<Range<usize>> {
    loop {
        let text = &source[start..end];
        let last = text.chars().next_back()?;
        let first = text.chars().next()?;
        let (opens, closes) = text.chars().fold((0, 0), |(opens, closes), c| match c {
            '(' | '[' | '{' => (opens + 1, closes),
            ')' | ']' | '}' => (opens, closes + 1),
            _ => (opens, closes),
        });
        if matches!(last, '.' | ',' | ';' | ':' | '?')
            || (matches!(last, ')' | ']' | '}') && closes > opens)
        {
            end -= last.len_utf8();
        } else if matches!(first, '(' | '[' | '{') && opens > closes {
            start += first.len_utf8();
        } else {
            break;
        }
        if start >= end {
            return None;
        }
    }
    let text = source[start..end].trim();
    let start = start + (source[start..end].len() - source[start..end].trim_start().len());
    let end = start + text.len();
    is_formula(text).then_some(start..end)
}

/// Whether a run of math-like words is a formula: it has a character only
/// mathematics uses, or a relation in ASCII between two operands.
fn is_formula(text: &str) -> bool {
    if text.chars().any(only_mathematical) {
        return true;
    }
    let relation = text.find(['=', '<', '>']);
    relation.is_some_and(|at| {
        let before = text[..at].trim_end();
        let after = text[at + 1..]
            .trim_start_matches(['=', '<', '>'])
            .trim_start();
        before
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
            && after
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '-')
    })
}

/// Whether a word can be part of a formula: digits, operators, brackets,
/// mathematical characters, single letters, and function names.
fn math_like(word: &str) -> bool {
    if !word
        .chars()
        .any(|c| c.is_alphanumeric() || only_mathematical(c) || "=<>+".contains(c))
    {
        return false;
    }
    let allowed = word.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || "+-*/=<>^_|!()[]{}.,:'".contains(c)
            || only_mathematical(c)
            || is_greek(c)
    });
    if !allowed {
        return false;
    }
    // A run of letters of one script is one letter, or a function's name
    // (`πr` is two letters, `και` a Greek word), unless the word has other
    // mathematics in it, where letters side by side are a product (`2ab`).
    let mathematical = word
        .chars()
        .any(|c| c.is_ascii_digit() || "+-*/=<>^_|!".contains(c) || only_mathematical(c));
    let mut letters = String::new();
    for c in word.chars().chain(std::iter::once(' ')) {
        let same_script = letters
            .chars()
            .next()
            .is_none_or(|first| is_greek(first) == is_greek(c));
        if (c.is_ascii_alphabetic() || is_greek(c)) && same_script {
            letters.push(c);
            continue;
        }
        if letters.chars().count() > 1
            && !FUNCTIONS.contains(&letters.as_str())
            && !(mathematical && letters.is_ascii())
        {
            return false;
        }
        letters.clear();
        if c.is_ascii_alphabetic() || is_greek(c) {
            letters.push(c);
        }
    }
    true
}

/// The names of functions written in words inside formulas.
const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "log", "ln", "lg", "exp", "lim", "max", "min", "sup", "inf", "gcd", "lcm", "det", "mod", "dim",
    "ker", "deg", "arg", "tr",
];

fn is_greek(c: char) -> bool {
    matches!(c, 'Α'..='Ω' | 'α'..='ω' | 'ϑ' | 'ϕ' | 'ϵ' | 'ϱ' | 'ϖ')
}

/// Whether a character is one only mathematics writes: an operator,
/// relation or symbol outside ASCII, a mathematical letter or digit, or a
/// superscript or subscript.
fn only_mathematical(c: char) -> bool {
    // Greek letters are words in Greek prose, so they are operands but not
    // evidence of a formula.
    if c.is_ascii() || is_greek(c) {
        return false;
    }
    if matches!(c, '·' | '†' | '‡' | '…' | '°' | '‘' | '’' | '“' | '”') {
        return false;
    }
    if is_script(c) || MathVariant::fold(c).is_some() || LatexSymbol::names_identifier(c) {
        return true;
    }
    matches!(
        OperatorDictionary::class_of(c),
        Some(
            OperatorClass::Relation
                | OperatorClass::Binary
                | OperatorClass::Large
                | OperatorClass::Prefix
                | OperatorClass::Fence
        )
    ) || matches!(c, '′' | '″' | '‴' | '⁗' | '⌊' | '⌋' | '⌈' | '⌉' | '⟨' | '⟩')
}

/// A superscript or subscript character.
fn is_script(c: char) -> bool {
    matches!(
        c,
        '⁰' | '¹' | '²' | '³' | '⁴'..='⁹' | '⁺' | '⁻' | '⁼' | '⁽' | '⁾' | 'ⁿ' | 'ⁱ' | '₀'..='₉'
            | '₊' | '₋' | '₌' | '₍' | '₎' | 'ₐ'..='ₜ'
    )
}
