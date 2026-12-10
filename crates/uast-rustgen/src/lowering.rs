use std::collections::HashSet;

use uast_core::{
    AttributeKey, AttributeValue, BinaryOperator, GroupRole, LiteralKind, LoopKind, Node, NodeId,
    NodeType, ParameterKind, Span, Tree, UnaryOperator,
};
use uast_semantic::{
    BinaryOp, Expression, ExpressionKind, Function, Literal, Parameter, Program, Statement,
    UnaryOp, ValueType,
};

use crate::literal_text;
use crate::{Error, SignatureHints};

/// Lowers the core code vocabulary of a spine tree (spec 0001 §5.2) into the
/// semantic IR, rejecting every node it cannot lower exactly.
///
/// Binding rule: assigning a name that is not yet bound in an enclosing scope
/// of the current function (or of the top-level code) declares it in the
/// innermost scope; assigning a bound name updates it. Reading a name that is
/// only bound in a scope that has closed is an unresolved name, which the
/// checker reports, so no read can silently pick up a different binding.
pub(crate) struct Lowering<'a> {
    tree: &'a Tree,
    source: &'a str,
    functions: HashSet<String>,
    scopes: Vec<HashSet<String>>,
}

impl<'a> Lowering<'a> {
    pub(crate) fn new(tree: &'a Tree, source: &'a str) -> Self {
        Self {
            tree,
            source,
            functions: HashSet::new(),
            scopes: Vec::new(),
        }
    }

    /// Lowers the tree's `Module`. Parameter and return types in the result
    /// are placeholders; the returned hints say which ones the tree stated.
    pub(crate) fn program(mut self) -> Result<(Program, Vec<SignatureHints>), Error> {
        let body = self
            .tree
            .body()
            .ok_or_else(|| Error::Malformed("the root has no single body node".into()))?;
        if self.node(body).node_type != NodeType::MODULE {
            return Err(self.unsupported(
                body,
                format!(
                    "the root body is {}, but only a code Module compiles to Rust",
                    self.type_name(body)
                ),
            ));
        }
        let items = self.structural(body);
        for &item in &items {
            if self.node(item).node_type == NodeType::FUNCTION_DEF {
                let name = self.identifier(item, AttributeKey::Name)?;
                if !self.functions.insert(name.clone()) {
                    return Err(
                        self.unsupported(item, format!("function {name:?} is defined twice"))
                    );
                }
            }
        }
        let mut program = Program::default();
        let mut hints = Vec::new();
        self.scopes.push(HashSet::new());
        for item in items {
            if self.node(item).node_type == NodeType::FUNCTION_DEF {
                let (function, hint) = self.function(item)?;
                program.functions.push(function);
                hints.push(hint);
            } else {
                let mut statements = self.statement(item)?;
                program.body.append(&mut statements);
            }
        }
        Ok((program, hints))
    }

    fn function(&mut self, id: NodeId) -> Result<(Function, SignatureHints), Error> {
        let name = self.identifier(id, AttributeKey::Name)?;
        if self.flag(id, AttributeKey::Async) {
            return Err(self.unsupported(id, format!("async function {name:?} is not supported")));
        }
        let returns = self.type_hint(id, AttributeKey::Returns)?;
        let mut parameters = Vec::new();
        let mut parameter_hints = Vec::new();
        let mut body = None;
        let outer = std::mem::replace(&mut self.scopes, vec![HashSet::new()]);
        for child in self.structural(id) {
            let child_type = self.node(child).node_type;
            if body.is_some() {
                return Err(self.unsupported(child, "a FunctionDef must end with its Block"));
            }
            if child_type == NodeType::PARAMETER {
                let parameter = self.identifier(child, AttributeKey::Name)?;
                // A parameter with no kind is positional.
                if let Some(kind) = self.text(child, AttributeKey::Kind)
                    && ParameterKind::parse(kind) != Some(ParameterKind::Positional)
                {
                    return Err(self.unsupported(
                        child,
                        format!("{kind} parameter {parameter:?} is not supported"),
                    ));
                }
                if self.node(child).attribute(AttributeKey::Default).is_some() {
                    return Err(self.unsupported(
                        child,
                        format!("default value of parameter {parameter:?} is not supported"),
                    ));
                }
                if !self.declare(&parameter) {
                    return Err(
                        self.unsupported(child, format!("duplicate parameter {parameter:?}"))
                    );
                }
                parameter_hints.push(self.type_hint(child, AttributeKey::Type)?);
                parameters.push(Parameter::new(
                    parameter,
                    ValueType::Unit,
                    self.node(child).span,
                ));
            } else if child_type == NodeType::BLOCK {
                body = Some(self.statements(child)?);
            } else if child_type == NodeType::DECORATOR {
                return Err(
                    self.unsupported(child, format!("decorators on {name:?} are not supported"))
                );
            } else {
                return Err(self.unexpected(child, "inside a FunctionDef"));
            }
        }
        self.scopes = outer;
        let body =
            body.ok_or_else(|| self.unsupported(id, format!("function {name:?} has no Block")))?;
        let span = self.node(id).span;
        Ok((
            Function {
                name,
                parameters,
                return_type: ValueType::Unit,
                body,
                span,
            },
            SignatureHints {
                parameters: parameter_hints,
                returns,
                span,
            },
        ))
    }

