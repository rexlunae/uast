//! Reading LaTeX math mode into the math dialect.

use serde::{Deserialize, Serialize};
use uast_core::{
    AttributeValue, LimitPosition, MathDisplay, MathNode, MathVariant, NodeId, OperatorClass,
    OperatorForm, ScriptPosition, TableKind, TokenKind, Tree, TreeError,
};

use crate::layout_builder::{Attributes, LayoutBuilder, text};
use crate::{LatexSymbol, OperatorDictionary, SymbolRole};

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
            && !trimmed.ends_with(&format!("\\{close}"))
        {
            let start = leading + open.len();
            let end = leading + trimmed.len() - close.len();
            return (display, (start, end));
        }
    }
    (MathDisplay::Inline, (0, source.len()))
}

/// Where a run of items ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// The end of the formula.
    End,
    /// A closing brace.
    Brace,
    /// The `]` that closes a radical's index.
    Bracket,
    /// `\right`.
    Right,
    /// The end of a table cell: `&`, `\\` or `\end`.
    Cell,
    /// `\end`.
    Environment,
}

/// What reading one atom produced.
#[derive(Debug, Clone, Copy)]
enum Piece {
    /// Something scripts may attach to.
    Atom(Atom),
    /// A token or an error that takes no scripts; `true` when it is a `Token`.
    Plain(NodeId, bool),
}

#[derive(Debug, Clone, Copy)]
struct Atom {
    id: NodeId,
    start: usize,
    /// Whether scripts attach as limits under and over it (`\sum`, `\lim`).
    limits: bool,
    /// Whether an operand has just been read, so a following `-` is infix.
    operand: bool,
}

