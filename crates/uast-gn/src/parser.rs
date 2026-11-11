//! GN's grammar (GN reference, "Grammar"), read into a lossless tree: every
//! token is a leaf, comments included, under the node of the construct it
//! belongs to.
use crate::{Error, NodeKind, token::Token, token_kind::TokenKind};
use uast_core::{AttributeValue, NodeId, Span, TreeBuilder};

/// Reads the tokens of one file into a [`TreeBuilder`].
pub(crate) struct Parser<'a> {
    pub source: &'a str,
    pub path: &'a str,
    pub tokens: Vec<Token>,
    /// The next token that is not a comment.
    pub at: usize,
    /// Comments read past and not yet placed.
    pub pending: Vec<NodeId>,
    pub b: TreeBuilder,
}

type Kids = Vec<NodeId>;

/// Binary operators and their precedence (GN: `||` 2, `&&` 3, equality 4,
/// relation 5, sum 6).
fn precedence(op: &str) -> Option<u8> {
    Some(match op {
        "||" => 2,
        "&&" => 3,
        "==" | "!=" => 4,
        "<" | "<=" | ">" | ">=" => 5,
        "+" | "-" => 6,
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    pub fn new(source: &'a str, path: &'a str, tokens: Vec<Token>) -> Self {
        Self {
            source,
            path,
            tokens,
            at: 0,
            pending: vec![],
            b: TreeBuilder::new(),
        }
    }

    fn error(&self, message: impl Into<String>) -> Error {
        let offset = self
            .tokens
            .get(self.at)
            .map_or(self.source.len(), |t| t.start);
        Error::at(self.path, self.source, offset, message)
    }

    fn tree_error(&self, e: uast_core::TreeError) -> Error {
        self.error(format!("the syntax tree is not well formed: {e}"))
    }

    /// Moves past comments, making each a leaf to be placed.
    fn skip_comments(&mut self) -> Result<(), Error> {
        while let Some(&t) = self.tokens.get(self.at) {
            if t.kind != TokenKind::Comment {
                break;
            }
            let leaf = self.leaf(t, NodeKind::Comment)?;
            self.pending.push(leaf);
            self.at += 1;
        }
        Ok(())
    }

    fn peek(&mut self) -> Result<Option<Token>, Error> {
        self.skip_comments()?;
        Ok(self.tokens.get(self.at).copied())
    }

    fn peek_is(&mut self, kind: TokenKind, text: &str) -> Result<bool, Error> {
        Ok(self
            .peek()?
            .is_some_and(|t| t.kind == kind && t.text(self.source) == text))
    }

    /// The token after the next one, past comments.
    fn peek_second(&mut self) -> Result<Option<Token>, Error> {
        self.skip_comments()?;
        Ok(
            self.tokens[self.at.saturating_add(1).min(self.tokens.len())..]
                .iter()
                .find(|t| t.kind != TokenKind::Comment)
                .copied(),
        )
    }

    fn leaf(&mut self, t: Token, kind: NodeKind) -> Result<NodeId, Error> {
        let span = Span::new(t.start as u64, t.end as u64).unwrap_or(Span::EMPTY);
        self.b
            .push_leaf(
                kind.node_type(),
                span,
                vec![(
                    "syntax_kind".into(),
                    AttributeValue::Text(kind.name().into()),
                )],
            )
            .map_err(|e| self.tree_error(e))
    }

    /// Places pending comments in `kids`.
    fn flush(&mut self, kids: &mut Kids) {
        kids.append(&mut self.pending);
    }

    /// Takes the next token into `kids`.
    fn take(&mut self, kids: &mut Kids) -> Result<Token, Error> {
        let t = self
            .peek()?
            .ok_or_else(|| self.error("unexpected end of file"))?;
        self.flush(kids);
        let kind = match t.kind {
            TokenKind::Identifier => NodeKind::Identifier,
            TokenKind::Integer => NodeKind::Integer,
            TokenKind::String => NodeKind::String,
            TokenKind::Boolean => NodeKind::Boolean,
            TokenKind::Keyword => NodeKind::Keyword,
            TokenKind::Operator => NodeKind::Operator,
            TokenKind::Punctuation => NodeKind::Punctuation,
            TokenKind::Comment => NodeKind::Comment,
        };
        let leaf = self.leaf(t, kind)?;
        kids.push(leaf);
        self.at += 1;
        Ok(t)
    }

    /// Takes the next token, which must be the punctuation `text`.
    fn expect(&mut self, kids: &mut Kids, text: &str) -> Result<(), Error> {
        if !self.peek_is(TokenKind::Punctuation, text)? {
            let found = match self.peek()? {
                Some(t) => format!("{:?}", t.text(self.source)),
                None => "the end of the file".into(),
            };
            return Err(self.error(format!("expected {text:?}, found {found}")));
        }
        self.take(kids)?;
        Ok(())
    }

    /// A node of `kind` over `kids`, in the order they are written.
    pub fn group(&mut self, kind: NodeKind, kids: &[NodeId]) -> Result<NodeId, Error> {
        let mut kids = kids.to_vec();
        kids.sort_by_key(|&k| self.b.span_of(k).map_or(0, |s| s.start));
        let spans: Vec<Span> = kids.iter().filter_map(|&k| self.b.span_of(k)).collect();
        let span = match (
            spans.iter().map(|s| s.start).min(),
            spans.iter().map(|s| s.end).max(),
        ) {
            (Some(start), Some(end)) => Span::new(start, end).unwrap_or(Span::EMPTY),
            _ => Span::EMPTY,
        };
        let kids = &kids[..];
        self.b
            .push(
                kind.node_type(),
                span,
                vec![(
                    "syntax_kind".into(),
                    AttributeValue::Text(kind.name().into()),
                )],
                kids,
            )
            .map_err(|e| self.tree_error(e))
    }

    /// The statements of the whole file.
    pub fn file(&mut self) -> Result<NodeId, Error> {
        let mut kids = vec![];
        while self.peek()?.is_some() {
            let statement = self.statement()?;
            kids.push(statement);
        }
        self.flush(&mut kids);
        self.group(NodeKind::File, &kids)
    }

    fn statement(&mut self) -> Result<NodeId, Error> {
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || {
            let t = self.peek()?.expect("a token");
            if t.kind == TokenKind::Keyword && t.text(self.source) == "if" {
                return self.condition();
            }
            if t.kind == TokenKind::Identifier {
                let second = self.peek_second()?;
                if second
                    .is_some_and(|s| s.kind == TokenKind::Punctuation && s.text(self.source) == "(")
                {
                    return self.call();
                }
            }
            let mut kids = vec![];
            let target = self.postfix()?;
            kids.push(target);
            let op = self.peek()?;
            match op {
                Some(op)
                    if op.kind == TokenKind::Operator
                        && matches!(op.text(self.source), "=" | "+=" | "-=") =>
                {
                    self.take(&mut kids)?;
                }
                _ => return Err(self.error("expected an assignment or a call")),
            }
            let value = self.expression(1)?;
            kids.push(value);
            self.group(NodeKind::Assignment, &kids)
        })
    }

    fn condition(&mut self) -> Result<NodeId, Error> {
        let mut kids = vec![];
        self.take(&mut kids)?; // if
        self.expect(&mut kids, "(")?;
        let test = self.expression(1)?;
        kids.push(test);
        self.expect(&mut kids, ")")?;
        let then = self.block()?;
        kids.push(then);
        if self.peek_is(TokenKind::Keyword, "else")? {
            self.take(&mut kids)?;
            let otherwise = if self.peek_is(TokenKind::Keyword, "if")? {
                self.condition()?
            } else {
                self.block()?
            };
            kids.push(otherwise);
        }
        self.group(NodeKind::Condition, &kids)
    }

    fn block(&mut self) -> Result<NodeId, Error> {
        let mut kids = vec![];
        self.expect(&mut kids, "{")?;
        loop {
            if self.peek_is(TokenKind::Punctuation, "}")? {
                break;
            }
            if self.peek()?.is_none() {
                return Err(self.error("expected \"}\""));
            }
            self.flush(&mut kids);
            let statement = self.statement()?;
            kids.push(statement);
        }
        self.expect(&mut kids, "}")?;
        self.group(NodeKind::Block, &kids)
    }

    fn call(&mut self) -> Result<NodeId, Error> {
        let mut kids = vec![];
        self.take(&mut kids)?; // the function's name
        let mut args = vec![];
        self.expect(&mut args, "(")?;
        while !self.peek_is(TokenKind::Punctuation, ")")? {
            let arg = self.expression(1)?;
            args.push(arg);
            if !self.peek_is(TokenKind::Punctuation, ")")? {
                self.expect(&mut args, ",")?;
            }
        }
        self.expect(&mut args, ")")?;
        let args = self.group(NodeKind::Arguments, &args)?;
        kids.push(args);
        if self.peek_is(TokenKind::Punctuation, "{")? {
            let body = self.block()?;
            kids.push(body);
        }
        self.group(NodeKind::Call, &kids)
    }

    /// An expression of at least precedence `min`.
    fn expression(&mut self, min: u8) -> Result<NodeId, Error> {
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || {
            let mut left = self.unary()?;
            while let Some(op) = self.peek()? {
                if op.kind != TokenKind::Operator {
                    break;
                }
                let Some(p) = precedence(op.text(self.source)) else {
                    break;
                };
                if p < min {
                    break;
                }
                let mut kids = vec![left];
                self.take(&mut kids)?;
                let right = self.expression(p + 1)?;
                kids.push(right);
                left = self.group(NodeKind::Binary, &kids)?;
            }
            Ok(left)
        })
    }

    fn unary(&mut self) -> Result<NodeId, Error> {
        if self.peek_is(TokenKind::Operator, "!")? {
            let mut kids = vec![];
            self.take(&mut kids)?;
            let operand = stacker::maybe_grow(64 * 1024, 1024 * 1024, || self.unary())?;
            kids.push(operand);
            return self.group(NodeKind::Unary, &kids);
        }
        self.postfix()
    }

    /// A primary expression with any `.member` and `[index]` after it.
    fn postfix(&mut self) -> Result<NodeId, Error> {
        let mut node = self.primary()?;
        loop {
            if self.peek_is(TokenKind::Punctuation, ".")? {
                let mut kids = vec![node];
                self.take(&mut kids)?;
                match self.peek()? {
                    Some(t) if t.kind == TokenKind::Identifier => {
                        self.take(&mut kids)?;
                    }
                    _ => return Err(self.error("expected an identifier after \".\"")),
                }
                node = self.group(NodeKind::ScopeAccess, &kids)?;
            } else if self.peek_is(TokenKind::Punctuation, "[")? {
                let mut kids = vec![node];
                self.take(&mut kids)?;
                let index = self.expression(1)?;
                kids.push(index);
                self.expect(&mut kids, "]")?;
                node = self.group(NodeKind::ArrayAccess, &kids)?;
            } else {
                return Ok(node);
            }
        }
    }

    fn primary(&mut self) -> Result<NodeId, Error> {
        let t = self
            .peek()?
            .ok_or_else(|| self.error("expected an expression, found the end of the file"))?;
        match (t.kind, t.text(self.source)) {
            (TokenKind::Identifier, _) => {
                let second = self.peek_second()?;
                if second
                    .is_some_and(|s| s.kind == TokenKind::Punctuation && s.text(self.source) == "(")
                {
                    return self.call();
                }
                let mut kids = vec![];
                self.take(&mut kids)?;
                Ok(self.single(kids))
            }
            (TokenKind::Integer | TokenKind::String | TokenKind::Boolean, _) => {
                let mut kids = vec![];
                self.take(&mut kids)?;
                Ok(self.single(kids))
            }
            (TokenKind::Punctuation, "(") => {
                let mut kids = vec![];
                self.take(&mut kids)?;
                let inner = self.expression(1)?;
                kids.push(inner);
                self.expect(&mut kids, ")")?;
                self.group(NodeKind::Parenthesized, &kids)
            }
            (TokenKind::Punctuation, "[") => {
                let mut kids = vec![];
                self.take(&mut kids)?;
                while !self.peek_is(TokenKind::Punctuation, "]")? {
                    let item = self.expression(1)?;
                    kids.push(item);
                    if !self.peek_is(TokenKind::Punctuation, "]")? {
                        self.expect(&mut kids, ",")?;
                    }
                }
                self.expect(&mut kids, "]")?;
                self.group(NodeKind::List, &kids)
            }
            (TokenKind::Punctuation, "{") => self.block(),
            (_, text) => Err(self.error(format!("expected an expression, found {text:?}"))),
        }
    }

    /// The leaf just taken, with any comments read before it handed back to
    /// the enclosing node, which places them where they were written.
    fn single(&mut self, mut kids: Kids) -> NodeId {
        let leaf = kids.pop().expect("a leaf");
        self.pending.splice(0..0, kids);
        leaf
    }
}