    /// The statements of a `Block`, in the current scope.
    fn statements(&mut self, block: NodeId) -> Result<Vec<Statement>, Error> {
        let mut out = Vec::new();
        for child in self.structural(block) {
            out.append(&mut self.statement(child)?);
        }
        Ok(out)
    }

    /// The statements of a `Block` in a new lexical scope.
    fn scoped(&mut self, block: NodeId) -> Result<Vec<Statement>, Error> {
        if self.node(block).node_type != NodeType::BLOCK {
            return Err(self.unexpected(block, "where a Block was required"));
        }
        self.scopes.push(HashSet::new());
        let body = self.statements(block);
        self.scopes.pop();
        body
    }

    fn statement(&mut self, id: NodeId) -> Result<Vec<Statement>, Error> {
        let node_type = self.node(id).node_type;
        let span = self.node(id).span;
        if node_type == NodeType::ASSIGNMENT {
            let parts = self.structural(id);
            let Some((&value, targets)) = parts.split_last().filter(|(_, t)| !t.is_empty()) else {
                return Err(self.unsupported(id, "an Assignment needs a target and a value"));
            };
            let value = self.expression(value)?;
            let mut out = Vec::new();
            let mut first: Option<String> = None;
            for &target in targets {
                if self.node(target).node_type != NodeType::NAME {
                    return Err(self.unsupported(
                        target,
                        format!(
                            "assigning to a {} is not supported; only names",
                            self.type_name(target)
                        ),
                    ));
                }
                let name = self.identifier(target, AttributeKey::Identifier)?;
                let value = match &first {
                    None => value.clone(),
                    Some(previous) => {
                        Expression::new(ExpressionKind::Name(previous.clone()), value.span)
                    }
                };
                out.push(self.bind(name.clone(), value, span));
                first.get_or_insert(name);
            }
            Ok(out)
        } else if node_type == NodeType::EXPRESSION_STATEMENT {
            let expression = self.single(id)?;
            if let Some(arguments) = self.print_call(expression)? {
                let values = arguments
                    .into_iter()
                    .map(|a| self.expression(a))
                    .collect::<Result<_, _>>()?;
                return Ok(vec![Statement::Print { values }]);
            }
            Ok(vec![Statement::Evaluate {
                value: self.expression(expression)?,
            }])
        } else if node_type == NodeType::IF {
            let parts = self.structural(id);
            let (condition, then_block, otherwise) = match parts.as_slice() {
                [c, t] => (*c, *t, None),
                [c, t, e] => (*c, *t, Some(*e)),
                _ => {
                    return Err(self.unsupported(
                        id,
                        "an If needs a condition, a Block, and an optional else",
                    ));
                }
            };
            let condition = self.expression(condition)?;
            let then_body = self.scoped(then_block)?;
            let else_body = match otherwise {
                None => Vec::new(),
                Some(e) if self.node(e).node_type == NodeType::IF => {
                    self.scopes.push(HashSet::new());
                    let nested = self.statement(e);
                    self.scopes.pop();
                    nested?
                }
                Some(e) => self.scoped(e)?,
            };
            Ok(vec![Statement::If {
                condition,
                then_body,
                else_body,
            }])
        } else if node_type == NodeType::LOOP {
            match (self.node(id).loop_kind(), self.text(id, AttributeKey::Kind)) {
                (Some(LoopKind::While), _) => {}
                (Some(LoopKind::For), Some(kind)) | (None, Some(kind)) => {
                    return Err(self.unsupported(
                        id,
                        format!("{kind} loops are not supported; only while loops"),
                    ));
                }
                (_, None) => return Err(self.unsupported(id, "a Loop needs a kind attribute")),
            }
            let parts = self.structural(id);
            let [condition, body] = parts.as_slice() else {
                return Err(self.unsupported(id, "a while Loop needs one condition and a Block"));
            };
            let condition = self.expression(*condition)?;
            let body = self.scoped(*body)?;
            Ok(vec![Statement::While {
                condition,
                body,
                label: None,
            }])
        } else if node_type == NodeType::RETURN {
            let parts = self.structural(id);
            let value = match parts.as_slice() {
                [] => Expression::new(ExpressionKind::Literal(Literal::Unit), span),
                [value] => self.expression(*value)?,
                _ => return Err(self.unsupported(id, "a Return takes at most one expression")),
            };
            Ok(vec![Statement::Return { value }])
        } else if node_type == NodeType::FUNCTION_DEF {
            Err(self.unsupported(id, "nested function definitions are not supported"))
        } else {
            Err(self.unexpected(id, "where a statement was expected"))
        }
    }

