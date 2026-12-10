//! Parsing one formula's lexemes.

use uast_core::{
    AttributeKey, AttributeValue, LimitPosition, MathNode, NodeId, OperatorClass, OperatorForm,
    ScriptPosition, TableKind, TokenKind, TreeError,
};

use super::Expression;
use crate::layout_builder::{LayoutBuilder, text};
use crate::{Lexeme, LexemeKind, LinearNotation};

/// The state of parsing one formula's lexemes.
pub(super) struct Parser<'a> {
    pub(super) lexemes: &'a [Lexeme],
    pub(super) index: usize,
    pub(super) out: LayoutBuilder,
    /// Whether the last item of the current row was an operand, which decides
    /// whether a `-` is a prefix or between two operands.
    pub(super) operand: bool,
    pub(super) partner: Vec<Option<usize>>,
    /// The notation, where the two the parser reads differ.
    pub(super) notation: LinearNotation,
}

impl Parser<'_> {
    fn kind(&self, index: usize) -> Option<&LexemeKind> {
        self.lexemes.get(index).map(|lexeme| &lexeme.kind)
    }

    /// The index of the next lexeme that is not white space, from `index`.
    fn meaningful(&self, mut index: usize, until: usize) -> usize {
        while index < until && self.kind(index) == Some(&LexemeKind::Space) {
            index += 1;
        }
        index
    }

    /// White space into tokens.
    fn trivia(&mut self, until: usize, out: &mut Vec<NodeId>) -> Result<(), TreeError> {
        while self.index < until && self.kind(self.index) == Some(&LexemeKind::Space) {
            out.push(self.token(TokenKind::Whitespace)?);
        }
        Ok(())
    }

    /// The current lexeme as a token, consumed.
    fn token(&mut self, kind: TokenKind) -> Result<NodeId, TreeError> {
        let lexeme = &self.lexemes[self.index];
        self.index += 1;
        self.out.token(kind, lexeme.start, lexeme.end)
    }

    fn start(&self) -> usize {
        self.lexemes
            .get(self.index)
            .map_or_else(|| self.end_of(self.index), |lexeme| lexeme.start)
    }

    /// Where the lexeme before `index` ends.
    fn end_of(&self, index: usize) -> usize {
        index
            .checked_sub(1)
            .and_then(|last| self.lexemes.get(last))
            .map_or(0, |lexeme| lexeme.end)
    }

    fn position(&self) -> usize {
        self.end_of(self.index)
    }

    /// The items up to lexeme `until`.
    pub(super) fn row(&mut self, until: usize) -> Result<Vec<NodeId>, TreeError> {
        let saved = self.operand;
        self.operand = false;
        let mut out = Vec::new();
        loop {
            self.trivia(until, &mut out)?;
            if self.index >= until {
                break;
            }
            out.extend(self.item(until)?);
        }
        self.operand = saved;
        Ok(out)
    }

    /// A script expression, or a fraction of them. In UnicodeMath an operand
    /// of `/` is the run of operands beside it, so a run with no `/` after it
    /// is returned as the items it is.
    fn item(&mut self, until: usize) -> Result<Vec<NodeId>, TreeError> {
        let start = self.start();
        let mut numerator = if self.kind(self.index) == Some(&LexemeKind::Over) {
            self.out.error(start, start, "missing numerator", &[])?
        } else {
            let runs = self.notation.runs() && self.starts_operand(self.index, until);
            let mut run = vec![self.scripted(until, false)?.id];
            while runs && self.starts_operand(self.index, until) {
                run.push(self.scripted(until, false)?.id);
            }
            let next = self.meaningful(self.index, until);
            if self.kind(next) != Some(&LexemeKind::Over) {
                return Ok(run);
            }
            self.run_of(start, run)?
        };
        loop {
            let next = self.meaningful(self.index, until);
            if self.kind(next) != Some(&LexemeKind::Over) {
                return Ok(vec![numerator]);
            }
            let mut children = vec![numerator];
            self.trivia(until, &mut children)?;
            children.push(self.token(TokenKind::Symbol)?);
            self.trivia(until, &mut children)?;
            let denominator_start = self.start();
            let runs = self.notation.runs() && self.starts_operand(self.index, until);
            let mut run = vec![self.denominator(until)?];
            while runs && self.starts_operand(self.index, until) {
                run.push(self.scripted(until, false)?.id);
            }
            children.push(self.run_of(denominator_start, run)?);
            numerator = self.out.node(
                MathNode::Fraction,
                start,
                self.position(),
                Vec::new(),
                &children,
            )?;
            self.operand = true;
        }
    }

    /// Whether the lexeme at `index` begins an operand that joins a run.
    fn starts_operand(&self, index: usize, until: usize) -> bool {
        index < until
            && matches!(
                self.kind(index),
                Some(
                    LexemeKind::Leaf { .. }
                        | LexemeKind::Open { .. }
                        | LexemeKind::Root { .. }
                        | LexemeKind::IndexedRoot
                        | LexemeKind::Fraction
                        | LexemeKind::Style { .. }
                        | LexemeKind::Accent { .. }
                        | LexemeKind::Stack { .. }
                        | LexemeKind::FenceFunction { .. }
                )
            )
    }

    /// One operand, or a `Row` of a run of them.
    fn run_of(&mut self, start: usize, run: Vec<NodeId>) -> Result<NodeId, TreeError> {
        match run[..] {
            [one] => Ok(one),
            _ => self
                .out
                .node(MathNode::Row, start, self.position(), Vec::new(), &run),
        }
    }

    /// The first operand of a denominator, with any scripts on it (`a/b²`).
    fn denominator(&mut self, until: usize) -> Result<NodeId, TreeError> {
        let start = self.start();
        if self.index >= until {
            return self.operand_of(until);
        }
        let signed = matches!(
            self.kind(self.index),
            Some(LexemeKind::Operator {
                value,
                class: OperatorClass::Binary,
            }) if matches!(value.as_str(), "-" | "−" | "+")
        );
        if signed && !self.starts_operand(self.index + 1, until) {
            return self.operand_of(until);
        }
        let saved = self.operand;
        self.operand = false;
        let result = if signed {
            let sign = self.simple(until, true)?.id;
            let operand = self.scripted(until, true)?.id;
            self.out.node(
                MathNode::Row,
                start,
                self.position(),
                Vec::new(),
                &[sign, operand],
            )
        } else {
            self.scripted(until, true).map(|expression| expression.id)
        };
        self.operand = saved;
        result
    }

    /// The operand of a construct: an argument, whose brackets only group. A
    /// sign before a number joins it (`x^-1`).
    fn operand_of(&mut self, until: usize) -> Result<NodeId, TreeError> {
        let start = self.start();
        let saved = self.operand;
        self.operand = false;
        let result = match self.kind(self.index) {
            None => self.out.error(start, start, "missing operand", &[]),
            Some(_) if self.index >= until => self.out.error(start, start, "missing operand", &[]),
            Some(LexemeKind::Operator {
                value,
                class: OperatorClass::Binary,
            }) if matches!(value.as_str(), "-" | "−" | "+")
                && matches!(
                    self.kind(self.index + 1),
                    Some(LexemeKind::Leaf { .. } | LexemeKind::Open { .. })
                ) =>
            {
                let sign = self.simple(until, true)?.id;
                let operand = self.simple(until, true)?.id;
                self.out.node(
                    MathNode::Row,
                    start,
                    self.position(),
                    Vec::new(),
                    &[sign, operand],
                )
            }
            Some(_) => Ok(self.simple(until, true)?.id),
        };
        self.operand = saved;
        result
    }

    /// A simple expression with any scripts after it.
    fn scripted(&mut self, until: usize, argument: bool) -> Result<Expression, TreeError> {
        let base = self.simple(until, argument)?;
        let operand = self.operand;
        let mut children = vec![base.id];
        let mut order: Vec<ScriptPosition> = Vec::new();
        loop {
            let next = self.meaningful(self.index, until);
            let has = |position| order.contains(&position);
            match self.kind(next) {
                Some(LexemeKind::Sup) if !has(ScriptPosition::Sup) => {
                    self.trivia(until, &mut children)?;
                    children.push(self.token(TokenKind::Symbol)?);
                    self.trivia(until, &mut children)?;
                    children.push(self.operand_of(until)?);
                    order.push(ScriptPosition::Sup);
                }
                Some(LexemeKind::Sub) if !has(ScriptPosition::Sub) => {
                    self.trivia(until, &mut children)?;
                    children.push(self.token(TokenKind::Symbol)?);
                    self.trivia(until, &mut children)?;
                    children.push(self.operand_of(until)?);
                    order.push(ScriptPosition::Sub);
                }
                Some(LexemeKind::Superscript { .. })
                    if next == self.index && !has(ScriptPosition::Sup) =>
                {
                    children.push(self.script_characters(until, true)?);
                    order.push(ScriptPosition::Sup);
                }
                Some(LexemeKind::Subscript { .. })
                    if next == self.index && !has(ScriptPosition::Sub) =>
                {
                    children.push(self.script_characters(until, false)?);
                    order.push(ScriptPosition::Sub);
                }
                Some(LexemeKind::Prime { .. })
                    if next == self.index && !has(ScriptPosition::Sup) =>
                {
                    children.push(self.prime(until)?);
                    order.push(ScriptPosition::Sup);
                }
                _ => break,
            }
        }
        if order.is_empty() {
            self.operand = operand;
            return Ok(base);
        }
        self.operand = true;
        let both = order.len() == 2;
        let sub_first = order[0] == ScriptPosition::Sub;
        let id = if base.limits {
            let position = match (both, sub_first) {
                (true, true) => LimitPosition::UnderOver,
                (true, false) => LimitPosition::OverUnder,
                (false, true) => LimitPosition::Under,
                (false, false) => LimitPosition::Over,
            };
            self.out.node(
                MathNode::UnderOver,
                base.start,
                self.position(),
                vec![
                    AttributeKey::Position.text(position.name()),
                    ("accent".into(), AttributeValue::Flag(false)),
                ],
                &children,
            )?
        } else {
            let position = match (both, sub_first) {
                (true, true) => ScriptPosition::SubSup,
                (true, false) => ScriptPosition::SupSub,
                (false, true) => ScriptPosition::Sub,
                (false, false) => ScriptPosition::Sup,
            };
            self.out.node(
                MathNode::Script,
                base.start,
                self.position(),
                vec![AttributeKey::Position.text(position.name())],
                &children,
            )?
        };
        Ok(Expression {
            id,
            start: base.start,
            limits: false,
        })
    }

    /// A run of superscript or subscript characters (`²³`, `ᵢⱼ`) as the script
    /// they write: digits join into one numeral.
    fn script_characters(&mut self, until: usize, raised: bool) -> Result<NodeId, TreeError> {
        let start = self.start();
        let mut items = Vec::new();
        while self.index < until {
            let lexeme = &self.lexemes[self.index];
            let value = match (&lexeme.kind, raised) {
                (LexemeKind::Superscript { value }, true)
                | (LexemeKind::Subscript { value }, false) => value.clone(),
                _ => break,
            };
            let digit = value.chars().all(|c| c.is_ascii_digit());
            if digit {
                // Join a run of digits into one numeral.
                let mut number = value;
                let mut end = lexeme.end;
                let mut next = self.index + 1;
                while let Some(
                    LexemeKind::Superscript { value } | LexemeKind::Subscript { value },
                ) = self.kind(next).filter(|_| next < until)
                {
                    let same_side =
                        matches!(self.kind(next), Some(LexemeKind::Superscript { .. })) == raised;
                    if !same_side || !value.chars().all(|c| c.is_ascii_digit()) {
                        break;
                    }
                    number.push_str(value);
                    end = self.lexemes[next].end;
                    next += 1;
                }
                items.push(self.out.leaf(
                    MathNode::Number,
                    lexeme.start,
                    end,
                    &number,
                    Vec::new(),
                )?);
                self.index = next;
                continue;
            }
            let character = value.chars().next().unwrap_or(' ');
            let id = match crate::OperatorDictionary::class_of(character) {
                Some(class) => self
                    .out
                    .operator(lexeme.start, lexeme.end, &value, class, None)?,
                None => self.out.leaf(
                    MathNode::Identifier,
                    lexeme.start,
                    lexeme.end,
                    &value,
                    Vec::new(),
                )?,
            };
            items.push(id);
            self.index += 1;
        }
        if items.len() == 1 {
            return Ok(items[0]);
        }
        self.out
            .node(MathNode::Row, start, self.position(), Vec::new(), &items)
    }

    /// A prime as a superscript; a `^` after it joins it.
    fn prime(&mut self, until: usize) -> Result<NodeId, TreeError> {
        let lexeme = &self.lexemes[self.index];
        let LexemeKind::Prime { value } = &lexeme.kind else {
            return self
                .out
                .error(lexeme.start, lexeme.start, "expected a prime", &[]);
        };
        let start = lexeme.start;
        // Adjacent primes are one mark: `f''` is `f″`.
        let mut count = prime_count(value);
        let mut end = lexeme.end;
        self.index += 1;
        while self.index < until {
            let lexeme = &self.lexemes[self.index];
            let LexemeKind::Prime { value } = &lexeme.kind else {
                break;
            };
            count += prime_count(value);
            end = lexeme.end;
            self.index += 1;
        }
        let value = match count {
            1 => "′".to_string(),
            2 => "″".to_string(),
            3 => "‴".to_string(),
            4 => "⁗".to_string(),
            _ => "′".repeat(count),
        };
        let prime = self.out.operator(
            start,
            end,
            &value,
            OperatorClass::Ordinary,
            Some(OperatorForm::Postfix),
        )?;
        let next = self.meaningful(self.index, until);
        if self.kind(next) != Some(&LexemeKind::Sup) {
            return Ok(prime);
        }
        let mut children = vec![prime];
        self.trivia(until, &mut children)?;
        children.push(self.token(TokenKind::Symbol)?);
        self.trivia(until, &mut children)?;
        children.push(self.operand_of(until)?);
        self.out
            .node(MathNode::Row, start, self.position(), Vec::new(), &children)
    }

    fn expression(&self, id: NodeId, start: usize, limits: bool) -> Expression {
        Expression { id, start, limits }
    }

    /// One simple expression. `argument` says its brackets only group.
    fn simple(&mut self, until: usize, argument: bool) -> Result<Expression, TreeError> {
        let start = self.start();
        let index = self.index;
        let Some(kind) = self.kind(index).cloned().filter(|_| index < until) else {
            let id = self.out.error(start, start, "missing operand", &[])?;
            return Ok(self.expression(id, start, false));
        };
        let lexeme_end = self.lexemes[index].end;
        match kind {
            LexemeKind::Leaf {
                kind,
                value,
                variant,
            } => {
                self.index += 1;
                let attributes = variant
                    .map(|variant| vec![("variant".into(), text(variant.name()))])
                    .unwrap_or_default();
                let id = self.out.leaf(kind, start, lexeme_end, &value, attributes)?;
                self.operand = true;
                Ok(self.expression(id, start, false))
            }
            LexemeKind::Spacing { width } => {
                self.index += 1;
                let id = self.out.space(start, lexeme_end, width)?;
                Ok(self.expression(id, start, false))
            }
            LexemeKind::Function { name, limits } => {
                self.index += 1;
                let id =
                    self.out
                        .leaf(MathNode::Identifier, start, lexeme_end, &name, Vec::new())?;
                self.operand = false;
                Ok(self.expression(id, start, limits))
            }
            LexemeKind::Operator { value, class } => {
                self.index += 1;
                self.operator(start, lexeme_end, &value, class)
            }
            LexemeKind::Open { value, .. } => match self.partner[index].filter(|&p| p < until) {
                Some(close) => self.group(until, close, argument),
                None => {
                    self.index += 1;
                    self.operator(start, lexeme_end, &value, OperatorClass::Open)
                }
            },
            LexemeKind::Close { value, .. } => {
                self.index += 1;
                self.operator(start, lexeme_end, &value, OperatorClass::Close)
            }
            LexemeKind::Fence { value } => {
                match self.partner[index].filter(|&p| p > index && p < until) {
                    Some(close) => self.fenced(close, OperatorClass::Fence),
                    None => {
                        self.index += 1;
                        self.operator(start, lexeme_end, &value, OperatorClass::Fence)
                    }
                }
            }
            LexemeKind::Over
            | LexemeKind::Sup
            | LexemeKind::Sub
            | LexemeKind::Superscript { .. }
            | LexemeKind::Subscript { .. }
            | LexemeKind::Prime { .. } => {
                // Scripts with no base: an empty row for them to attach to.
                let id = self
                    .out
                    .node(MathNode::Row, start, start, Vec::new(), &[])?;
                Ok(self.expression(id, start, false))
            }
            LexemeKind::Root { index: root_index } => {
                let mut children = Vec::new();
                let mut attributes = Vec::new();
                match root_index {
                    // `∛` writes its index: the character is the index's leaf.
                    Some(degree) => {
                        children.push(self.out.leaf(
                            MathNode::Number,
                            start,
                            lexeme_end,
                            &degree,
                            Vec::new(),
                        )?);
                        attributes.push(("index".into(), AttributeValue::Integer(0)));
                        self.index += 1;
                    }
                    None => children.push(self.token(TokenKind::Symbol)?),
                }
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                self.structure(MathNode::Radical, start, attributes, &children)
            }
            LexemeKind::IndexedRoot => {
                let mut children = vec![self.token(TokenKind::Other)?];
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                let attributes = vec![("index".into(), AttributeValue::Integer(0))];
                self.structure(MathNode::Radical, start, attributes, &children)
            }
            LexemeKind::Fraction => {
                let mut children = vec![self.token(TokenKind::Other)?];
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                self.structure(MathNode::Fraction, start, Vec::new(), &children)
            }
            LexemeKind::Style { variant } => {
                // A style over one plain leaf is that leaf, styled.
                let next = self.meaningful(index + 1, until);
                if let Some(LexemeKind::Leaf {
                    kind,
                    value,
                    variant: None,
                }) = self.kind(next).filter(|_| next < until).cloned()
                {
                    let end = self.lexemes[next].end;
                    self.index = next + 1;
                    let id = self.out.leaf(
                        kind,
                        start,
                        end,
                        &value,
                        vec![("variant".into(), text(variant.name()))],
                    )?;
                    self.operand = true;
                    return Ok(self.expression(id, start, false));
                }
                let mut children = vec![self.token(TokenKind::Other)?];
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                let attributes = vec![("variant".into(), text(variant.name()))];
                self.structure(MathNode::Styled, start, attributes, &children)
            }
            LexemeKind::Accent {
                value,
                position,
                limits,
            } => {
                self.index += 1;
                let mut children = vec![self.out.operator(
                    start,
                    lexeme_end,
                    &value,
                    OperatorClass::Accent,
                    None,
                )?];
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                let attributes = vec![
                    AttributeKey::Position.text(position.name()),
                    ("accent".into(), AttributeValue::Flag(true)),
                    ("base".into(), AttributeValue::Integer(1)),
                ];
                let mut expression =
                    self.structure(MathNode::UnderOver, start, attributes, &children)?;
                expression.limits = limits;
                Ok(expression)
            }
            LexemeKind::Stack { position } => {
                let mut children = vec![self.token(TokenKind::Other)?];
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                self.trivia(until, &mut children)?;
                children.push(self.operand_of(until)?);
                let attributes = vec![
                    AttributeKey::Position.text(position.name()),
                    ("accent".into(), AttributeValue::Flag(false)),
                    ("base".into(), AttributeValue::Integer(1)),
                ];
                self.structure(MathNode::UnderOver, start, attributes, &children)
            }
            LexemeKind::FenceFunction { open, close } => {
                // Space may come between the name and its bracket (`abs (x)`);
                // it belongs to the opening fence.
                let next = self.meaningful(index + 1, until);
                match self
                    .partner
                    .get(next)
                    .copied()
                    .flatten()
                    .filter(|&p| p < until)
                {
                    Some(close_index)
                        if matches!(self.kind(next), Some(LexemeKind::Open { .. })) =>
                    {
                        // `abs(x)`: the name and its bracket are the opening fence.
                        let open_end = self.lexemes[next].end;
                        let open_id =
                            self.out
                                .operator(start, open_end, &open, OperatorClass::Open, None)?;
                        self.index = next + 1;
                        let row_start = self.start();
                        let items = self.row(close_index)?;
                        let row = self.out.node(
                            MathNode::Row,
                            row_start,
                            self.lexemes[close_index].start,
                            Vec::new(),
                            &items,
                        )?;
                        let close_lexeme = &self.lexemes[close_index];
                        let close_id = self.out.operator(
                            close_lexeme.start,
                            close_lexeme.end,
                            &close,
                            OperatorClass::Close,
                            None,
                        )?;
                        self.index = close_index + 1;
                        self.structure(
                            MathNode::Fenced,
                            start,
                            Vec::new(),
                            &[open_id, row, close_id],
                        )
                    }
                    _ => {
                        // Without its bracket the name is only a name.
                        self.index += 1;
                        let token = self.out.token(TokenKind::Other, start, lexeme_end)?;
                        let id = self.out.error(
                            start,
                            lexeme_end,
                            "missing bracket after a fencing function",
                            &[token],
                        )?;
                        Ok(self.expression(id, start, false))
                    }
                }
            }
            LexemeKind::Table { kind } => {
                let next = self.meaningful(index + 1, until);
                match self
                    .partner
                    .get(next)
                    .copied()
                    .flatten()
                    .filter(|&p| p < until)
                {
                    Some(close) if matches!(self.kind(next), Some(LexemeKind::Open { .. })) => {
                        let mut children = vec![self.token(TokenKind::Symbol)?];
                        self.trivia(until, &mut children)?;
                        children.push(self.token(TokenKind::Symbol)?);
                        self.table_rows(close, &mut children)?;
                        children.push(self.token(TokenKind::Symbol)?);
                        let attributes = vec![("kind".into(), text(kind.name()))];
                        self.structure(MathNode::Table, start, attributes, &children)
                    }
                    _ => self.stray(start, lexeme_end, "missing bracket after a table"),
                }
            }
            LexemeKind::RowSeparator => {
                self.stray(start, lexeme_end, "row separator outside a table")
            }
            LexemeKind::CellSeparator => {
                self.stray(start, lexeme_end, "cell separator outside a table")
            }
            LexemeKind::Unknown | LexemeKind::Space => {
                self.stray(start, lexeme_end, "unknown input")
            }
        }
    }

    fn stray(&mut self, start: usize, end: usize, message: &str) -> Result<Expression, TreeError> {
        let token = self.token(TokenKind::Other)?;
        let id = self.out.error(start, end, message, &[token])?;
        Ok(self.expression(id, start, false))
    }

    /// A structure from `start` to here; an operand follows it.
    fn structure(
        &mut self,
        kind: MathNode,
        start: usize,
        attributes: Vec<(String, AttributeValue)>,
        children: &[NodeId],
    ) -> Result<Expression, TreeError> {
        let id = self
            .out
            .node(kind, start, self.position(), attributes, children)?;
        self.operand = true;
        Ok(self.expression(id, start, false))
    }

    fn operator(
        &mut self,
        start: usize,
        end: usize,
        value: &str,
        class: OperatorClass,
    ) -> Result<Expression, TreeError> {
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
            OperatorClass::Fence => self.operand,
            _ => false,
        };
        let limits = class == OperatorClass::Large && !crate::latex_reader::is_integral(value);
        let id = self.out.operator(start, end, value, class, form)?;
        self.operand = operand;
        Ok(self.expression(id, start, limits))
    }

    /// A bracketed group from the current open bracket to `close`.
    fn group(
        &mut self,
        until: usize,
        close: usize,
        argument: bool,
    ) -> Result<Expression, TreeError> {
        let open = self.index;
        let visible = matches!(
            self.kind(open),
            Some(LexemeKind::Open { visible: true, .. })
        );
        let after = self.meaningful(close + 1, until);
        let grouping = argument || !visible || self.kind(after) == Some(&LexemeKind::Over);
        if self.notation.matrices()
            && visible
            && let Some(rows) = self.matrix_rows(open, close)
        {
            return self.matrix(close, &rows);
        }
        if !grouping {
            return self.fenced(close, OperatorClass::Open);
        }
        let start = self.start();
        let mut children = vec![self.token(TokenKind::Symbol)?];
        children.extend(self.row(close)?);
        children.push(self.token(TokenKind::Symbol)?);
        self.structure(MathNode::Row, start, Vec::new(), &children)
    }

    /// The fences from the current lexeme to `close` and the row between them.
    fn fenced(&mut self, close: usize, class: OperatorClass) -> Result<Expression, TreeError> {
        let open_lexeme = &self.lexemes[self.index];
        let start = open_lexeme.start;
        let open_value = bracket_value(&open_lexeme.kind);
        let open = self
            .out
            .operator(start, open_lexeme.end, &open_value, class, None)?;
        self.index += 1;
        let row_start = self.start();
        let items = self.row(close)?;
        let close_lexeme = &self.lexemes[close];
        let row = self.out.node(
            MathNode::Row,
            row_start,
            close_lexeme.start,
            Vec::new(),
            &items,
        )?;
        let close_class = if class == OperatorClass::Fence {
            OperatorClass::Fence
        } else {
            OperatorClass::Close
        };
        let close_value = bracket_value(&close_lexeme.kind);
        let close_id = self.out.operator(
            close_lexeme.start,
            close_lexeme.end,
            &close_value,
            close_class,
            None,
        )?;
        self.index = close + 1;
        self.structure(MathNode::Fenced, start, Vec::new(), &[open, row, close_id])
    }

    /// The rows of a table group up to `close`: `@` between rows, `&` between cells.
    fn table_rows(&mut self, close: usize, children: &mut Vec<NodeId>) -> Result<(), TreeError> {
        loop {
            let row_start = self.start();
            let mut cells = Vec::new();
            loop {
                let cell_start = self.start();
                let end = self.separator(close, |kind| {
                    matches!(kind, LexemeKind::RowSeparator | LexemeKind::CellSeparator)
                });
                let items = self.row(end)?;
                cells.push(self.out.node(
                    MathNode::TableCell,
                    cell_start,
                    self.position().max(cell_start),
                    Vec::new(),
                    &items,
                )?);
                if self.index < close && self.kind(self.index) == Some(&LexemeKind::CellSeparator) {
                    cells.push(self.token(TokenKind::Symbol)?);
                } else {
                    break;
                }
            }
            children.push(self.out.node(
                MathNode::TableRow,
                row_start,
                self.position().max(row_start),
                Vec::new(),
                &cells,
            )?);
            if self.index < close && self.kind(self.index) == Some(&LexemeKind::RowSeparator) {
                children.push(self.token(TokenKind::Symbol)?);
            } else {
                return Ok(());
            }
        }
    }

    /// The index of the next lexeme before `close`, at this bracket depth, that
    /// `is_separator` accepts, or `close`.
    fn separator(&self, close: usize, is_separator: impl Fn(&LexemeKind) -> bool) -> usize {
        let mut index = self.index;
        while index < close {
            if is_separator(&self.lexemes[index].kind) {
                return index;
            }
            index = match (&self.lexemes[index].kind, self.partner[index]) {
                (LexemeKind::Open { .. }, Some(partner)) if partner < close => partner + 1,
                _ => index + 1,
            };
        }
        close
    }

    /// AsciiMath's matrix: a bracket holding bracketed rows separated by
    /// commas, every row holding the same number of commas. Returns each row's
    /// opening and closing bracket.
    fn matrix_rows(&self, open: usize, close: usize) -> Option<Vec<(usize, usize)>> {
        let mut rows = Vec::new();
        let mut index = self.meaningful(open + 1, close);
        let mut width = None;
        while index < close {
            let row_close = self.partner[index]?;
            if !matches!(
                self.kind(index),
                Some(LexemeKind::Open { visible: true, .. })
            ) || row_close >= close
            {
                return None;
            }
            let mut commas = 0;
            let mut cursor = index + 1;
            while cursor < row_close {
                if is_comma(self.kind(cursor)) {
                    commas += 1;
                }
                cursor = match (self.kind(cursor), self.partner[cursor]) {
                    (Some(LexemeKind::Open { .. }), Some(partner)) if partner < row_close => {
                        partner + 1
                    }
                    _ => cursor + 1,
                };
            }
            if *width.get_or_insert(commas) != commas {
                return None;
            }
            rows.push((index, row_close));
            index = self.meaningful(row_close + 1, close);
            if index < close {
                if !is_comma(self.kind(index)) {
                    return None;
                }
                index = self.meaningful(index + 1, close);
            }
        }
        (rows.len() >= 2 || width.is_some_and(|commas| commas > 0)).then_some(rows)
    }

    /// The matrix whose rows `matrix_rows` found, inside the fences of the
    /// current bracket.
    fn matrix(&mut self, close: usize, rows: &[(usize, usize)]) -> Result<Expression, TreeError> {
        let open_lexeme = &self.lexemes[self.index];
        let start = open_lexeme.start;
        let open_value = bracket_value(&open_lexeme.kind);
        let open = self.out.operator(
            start,
            open_lexeme.end,
            &open_value,
            OperatorClass::Open,
            None,
        )?;
        self.index += 1;
        let table_start = self.start();
        let mut table = Vec::new();
        for &(row_open, row_close) in rows {
            // White space and the comma before this row.
            while self.index < row_open {
                let kind = if self.kind(self.index) == Some(&LexemeKind::Space) {
                    TokenKind::Whitespace
                } else {
                    TokenKind::Symbol
                };
                table.push(self.token(kind)?);
            }
            let row_start = self.start();
            let mut cells = vec![self.token(TokenKind::Symbol)?];
            loop {
                let cell_start = self.start();
                let end = self.separator(row_close, |kind| is_comma(Some(kind)));
                let items = self.row(end)?;
                cells.push(self.out.node(
                    MathNode::TableCell,
                    cell_start,
                    self.position().max(cell_start),
                    Vec::new(),
                    &items,
                )?);
                if self.index < row_close {
                    cells.push(self.token(TokenKind::Symbol)?);
                } else {
                    break;
                }
            }
            cells.push(self.token(TokenKind::Symbol)?);
            table.push(self.out.node(
                MathNode::TableRow,
                row_start,
                self.position(),
                Vec::new(),
                &cells,
            )?);
        }
        while self.index < close {
            table.push(self.token(TokenKind::Whitespace)?);
        }
        let table_end = self.lexemes[close].start;
        let table_id = self.out.node(
            MathNode::Table,
            table_start,
            table_end,
            vec![("kind".into(), text(TableKind::Matrix.name()))],
            &table,
        )?;
        let row = self.out.node(
            MathNode::Row,
            table_start,
            table_end,
            Vec::new(),
            &[table_id],
        )?;
        let close_lexeme = &self.lexemes[close];
        let close_value = bracket_value(&close_lexeme.kind);
        let close_id = self.out.operator(
            close_lexeme.start,
            close_lexeme.end,
            &close_value,
            OperatorClass::Close,
            None,
        )?;
        self.index = close + 1;
        self.structure(MathNode::Fenced, start, Vec::new(), &[open, row, close_id])
    }
}

fn is_comma(kind: Option<&LexemeKind>) -> bool {
    matches!(kind, Some(LexemeKind::Operator { value, .. }) if value == ",")
}

/// The character a bracket lexeme writes.
fn bracket_value(kind: &LexemeKind) -> String {
    match kind {
        LexemeKind::Open {
            value,
            visible: true,
        }
        | LexemeKind::Close {
            value,
            visible: true,
        }
        | LexemeKind::Fence { value } => value.clone(),
        _ => String::new(),
    }
}

/// How many primes a prime mark writes.
fn prime_count(value: &str) -> usize {
    match value {
        "″" => 2,
        "‴" => 3,
        "⁗" => 4,
        _ => 1,
    }
}