struct Parser<'a> {
    source: &'a str,
    position: usize,
    end: usize,
    out: LayoutBuilder,
    /// Whether the last item of the current row was an operand.
    operand: bool,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
            end: source.len(),
            out: LayoutBuilder::new(),
            operand: false,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.position..self.end]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// The name of the command at `at` (which holds a backslash) and where it
    /// ends: a run of ASCII letters, or one other character.
    fn command_at(&self, at: usize) -> (&'a str, usize) {
        let after = at + 1;
        let tail = &self.source[after.min(self.end)..self.end];
        let letters = tail
            .bytes()
            .take_while(|byte| byte.is_ascii_alphabetic())
            .count();
        if letters > 0 {
            return (&tail[..letters], after + letters);
        }
        match tail.chars().next() {
            Some(character) => (&tail[..character.len_utf8()], after + character.len_utf8()),
            None => ("", after),
        }
    }

    fn command_is_at(&self, at: usize, name: &str) -> bool {
        self.source[at..self.end].starts_with('\\') && self.command_at(at).0 == name
    }

    fn command_is(&self, name: &str) -> bool {
        self.command_is_at(self.position, name)
    }

    /// The position after any white space and comments from `at`.
    fn after_trivia(&self, mut at: usize) -> usize {
        loop {
            let tail = &self.source[at..self.end];
            let space = tail.len() - tail.trim_start().len();
            at += space;
            if self.source[at..self.end].starts_with('%') {
                at += comment_length(&self.source[at..self.end]);
            } else if space == 0 {
                return at;
            }
        }
    }

    /// Reads white space and comments into tokens.
    fn trivia(&mut self, out: &mut Vec<NodeId>) -> Result<(), TreeError> {
        loop {
            let rest = self.rest();
            let space = rest.len() - rest.trim_start().len();
            if space > 0 {
                out.push(self.out.token(
                    TokenKind::Whitespace,
                    self.position,
                    self.position + space,
                )?);
                self.position += space;
            } else if rest.starts_with('%') {
                let length = comment_length(rest);
                out.push(self.out.token(
                    TokenKind::Comment,
                    self.position,
                    self.position + length,
                )?);
                self.position += length;
            } else {
                return Ok(());
            }
        }
    }

    /// A token over the next `length` bytes.
    fn take(&mut self, kind: TokenKind, length: usize) -> Result<NodeId, TreeError> {
        let start = self.position;
        self.position += length;
        self.out.token(kind, start, self.position)
    }

    fn at_stop(&self, stop: Stop) -> bool {
        let rest = self.rest();
        if rest.is_empty() {
            return true;
        }
        match stop {
            Stop::End => false,
            Stop::Brace => rest.starts_with('}'),
            Stop::Bracket => rest.starts_with(']') || rest.starts_with('}'),
            Stop::Right => rest.starts_with('}') || self.command_is("right"),
            Stop::Cell => {
                rest.starts_with('}')
                    || rest.starts_with('&')
                    || rest.starts_with("\\\\")
                    || self.command_is("end")
            }
            Stop::Environment => rest.starts_with('}') || self.command_is("end"),
        }
    }

    /// The items of one row, up to `stop`.
    fn items(&mut self, stop: Stop) -> Result<Vec<NodeId>, TreeError> {
        let saved = self.operand;
        self.operand = false;
        let mut out = Vec::new();
        loop {
            self.trivia(&mut out)?;
            if self.at_stop(stop) {
                break;
            }
            let before = self.position;
            match self.atom(false)? {
                Piece::Atom(atom) => {
                    let node = self.scripts(atom)?;
                    out.push(node);
                }
                Piece::Plain(id, _) => out.push(id),
            }
            if self.position == before {
                // Nothing a reader knows starts here; keep one character as an
                // error so reading always advances.
                let length = self.peek().map_or(1, char::len_utf8);
                let token = self.take(TokenKind::Other, length)?;
                out.push(
                    self.out
                        .error(before, self.position, "unexpected input", &[token])?,
                );
            }
        }
        self.operand = saved;
        Ok(out)
    }

    /// Scripts, primes and `\limits` after an atom, if any follow it.
    fn scripts(&mut self, atom: Atom) -> Result<NodeId, TreeError> {
        let mut children = vec![atom.id];
        let mut limits = atom.limits;
        let mut order: Vec<ScriptPosition> = Vec::new();
        loop {
            let next = self.after_trivia(self.position);
            let rest = &self.source[next..self.end];
            let has = |position| order.contains(&position);
            if self.command_is_at(next, "limits") || self.command_is_at(next, "nolimits") {
                limits = self.command_is_at(next, "limits");
                self.trivia(&mut children)?;
                children.push(self.take(TokenKind::Other, command_length(rest))?);
            } else if rest.starts_with('^') && !has(ScriptPosition::Sup) {
                self.trivia(&mut children)?;
                children.push(self.take(TokenKind::Symbol, 1)?);
                self.trivia(&mut children)?;
                children.push(self.argument()?);
                order.push(ScriptPosition::Sup);
            } else if rest.starts_with('_') && !has(ScriptPosition::Sub) {
                self.trivia(&mut children)?;
                children.push(self.take(TokenKind::Symbol, 1)?);
                self.trivia(&mut children)?;
                children.push(self.argument()?);
                order.push(ScriptPosition::Sub);
            } else if rest.starts_with('\'') && !has(ScriptPosition::Sup) {
                self.trivia(&mut children)?;
                children.push(self.primes()?);
                order.push(ScriptPosition::Sup);
            } else {
                break;
            }
        }
        self.operand = atom.operand;
        if order.is_empty() {
            if children.len() == 1 {
                return Ok(atom.id);
            }
            return self.out.node(
                MathNode::Row,
                atom.start,
                self.position,
                Vec::new(),
                &children,
            );
        }
        self.operand = true;
        let both = order.len() == 2;
        let sub_first = order[0] == ScriptPosition::Sub;
        if limits {
            let position = match (both, sub_first) {
                (true, true) => LimitPosition::UnderOver,
                (true, false) => LimitPosition::OverUnder,
                (false, true) => LimitPosition::Under,
                (false, false) => LimitPosition::Over,
            };
            return self.out.node(
                MathNode::UnderOver,
                atom.start,
                self.position,
                vec![
                    ("position".into(), text(position.name())),
                    ("accent".into(), AttributeValue::Flag(false)),
                ],
                &children,
            );
        }
        let position = match (both, sub_first) {
            (true, true) => ScriptPosition::SubSup,
            (true, false) => ScriptPosition::SupSub,
            (false, true) => ScriptPosition::Sub,
            (false, false) => ScriptPosition::Sup,
        };
        self.out.node(
            MathNode::Script,
            atom.start,
            self.position,
            vec![("position".into(), text(position.name()))],
            &children,
        )
    }

    /// A run of `'` as one prime operator; a superscript after it joins it
    /// (`f'^2` is `f` with `′2` over it).
    fn primes(&mut self) -> Result<NodeId, TreeError> {
        let start = self.position;
        let count = self
            .rest()
            .bytes()
            .take_while(|&byte| byte == b'\'')
            .count();
        let value = match count {
            1 => "′".to_string(),
            2 => "″".to_string(),
            3 => "‴".to_string(),
            4 => "⁗".to_string(),
            _ => "′".repeat(count),
        };
        self.position += count;
        let prime = self.out.operator(
            start,
            self.position,
            &value,
            OperatorClass::Ordinary,
            Some(OperatorForm::Postfix),
        )?;
        let next = self.after_trivia(self.position);
        if !self.source[next..self.end].starts_with('^') {
            return Ok(prime);
        }
        let mut children = vec![prime];
        self.trivia(&mut children)?;
        children.push(self.take(TokenKind::Symbol, 1)?);
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        self.out
            .node(MathNode::Row, start, self.position, Vec::new(), &children)
    }

    /// One argument of a command or script: a braced group, or a single
    /// character or command.
    fn argument(&mut self) -> Result<NodeId, TreeError> {
        let saved = self.operand;
        self.operand = false;
        let piece = match self.peek() {
            None | Some('}' | '&' | '^' | '_' | ']') => {
                self.operand = saved;
                return self
                    .out
                    .error(self.position, self.position, "missing argument", &[]);
            }
            _ => self.atom(true)?,
        };
        self.operand = saved;
        match piece {
            Piece::Atom(atom) => Ok(atom.id),
            Piece::Plain(id, false) => Ok(id),
            Piece::Plain(id, true) => {
                let start = self.position;
                self.out
                    .node(MathNode::Row, start, start, Vec::new(), &[id])
            }
        }
    }

    /// One atom. `single` reads one digit rather than a whole numeral, as an
    /// argument does (`\frac12`).
    fn atom(&mut self, single: bool) -> Result<Piece, TreeError> {
        let start = self.position;
        let Some(character) = self.peek() else {
            let id = self.out.error(start, start, "missing input", &[])?;
            return Ok(Piece::Plain(id, false));
        };
        match character {
            '{' => {
                let id = self.group()?;
                Ok(self.atom_of(id, start, false, true))
            }
            '}' | '&' | '#' => {
                let token = self.take(TokenKind::Symbol, 1)?;
                let message = match character {
                    '}' => "unmatched closing brace",
                    '&' => "alignment tab outside a table",
                    _ => "parameter character in math",
                };
                let id = self.out.error(start, self.position, message, &[token])?;
                Ok(Piece::Plain(id, false))
            }
            '^' | '_' | '\'' => {
                // A script with no base, as TeX allows at the start of a row.
                let id = self
                    .out
                    .node(MathNode::Row, start, start, Vec::new(), &[])?;
                Ok(self.atom_of(id, start, false, false))
            }
            '~' => {
                self.position += 1;
                let id = self.space(start, 6)?;
                Ok(Piece::Plain(id, false))
            }
            '\\' => self.command(),
            '0'..='9' => self.number(single),
            '.' if self.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) => {
                self.number(single)
            }
            _ => {
                self.position += character.len_utf8();
                self.character(start, character)
            }
        }
    }

    fn atom_of(&mut self, id: NodeId, start: usize, limits: bool, operand: bool) -> Piece {
        Piece::Atom(Atom {
            id,
            start,
            limits,
            operand,
        })
    }

    /// One character that is neither syntax nor a digit: a letter, a styled
    /// letter or digit, or an operator.
    fn character(&mut self, start: usize, character: char) -> Result<Piece, TreeError> {
        let end = self.position;
        if let Some((base, variant)) = MathVariant::fold(character) {
            let kind = if base.is_ascii_digit() {
                MathNode::Number
            } else {
                MathNode::Identifier
            };
            let id = self.out.leaf(
                kind,
                start,
                end,
                &base.to_string(),
                vec![("variant".into(), text(variant.name()))],
            )?;
            return Ok(self.atom_of(id, start, false, true));
        }
        if let Some(class) = OperatorDictionary::class_of(character) {
            return self.operator(start, end, &character.to_string(), class);
        }
        let kind = if character.is_numeric() {
            MathNode::Number
        } else if character.is_alphabetic() {
            MathNode::Identifier
        } else {
            return self.operator(start, end, &character.to_string(), OperatorClass::Ordinary);
        };
        let id = self
            .out
            .leaf(kind, start, end, &character.to_string(), Vec::new())?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// An operator leaf, with its form decided by whether an operand precedes it.
    fn operator(
        &mut self,
        start: usize,
        end: usize,
        value: &str,
        class: OperatorClass,
    ) -> Result<Piece, TreeError> {
        let form = match class {
            OperatorClass::Binary if self.operand => Some(OperatorForm::Infix),
            OperatorClass::Binary | OperatorClass::Prefix | OperatorClass::Large => {
                Some(OperatorForm::Prefix)
            }
            OperatorClass::Relation => Some(OperatorForm::Infix),
            _ => None,
        };
        let operand = match class {
            OperatorClass::Close | OperatorClass::Ordinary => true,
            // A fence opens when nothing precedes it and closes after an operand.
            OperatorClass::Fence => self.operand,
            _ => false,
        };
        let limits = class == OperatorClass::Large && !is_integral(value);
        let id = self.out.operator(start, end, value, class, form)?;
        Ok(self.atom_of(id, start, limits, operand))
    }

    fn number(&mut self, single: bool) -> Result<Piece, TreeError> {
        let start = self.position;
        let rest = self.rest();
        let length = if single {
            1
        } else {
            let whole = rest.bytes().take_while(u8::is_ascii_digit).count();
            let fraction = rest[whole..]
                .strip_prefix('.')
                .map(|tail| tail.bytes().take_while(u8::is_ascii_digit).count())
                .filter(|&digits| digits > 0)
                .map_or(0, |digits| digits + 1);
            whole + fraction
        };
        self.position += length;
        let value = &self.source[start..self.position];
        let id = self
            .out
            .leaf(MathNode::Number, start, self.position, value, Vec::new())?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// `{ … }` as a `Row`.
    fn group(&mut self) -> Result<NodeId, TreeError> {
        let start = self.position;
        let mut children = vec![self.take(TokenKind::Symbol, 1)?];
        children.extend(self.items(Stop::Brace)?);
        if self.rest().starts_with('}') {
            children.push(self.take(TokenKind::Symbol, 1)?);
        } else {
            children.push(self.out.error(
                self.position,
                self.position,
                "missing closing brace",
                &[],
            )?);
        }
        self.out
            .node(MathNode::Row, start, self.position, Vec::new(), &children)
    }

    fn space(&mut self, start: usize, width: i64) -> Result<NodeId, TreeError> {
        self.out.space(start, self.position, width)
    }

    fn command(&mut self) -> Result<Piece, TreeError> {
        let start = self.position;
        let (name, end) = self.command_at(start);
        let unknown = |parser: &mut Self, message: &str| -> Result<Piece, TreeError> {
            parser.position = end;
            let token = parser.out.token(TokenKind::Other, start, end)?;
            let id = parser.out.error(start, end, message, &[token])?;
            Ok(Piece::Plain(id, false))
        };
        if name.is_empty() {
            return unknown(self, "a backslash at the end of the formula");
        }
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            self.position = end;
            return match name {
                "," => self.space(start, 3).map(|id| Piece::Plain(id, false)),
                ":" | ">" => self.space(start, 4).map(|id| Piece::Plain(id, false)),
                ";" => self.space(start, 5).map(|id| Piece::Plain(id, false)),
                "!" => self.space(start, -3).map(|id| Piece::Plain(id, false)),
                " " | "\t" | "\n" => self.space(start, 6).map(|id| Piece::Plain(id, false)),
                "{" => self.operator(start, end, "{", OperatorClass::Open),
                "}" => self.operator(start, end, "}", OperatorClass::Close),
                "|" => self.operator(start, end, "‖", OperatorClass::Fence),
                "_" | "%" | "$" | "#" | "&" => {
                    self.operator(start, end, name, OperatorClass::Ordinary)
                }
                "\\" => {
                    let id = self.out.token(TokenKind::Other, start, end)?;
                    Ok(Piece::Plain(id, true))
                }
                _ => unknown(self, "unknown command"),
            };
        }
        match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => self.fraction(end, true),
            "binom" | "dbinom" | "tbinom" => self.fraction(end, false),
            "sqrt" => self.radical(end),
            "left" => self.fenced(end),
            "middle" => self.delimiter_command(end, Some(OperatorClass::Fence)),
            "big" | "Big" | "bigg" | "Bigg" => self.delimiter_command(end, None),
            "bigl" | "Bigl" | "biggl" | "Biggl" => {
                self.delimiter_command(end, Some(OperatorClass::Open))
            }
            "bigr" | "Bigr" | "biggr" | "Biggr" => {
                self.delimiter_command(end, Some(OperatorClass::Close))
            }
            "bigm" | "Bigm" | "biggm" | "Biggm" => {
                self.delimiter_command(end, Some(OperatorClass::Relation))
            }
            "begin" => self.environment(end),
            "right" => unknown(self, "\\right without \\left"),
            "end" => unknown(self, "\\end without \\begin"),
            "text" | "textrm" | "textit" | "textbf" | "textsf" | "texttt" | "textnormal"
            | "mbox" | "hbox" => self.text(end),
            "operatorname" => self.operatorname(end),
            "quad" => self.spacing(end, 18),
            "qquad" => self.spacing(end, 36),
            "enspace" => self.spacing(end, 9),
            "thinspace" => self.spacing(end, 3),
            "medspace" => self.spacing(end, 4),
            "thickspace" => self.spacing(end, 5),
            "negthinspace" => self.spacing(end, -3),
            "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" | "limits"
            | "nolimits" | "nonumber" | "notag" | "hline" | "allowbreak" => {
                self.position = end;
                let id = self.out.token(TokenKind::Other, start, end)?;
                Ok(Piece::Plain(id, true))
            }
            "color" | "label" | "tag" => {
                // A command whose argument is not math: one token over both.
                self.position = end;
                let next = self.after_trivia(self.position);
                if self.source[next..self.end].starts_with('{') {
                    self.position = next + braced_length(&self.source[next..self.end]);
                }
                let id = self.out.token(TokenKind::Other, start, self.position)?;
                Ok(Piece::Plain(id, true))
            }
            "not" => self.negation(end),
            "bmod" | "mod" => {
                self.position = end;
                self.operator(start, end, "mod", OperatorClass::Binary)
            }
            "overset" | "stackrel" => self.stacked(end, LimitPosition::Over),
            "underset" => self.stacked(end, LimitPosition::Under),
            _ => {
                if let Some(variant) = font(name) {
                    return self.styled(end, variant);
                }
                if let Some((value, position)) = accent(name) {
                    return self.accent(end, value, position);
                }
                if let Some(symbol) = LatexSymbol::lookup(name) {
                    self.position = end;
                    return self.symbol(start, end, symbol);
                }
                unknown(self, "unknown command")
            }
        }
    }

    fn symbol(
        &mut self,
        start: usize,
        end: usize,
        symbol: LatexSymbol,
    ) -> Result<Piece, TreeError> {
        let value = symbol.value();
        match symbol.role() {
            SymbolRole::Operator => {
                let class = value
                    .chars()
                    .next()
                    .and_then(OperatorDictionary::class_of)
                    .unwrap_or(OperatorClass::Ordinary);
                self.operator(start, end, value, class)
            }
            SymbolRole::Identifier => {
                let mut character = value.chars();
                let (value, attributes) = match (character.next(), character.next()) {
                    (Some(single), None) => match MathVariant::fold(single) {
                        Some((base, variant)) => (
                            base.to_string(),
                            vec![("variant".into(), text(variant.name()))],
                        ),
                        None => (value.to_string(), Vec::new()),
                    },
                    _ => (value.to_string(), Vec::new()),
                };
                let id = self
                    .out
                    .leaf(MathNode::Identifier, start, end, &value, attributes)?;
                Ok(self.atom_of(id, start, false, true))
            }
            role @ (SymbolRole::Function | SymbolRole::LimitFunction) => {
                let id = self
                    .out
                    .leaf(MathNode::Identifier, start, end, value, Vec::new())?;
                Ok(self.atom_of(id, start, role == SymbolRole::LimitFunction, false))
            }
        }
    }

    fn spacing(&mut self, end: usize, width: i64) -> Result<Piece, TreeError> {
        let start = self.position;
        self.position = end;
        self.space(start, width).map(|id| Piece::Plain(id, false))
    }

    /// `\frac{a}{b}` and `\binom{n}{k}`.
    fn fraction(&mut self, end: usize, line: bool) -> Result<Piece, TreeError> {
        let start = self.position;
        let mut children = vec![self.take(TokenKind::Other, end - start)?];
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        let attributes: Attributes = if line {
            Vec::new()
        } else {
            vec![("line".into(), AttributeValue::Flag(false))]
        };
        let id = self.out.node(
            MathNode::Fraction,
            start,
            self.position,
            attributes,
            &children,
        )?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// `\sqrt{x}` and `\sqrt[n]{x}`.
    fn radical(&mut self, end: usize) -> Result<Piece, TreeError> {
        let start = self.position;
        let mut children = vec![self.take(TokenKind::Other, end - start)?];
        self.trivia(&mut children)?;
        let mut attributes = Vec::new();
        if self.rest().starts_with('[') {
            let index_start = self.position;
            let mut index = vec![self.take(TokenKind::Symbol, 1)?];
            index.extend(self.items(Stop::Bracket)?);
            if self.rest().starts_with(']') {
                index.push(self.take(TokenKind::Symbol, 1)?);
            } else {
                index.push(self.out.error(
                    self.position,
                    self.position,
                    "missing ] after a root's index",
                    &[],
                )?);
            }
            children.push(self.out.node(
                MathNode::Row,
                index_start,
                self.position,
                Vec::new(),
                &index,
            )?);
            attributes.push(("index".into(), AttributeValue::Integer(0)));
            self.trivia(&mut children)?;
        }
        children.push(self.argument()?);
        let id = self.out.node(
            MathNode::Radical,
            start,
            self.position,
            attributes,
            &children,
        )?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// The delimiter after `\left`, `\right`, `\middle` or `\big`, read from the
    /// current position: its value and where it ends. White space before it is
    /// part of the same leaf.
    fn delimiter(&self) -> Option<(&'static str, usize)> {
        let at = self.after_trivia(self.position);
        let rest = &self.source[at..self.end];
        let character = rest.chars().next()?;
        let value = match character {
            '.' => "",
            '<' => "⟨",
            '>' => "⟩",
            '(' => "(",
            ')' => ")",
            '[' => "[",
            ']' => "]",
            '|' => "|",
            '/' => "/",
            '\\' => {
                let (name, end) = self.command_at(at);
                let value = match name {
                    "{" => "{",
                    "}" => "}",
                    "|" => "‖",
                    _ => LatexSymbol::lookup(name)
                        .filter(|symbol| symbol.role() == SymbolRole::Operator)
                        .map(LatexSymbol::value)
                        .filter(|value| {
                            value
                                .chars()
                                .next()
                                .and_then(OperatorDictionary::class_of)
                                .is_some_and(|class| {
                                    matches!(
                                        class,
                                        OperatorClass::Open
                                            | OperatorClass::Close
                                            | OperatorClass::Fence
                                    ) || matches!(*value, "↑" | "↓" | "↕" | "⇑" | "⇓" | "⇕" | "\\")
                                })
                        })?,
                };
                return Some((value, end));
            }
            _ => return None,
        };
        Some((value, at + character.len_utf8()))
    }

    /// `\middle|`, `\bigl(` and kin: one operator leaf over the command and its
    /// delimiter. `class` is `None` when the delimiter's own class decides.
    fn delimiter_command(
        &mut self,
        end: usize,
        class: Option<OperatorClass>,
    ) -> Result<Piece, TreeError> {
        let start = self.position;
        self.position = end;
        let Some((value, delimiter_end)) = self.delimiter() else {
            let token = self.out.token(TokenKind::Other, start, end)?;
            let id = self.out.error(start, end, "missing delimiter", &[token])?;
            return Ok(Piece::Plain(id, false));
        };
        self.position = delimiter_end;
        let class = class.unwrap_or_else(|| {
            value
                .chars()
                .next()
                .and_then(OperatorDictionary::class_of)
                .unwrap_or(OperatorClass::Ordinary)
        });
        self.operator(start, delimiter_end, value, class)
    }

    /// `\left( … \right)`.
    fn fenced(&mut self, end: usize) -> Result<Piece, TreeError> {
        let start = self.position;
        let open = self.fence(end, OperatorClass::Open, "missing delimiter after \\left")?;
        let row_start = self.position;
        let items = self.items(Stop::Right)?;
        let row = self
            .out
            .node(MathNode::Row, row_start, self.position, Vec::new(), &items)?;
        let close = if self.command_is("right") {
            let (_, right_end) = self.command_at(self.position);
            self.fence(
                right_end,
                OperatorClass::Close,
                "missing delimiter after \\right",
            )?
        } else {
            self.out
                .error(self.position, self.position, "\\left without \\right", &[])?
        };
        let id = self.out.node(
            MathNode::Fenced,
            start,
            self.position,
            Vec::new(),
            &[open, row, close],
        )?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// The fence operator of `\left` or `\right`; `end` is where the command ends.
    fn fence(
        &mut self,
        end: usize,
        class: OperatorClass,
        message: &str,
    ) -> Result<NodeId, TreeError> {
        let start = self.position;
        self.position = end;
        match self.delimiter() {
            Some((value, delimiter_end)) => {
                self.position = delimiter_end;
                self.out.operator(start, delimiter_end, value, class, None)
            }
            None => {
                let token = self.out.token(TokenKind::Other, start, end)?;
                self.out.error(start, end, message, &[token])
            }
        }
    }

    /// `\text{…}` and kin: a `Text` leaf whose value is the braced text.
    fn text(&mut self, end: usize) -> Result<Piece, TreeError> {
        let start = self.position;
        let at = self.after_trivia(end);
        let rest = &self.source[at..self.end];
        let (value, length) = if rest.starts_with('{') {
            let length = braced_length(rest);
            let inner_end = if rest[..length].ends_with('}') {
                length - 1
            } else {
                length
            };
            (&rest[1..inner_end], length)
        } else {
            let length = rest.chars().next().map_or(0, char::len_utf8);
            (&rest[..length], length)
        };
        self.position = at + length;
        let id = self
            .out
            .leaf(MathNode::Text, start, self.position, value, Vec::new())?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// `\operatorname{name}`, and `\operatorname*` which takes limits.
    fn operatorname(&mut self, end: usize) -> Result<Piece, TreeError> {
        let start = self.position;
        let mut at = end;
        let limits = self.source[at..self.end].starts_with('*');
        if limits {
            at += 1;
        }
        let at = self.after_trivia(at);
        let rest = &self.source[at..self.end];
        if !rest.starts_with('{') {
            self.position = at;
            let token = self.out.token(TokenKind::Other, start, at)?;
            let id = self
                .out
                .error(start, at, "missing operator name", &[token])?;
            return Ok(Piece::Plain(id, false));
        }
        let length = braced_length(rest);
        let inner = rest[1..length].trim_end_matches('}').trim();
        self.position = at + length;
        let id = self.out.leaf(
            MathNode::Identifier,
            start,
            self.position,
            inner,
            Vec::new(),
        )?;
        Ok(self.atom_of(id, start, limits, false))
    }

    /// `\mathbb{R}`, `\mathbf v`, `\mathrm{d}`: one styled leaf when the
    /// argument is plain letters or digits, and a `Styled` node otherwise.
    fn styled(&mut self, end: usize, variant: MathVariant) -> Result<Piece, TreeError> {
        let start = self.position;
        let at = self.after_trivia(end);
        let rest = &self.source[at..self.end];
        let plain = if rest.starts_with('{') {
            let length = braced_length(rest);
            let inner = &rest[1..length];
            inner
                .strip_suffix('}')
                .filter(|inner| {
                    !inner.is_empty() && inner.bytes().all(|byte| byte.is_ascii_alphanumeric())
                })
                .map(|inner| (inner, length))
        } else {
            rest.chars()
                .next()
                .filter(char::is_ascii_alphanumeric)
                .map(|character| (&rest[..character.len_utf8()], 1))
        };
        if let Some((value, length)) = plain {
            self.position = at + length;
            let kind = if value.bytes().all(|byte| byte.is_ascii_digit()) {
                MathNode::Number
            } else {
                MathNode::Identifier
            };
            let id = self.out.leaf(
                kind,
                start,
                self.position,
                value,
                vec![("variant".into(), text(variant.name()))],
            )?;
            return Ok(self.atom_of(id, start, false, true));
        }
        let mut children = vec![self.take(TokenKind::Other, end - start)?];
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        let id = self.out.node(
            MathNode::Styled,
            start,
            self.position,
            vec![("variant".into(), text(variant.name()))],
            &children,
        )?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// `\hat{x}`, `\overline{AB}`, `\underbrace{…}`.
    fn accent(
        &mut self,
        end: usize,
        value: &str,
        position: LimitPosition,
    ) -> Result<Piece, TreeError> {
        let start = self.position;
        self.position = end;
        let mut children =
            vec![
                self.out
                    .operator(start, end, value, OperatorClass::Accent, None)?,
            ];
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        let id = self.out.node(
            MathNode::UnderOver,
            start,
            self.position,
            vec![
                ("position".into(), text(position.name())),
                ("accent".into(), AttributeValue::Flag(true)),
                ("base".into(), AttributeValue::Integer(1)),
            ],
            &children,
        )?;
        // A brace over or under something takes its label as a limit.
        let limits = matches!(value, "⏞" | "⏟");
        Ok(self.atom_of(id, start, limits, true))
    }

    /// `\overset{over}{base}` and `\underset{under}{base}`.
    fn stacked(&mut self, end: usize, position: LimitPosition) -> Result<Piece, TreeError> {
        let start = self.position;
        let mut children = vec![self.take(TokenKind::Other, end - start)?];
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        self.trivia(&mut children)?;
        children.push(self.argument()?);
        let id = self.out.node(
            MathNode::UnderOver,
            start,
            self.position,
            vec![
                ("position".into(), text(position.name())),
                ("accent".into(), AttributeValue::Flag(false)),
                ("base".into(), AttributeValue::Integer(1)),
            ],
            &children,
        )?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// `\not=`, `\not\in`: one relation leaf with the struck-through character.
    fn negation(&mut self, end: usize) -> Result<Piece, TreeError> {
        let start = self.position;
        let at = self.after_trivia(end);
        let rest = &self.source[at..self.end];
        let negated = if rest.starts_with('\\') {
            let (name, name_end) = self.command_at(at);
            LatexSymbol::lookup(name)
                .filter(|symbol| symbol.role() == SymbolRole::Operator)
                .and_then(|symbol| symbol.value().chars().next())
                .map(|character| (character, name_end))
        } else {
            rest.chars()
                .next()
                .filter(|&character| OperatorDictionary::class_of(character).is_some())
                .map(|character| (character, at + character.len_utf8()))
        };
        let Some((character, symbol_end)) = negated else {
            self.position = end;
            let token = self.out.token(TokenKind::Other, start, end)?;
            let id = self.out.error(
                start,
                end,
                "\\not before something that is not a relation",
                &[token],
            )?;
            return Ok(Piece::Plain(id, false));
        };
        self.position = symbol_end;
        let value = OperatorDictionary::negated(character).map_or_else(
            || format!("{character}\u{338}"),
            |negated| negated.to_string(),
        );
        self.operator(start, symbol_end, &value, OperatorClass::Relation)
    }

    /// `\begin{name} … \end{name}`.
    fn environment(&mut self, end: usize) -> Result<Piece, TreeError> {
        let start = self.position;
        let at = self.after_trivia(end);
        let rest = &self.source[at..self.end];
        if !rest.starts_with('{') {
            self.position = end;
            let token = self.out.token(TokenKind::Other, start, end)?;
            let id = self
                .out
                .error(start, end, "missing environment name", &[token])?;
            return Ok(Piece::Plain(id, false));
        }
        let length = braced_length(rest);
        let name = rest[1..length].trim_end_matches('}').trim();
        let mut begin_end = at + length;
        if matches!(name, "array" | "subarray" | "alignat" | "alignat*") {
            // The column specification is part of the opening.
            let next = self.after_trivia(begin_end);
            if self.source[next..self.end].starts_with('{') {
                begin_end = next + braced_length(&self.source[next..self.end]);
            }
        }
        self.position = begin_end;

        let (kind, fences) = match name {
            "matrix" | "smallmatrix" => (Some(TableKind::Matrix), None),
            "pmatrix" => (Some(TableKind::Matrix), Some(("(", ")"))),
            "bmatrix" => (Some(TableKind::Matrix), Some(("[", "]"))),
            "Bmatrix" => (Some(TableKind::Matrix), Some(("{", "}"))),
            "vmatrix" => (Some(TableKind::Matrix), Some(("|", "|"))),
            "Vmatrix" => (Some(TableKind::Matrix), Some(("‖", "‖"))),
            "cases" | "dcases" => (Some(TableKind::Cases), Some(("{", ""))),
            "rcases" => (Some(TableKind::Cases), Some(("", "}"))),
            "aligned" | "align" | "align*" | "alignat" | "alignat*" | "gather" | "gather*"
            | "gathered" | "split" | "eqnarray" | "eqnarray*" | "multline" | "multline*"
            | "alignedat" => (Some(TableKind::Aligned), None),
            "array" | "subarray" => (Some(TableKind::Array), None),
            "equation" | "equation*" | "displaymath" | "math" => (None, None),
            _ => {
                let mut children = vec![self.out.token(TokenKind::Other, start, begin_end)?];
                children.extend(self.items(Stop::Environment)?);
                children.push(self.end_environment()?);
                let id = self
                    .out
                    .error(start, self.position, "unknown environment", &children)?;
                return Ok(Piece::Plain(id, false));
            }
        };

        let Some(kind) = kind else {
            let mut children = vec![self.out.token(TokenKind::Other, start, begin_end)?];
            children.extend(self.items(Stop::Environment)?);
            children.push(self.end_environment()?);
            let id = self
                .out
                .node(MathNode::Row, start, self.position, Vec::new(), &children)?;
            return Ok(self.atom_of(id, start, false, true));
        };

        let table_attributes = vec![("kind".into(), text(kind.name()))];
        let Some((open, close)) = fences else {
            let mut children = vec![self.out.token(TokenKind::Other, start, begin_end)?];
            self.table_rows(&mut children)?;
            children.push(self.end_environment()?);
            let id = self.out.node(
                MathNode::Table,
                start,
                self.position,
                table_attributes,
                &children,
            )?;
            return Ok(self.atom_of(id, start, false, true));
        };

        // A fenced environment's `\begin{…}` and `\end{…}` are its fences: they
        // are where the parentheses of `pmatrix` and the brace of `cases` are written.
        let open = self
            .out
            .operator(start, begin_end, open, OperatorClass::Open, None)?;
        let table_start = self.position;
        let mut rows = Vec::new();
        self.table_rows(&mut rows)?;
        let table_end = self.position;
        let table = self.out.node(
            MathNode::Table,
            table_start,
            table_end,
            table_attributes,
            &rows,
        )?;
        let row = self
            .out
            .node(MathNode::Row, table_start, table_end, Vec::new(), &[table])?;
        let close = if self.command_is("end") {
            let close_start = self.position;
            self.skip_end_environment();
            self.out.operator(
                close_start,
                self.position,
                close,
                OperatorClass::Close,
                None,
            )?
        } else {
            self.out
                .error(self.position, self.position, "\\begin without \\end", &[])?
        };
        let id = self.out.node(
            MathNode::Fenced,
            start,
            self.position,
            Vec::new(),
            &[open, row, close],
        )?;
        Ok(self.atom_of(id, start, false, true))
    }

    /// The rows of a table, up to its `\end`.
    fn table_rows(&mut self, rows: &mut Vec<NodeId>) -> Result<(), TreeError> {
        loop {
            let row_start = self.position;
            let mut cells = Vec::new();
            loop {
                let cell_start = self.position;
                let items = self.items(Stop::Cell)?;
                cells.push(self.out.node(
                    MathNode::TableCell,
                    cell_start,
                    self.position,
                    Vec::new(),
                    &items,
                )?);
                if self.rest().starts_with('&') {
                    cells.push(self.take(TokenKind::Symbol, 1)?);
                } else {
                    break;
                }
            }
            rows.push(self.out.node(
                MathNode::TableRow,
                row_start,
                self.position,
                Vec::new(),
                &cells,
            )?);
            if !self.rest().starts_with("\\\\") {
                return Ok(());
            }
            rows.push(self.take(TokenKind::Other, 2)?);
            // A row break before `\end` ends the table rather than opening an
            // empty row.
            let next = self.after_trivia(self.position);
            if self.command_is_at(next, "end") || next >= self.end {
                self.trivia(rows)?;
                return Ok(());
            }
        }
    }

    /// The `\end{name}` that closes an environment, as a token, or an error
    /// when it is missing.
    fn end_environment(&mut self) -> Result<NodeId, TreeError> {
        if !self.command_is("end") {
            return self
                .out
                .error(self.position, self.position, "\\begin without \\end", &[]);
        }
        let start = self.position;
        self.skip_end_environment();
        self.out.token(TokenKind::Other, start, self.position)
    }

    fn skip_end_environment(&mut self) {
        let (_, end) = self.command_at(self.position);
        let at = self.after_trivia(end);
        let rest = &self.source[at..self.end];
        self.position = if rest.starts_with('{') {
            at + braced_length(rest)
        } else {
            end
        };
    }
}

/// The length of a `%` comment through the end of its line.
fn comment_length(rest: &str) -> usize {
    rest.find('\n').map_or(rest.len(), |newline| newline + 1)
}

/// The length of the command at the start of `rest` (which is a backslash).
fn command_length(rest: &str) -> usize {
    1 + rest[1..]
        .bytes()
        .take_while(|byte| byte.is_ascii_alphabetic())
        .count()
}

/// The length of the balanced `{ … }` at the start of `rest`, through its
/// closing brace, or to the end when it is not closed.
fn braced_length(rest: &str) -> usize {
    let mut depth = 0usize;
    let mut escaped = false;
    for (index, byte) in rest.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
    }
    rest.len()
}

/// Whether a large operator is an integral, whose scripts sit beside it rather
/// than under and over it.
fn is_integral(value: &str) -> bool {
    matches!(
        value,
        "∫" | "∬" | "∭" | "∮" | "∯" | "∰" | "∱" | "∲" | "∳" | "⨌"
    )
}

/// The style a font command applies.
fn font(name: &str) -> Option<MathVariant> {
    Some(match name {
        "mathbf" | "bf" => MathVariant::Bold,
        "mathit" | "mathnormal" => MathVariant::Italic,
        "boldsymbol" | "bm" | "mathbfit" => MathVariant::BoldItalic,
        "mathrm" | "rm" | "mathup" => MathVariant::Normal,
        "mathsf" | "sf" => MathVariant::SansSerif,
        "mathtt" | "tt" => MathVariant::Monospace,
        "mathbb" | "Bbb" => MathVariant::DoubleStruck,
        "mathcal" | "mathscr" => MathVariant::Script,
        "mathfrak" => MathVariant::Fraktur,
        _ => return None,
    })
}

/// The accent character a command writes, and whether it goes over or under.
fn accent(name: &str) -> Option<(&'static str, LimitPosition)> {
    let over = LimitPosition::Over;
    let under = LimitPosition::Under;
    Some(match name {
        "hat" | "widehat" => ("^", over),
        "bar" => ("¯", over),
        "overline" => ("‾", over),
        "vec" | "overrightarrow" => ("→", over),
        "overleftarrow" => ("←", over),
        "overleftrightarrow" => ("↔", over),
        "dot" => ("˙", over),
        "ddot" => ("¨", over),
        "dddot" => ("⃛", over),
        "tilde" | "widetilde" => ("˜", over),
        "check" | "widecheck" => ("ˇ", over),
        "breve" => ("˘", over),
        "acute" => ("´", over),
        "grave" => ("`", over),
        "mathring" => ("˚", over),
        "overbrace" => ("⏞", over),
        "underbrace" => ("⏟", under),
        "underline" => ("_", under),
        "underleftarrow" => ("←", under),
        "underrightarrow" => ("→", under),
        _ => return None,
    })
}