    /// Assigns `name`, declaring it in the innermost scope if it is unbound.
    fn bind(&mut self, name: String, value: Expression, span: Span) -> Statement {
        if self.scopes.iter().any(|s| s.contains(&name)) {
            Statement::Assign { name, value, span }
        } else {
            self.declare(&name);
            Statement::Let {
                name,
                value_type: None,
                value,
                span,
            }
        }
    }

    fn declare(&mut self, name: &str) -> bool {
        self.scopes
            .last_mut()
            .is_some_and(|s| s.insert(name.to_string()))
    }

    /// The argument expressions of a call to the built-in `print`, when
    /// `id` is one. A program-defined `print` function shadows the built-in.
    fn print_call(&self, id: NodeId) -> Result<Option<Vec<NodeId>>, Error> {
        if self.node(id).node_type != NodeType::CALL || self.functions.contains("print") {
            return Ok(None);
        }
        let parts = self.structural(id);
        let Some((&callee, arguments)) = parts.split_first() else {
            return Ok(None);
        };
        if self.node(callee).node_type != NodeType::NAME
            || self.text(callee, AttributeKey::Identifier) != Some("print")
        {
            return Ok(None);
        }
        arguments
            .iter()
            .map(|&a| self.argument(a))
            .collect::<Result<_, _>>()
            .map(Some)
    }

    /// The expression of a positional `Argument`.
    fn argument(&self, id: NodeId) -> Result<NodeId, Error> {
        if self.node(id).node_type != NodeType::ARGUMENT {
            return Err(self.unexpected(id, "where a call Argument was expected"));
        }
        if let Some(keyword) = self.text(id, AttributeKey::Keyword) {
            return Err(
                self.unsupported(id, format!("keyword argument {keyword:?} is not supported"))
            );
        }
        self.single(id)
    }

    fn expression(&self, id: NodeId) -> Result<Expression, Error> {
        let node = self.node(id);
        let span = node.span;
        let kind = if node.node_type == NodeType::NAME {
            ExpressionKind::Name(self.identifier(id, AttributeKey::Identifier)?)
        } else if node.node_type == NodeType::LITERAL {
            ExpressionKind::Literal(self.literal(id)?)
        } else if node.node_type == NodeType::CALL {
            let parts = self.structural(id);
            let Some((&callee, arguments)) = parts.split_first() else {
                return Err(self.unsupported(id, "a Call needs a callee"));
            };
            if self.node(callee).node_type != NodeType::NAME {
                return Err(self.unsupported(callee, "only calls to named functions are supported"));
            }
            let function = self.identifier(callee, AttributeKey::Identifier)?;
            if function == "print" && !self.functions.contains("print") {
                return Err(self.unsupported(id, "print returns no value; call it as a statement"));
            }
            let arguments = arguments
                .iter()
                .map(|&a| self.argument(a).and_then(|e| self.expression(e)))
                .collect::<Result<_, _>>()?;
            ExpressionKind::Call {
                function,
                arguments,
            }
        } else if node.node_type == NodeType::GROUP {
            return self.group(id);
        } else {
            return Err(self.unexpected(id, "where an expression was expected"));
        };
        Ok(Expression::new(kind, span))
    }

    /// An operator `Group` (spec 0001 §5.2: `role` = `binop:+` and so on), or
    /// a parenthesized expression.
    fn group(&self, id: NodeId) -> Result<Expression, Error> {
        // The role as written, for messages.
        let role = self.text(id, AttributeKey::Role).unwrap_or("");
        let parts = self.structural(id);
        match GroupRole::parse(role) {
            GroupRole::Paren => match parts.as_slice() {
                [inner] => self.expression(*inner),
                _ => {
                    Err(self.unsupported(id, "a parenthesized Group holds exactly one expression"))
                }
            },
            GroupRole::Binary(op) => self.binary(id, role, op, &parts),
            GroupRole::Unary(op) => self.unary(id, role, op, &parts),
            GroupRole::Other(_) => {
                Err(self.unsupported(id, format!("Group role {role:?} has no Rust translation")))
            }
        }
    }

    fn binary(
        &self,
        id: NodeId,
        role: &str,
        op: BinaryOperator,
        parts: &[NodeId],
    ) -> Result<Expression, Error> {
        let span = self.node(id).span;
        let op = binary_op(op).ok_or_else(|| {
            self.unsupported(
                id,
                format!("binary operator {:?} is not supported", op.as_str()),
            )
        })?;
        let [left, right] = parts else {
            return Err(self.unsupported(
                id,
                format!("binary operator {role:?} needs exactly two operands"),
            ));
        };
        Ok(Expression::new(
            ExpressionKind::Binary {
                op,
                left: Box::new(self.expression(*left)?),
                right: Box::new(self.expression(*right)?),
            },
            span,
        ))
    }

    fn unary(
        &self,
        id: NodeId,
        role: &str,
        op: UnaryOperator,
        parts: &[NodeId],
    ) -> Result<Expression, Error> {
        let span = self.node(id).span;
        let op = match op {
            UnaryOperator::Negate => UnaryOp::Negate,
            UnaryOperator::Not => UnaryOp::Not,
            UnaryOperator::Plus | UnaryOperator::Invert => {
                return Err(self.unsupported(
                    id,
                    format!("unary operator {:?} is not supported", op.as_str()),
                ));
            }
        };
        let [operand] = parts else {
            return Err(self.unsupported(
                id,
                format!("unary operator {role:?} needs exactly one operand"),
            ));
        };
        Ok(Expression::new(
            ExpressionKind::Unary {
                op,
                operand: Box::new(self.expression(*operand)?),
            },
            span,
        ))
    }

    fn literal(&self, id: NodeId) -> Result<Literal, Error> {
        let spelling = self
            .text(id, AttributeKey::Kind)
            .ok_or_else(|| self.unsupported(id, "a Literal needs a kind attribute"))?;
        let kind = self.node(id).literal_kind();
        if kind == Some(LiteralKind::None) {
            return Ok(Literal::Unit);
        }
        let text = self.literal_text(id)?;
        let decoded = match kind {
            Some(LiteralKind::Number) => literal_text::number(&text),
            Some(LiteralKind::Boolean) => literal_text::boolean(&text),
            Some(LiteralKind::String) => literal_text::string(&text).map(Literal::String),
            Some(LiteralKind::None) => Ok(Literal::Unit),
            None => Err(format!("unknown literal kind {spelling:?}")),
        };
        decoded.map_err(|message| self.unsupported(id, message))
    }

    /// A literal's spelling: its `text` attribute when present (trees built
    /// without source text, such as UAST notation, carry it there), else its
    /// token children's text, else the source text of its own span.
    fn literal_text(&self, id: NodeId) -> Result<String, Error> {
        if let Some(text) = self.text(id, AttributeKey::Text) {
            return Ok(text.to_string());
        }
        let node = self.node(id);
        let tokens: Vec<Span> = node
            .children
            .iter()
            .map(|&c| self.node(c))
            .filter(|c| c.node_type == NodeType::TOKEN)
            .map(|c| c.span)
            .collect();
        let spans = if tokens.is_empty() {
            vec![node.span]
        } else {
            tokens
        };
        let mut text = String::new();
        for span in spans {
            let slice = usize::try_from(span.start)
                .ok()
                .zip(usize::try_from(span.end).ok())
                .and_then(|(start, end)| self.source.get(start..end))
                .ok_or_else(|| {
                    Error::Input(format!(
                        "span {}..{} of a Literal is outside the source text; pass the source the tree was parsed from",
                        span.start, span.end
                    ))
                })?;
            text.push_str(slice);
        }
        Ok(text)
    }

    /// An identifier attribute, checked to be spellable in Rust.
    fn identifier(&self, id: NodeId, key: AttributeKey) -> Result<String, Error> {
        let name = self.text(id, key).ok_or_else(|| {
            self.unsupported(
                id,
                format!("{} needs a {key} attribute", self.type_name(id)),
            )
        })?;
        let mut chars = name.chars();
        let valid = chars
            .next()
            .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
            && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
            && !matches!(name, "_" | "self" | "Self" | "super" | "crate" | "None");
        if !valid {
            return Err(
                self.unsupported(id, format!("identifier {name:?} cannot be spelled in Rust"))
            );
        }
        Ok(name.to_string())
    }

    fn type_hint(&self, id: NodeId, key: AttributeKey) -> Result<Option<ValueType>, Error> {
        match self.node(id).attribute(key) {
            None => Ok(None),
            Some(AttributeValue::Text(spelling)) => SignatureHints::parse_type(spelling)
                .map(Some)
                .ok_or_else(|| {
                    self.unsupported(
                        id,
                        format!("type {spelling:?} is not a supported scalar type"),
                    )
                }),
            Some(_) => Err(self.unsupported(id, format!("the {key} attribute must be text"))),
        }
    }

    fn single(&self, id: NodeId) -> Result<NodeId, Error> {
        match self.structural(id).as_slice() {
            [only] => Ok(*only),
            _ => Err(self.unsupported(
                id,
                format!("{} needs exactly one expression", self.type_name(id)),
            )),
        }
    }

    fn structural(&self, id: NodeId) -> Vec<NodeId> {
        self.node(id)
            .children
            .iter()
            .copied()
            .filter(|&c| self.node(c).node_type != NodeType::TOKEN)
            .collect()
    }

    fn text(&self, id: NodeId, key: AttributeKey) -> Option<&'a str> {
        self.tree
            .node(id)
            .attribute(key)
            .and_then(AttributeValue::as_text)
    }

    fn flag(&self, id: NodeId, key: AttributeKey) -> bool {
        matches!(
            self.node(id).attribute(key),
            Some(AttributeValue::Flag(true))
        )
    }

    fn node(&self, id: NodeId) -> &'a Node {
        self.tree.node(id)
    }

    fn type_name(&self, id: NodeId) -> String {
        let node_type = self.node(id).node_type;
        match node_type.name() {
            Some(name) if node_type == NodeType::GROUP => match self.text(id, AttributeKey::Role) {
                Some(role) => format!("{name}(role={role:?})"),
                None => name.to_string(),
            },
            Some(name) => name.to_string(),
            None => format!("dialect node {:?}:{}", node_type.dialect, node_type.type_id),
        }
    }

    fn unexpected(&self, id: NodeId, place: &str) -> Error {
        let what = self.type_name(id);
        let message = if self.node(id).node_type == NodeType::ERROR {
            "the tree contains an Error node (source that did not parse)".to_string()
        } else if self.node(id).node_type == NodeType::HOLE {
            "the tree contains a Hole".to_string()
        } else {
            format!("{what} {place} has no Rust translation")
        };
        self.unsupported(id, message)
    }

    fn unsupported(&self, id: NodeId, message: impl Into<String>) -> Error {
        Error::unsupported(self.node(id).span, message)
    }
}

/// The semantic operator of a spine operator, for those this lowering
/// supports.
fn binary_op(op: BinaryOperator) -> Option<BinaryOp> {
    Some(match op {
        BinaryOperator::Add => BinaryOp::Add,
        BinaryOperator::Subtract => BinaryOp::Subtract,
        BinaryOperator::Multiply => BinaryOp::Multiply,
        BinaryOperator::Divide => BinaryOp::Divide,
        BinaryOperator::FloorDivide => BinaryOp::FloorDivide,
        BinaryOperator::Modulo => BinaryOp::Modulo,
        BinaryOperator::Equal => BinaryOp::Equal,
        BinaryOperator::NotEqual => BinaryOp::NotEqual,
        BinaryOperator::Less => BinaryOp::Less,
        BinaryOperator::LessEqual => BinaryOp::LessEqual,
        BinaryOperator::Greater => BinaryOp::Greater,
        BinaryOperator::GreaterEqual => BinaryOp::GreaterEqual,
        BinaryOperator::And => BinaryOp::And,
        BinaryOperator::Or => BinaryOp::Or,
        BinaryOperator::Power
        | BinaryOperator::MatrixMultiply
        | BinaryOperator::ShiftLeft
        | BinaryOperator::ShiftRight
        | BinaryOperator::BitAnd
        | BinaryOperator::BitOr
        | BinaryOperator::BitXor
        | BinaryOperator::In
        | BinaryOperator::NotIn
        | BinaryOperator::Is
        | BinaryOperator::IsNot => return None,
    })
}
