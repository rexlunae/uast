use std::collections::HashMap;

use uast_semantic::{
    BinaryOp, Expression, ExpressionKind, Literal, Program, Statement, UnaryOp, ValueType,
};

use crate::{Error, SignatureHints};

/// Fills in the parameter and return types a tree did not state.
///
/// The IR has only scalar types, so inference is unification over type
/// variables that each settle on one `ValueType`. Constraints come from
/// literals, operators, conditions, call arguments and returns. Conflicts are
/// left for `Program::check`, which reports them with spans; a type that no
/// constraint determines is an error, never a guess.
pub(crate) struct Inference {
    parent: Vec<usize>,
    known: Vec<Option<ValueType>>,
    signatures: HashMap<String, (Vec<usize>, usize)>,
    scopes: Vec<HashMap<String, usize>>,
    current_return: Option<usize>,
}

impl Inference {
    pub(crate) fn run(program: &mut Program, hints: &[SignatureHints]) -> Result<(), Error> {
        let mut inference = Self {
            parent: Vec::new(),
            known: Vec::new(),
            signatures: HashMap::new(),
            scopes: Vec::new(),
            current_return: None,
        };
        for (function, hint) in program.functions.iter().zip(hints) {
            let parameters = hint.parameters.iter().map(|&t| inference.var(t)).collect();
            let returns = inference.var(hint.returns);
            inference
                .signatures
                .insert(function.name.clone(), (parameters, returns));
        }
        for function in &program.functions {
            let (parameters, returns) = inference.signatures[&function.name].clone();
            inference.scopes = vec![
                function
                    .parameters
                    .iter()
                    .zip(parameters)
                    .map(|(p, v)| (p.name.clone(), v))
                    .collect(),
            ];
            inference.current_return = Some(returns);
            inference.block(&function.body, false);
        }
        inference.scopes = vec![HashMap::new()];
        inference.current_return = None;
        inference.block(&program.body, false);

        for (function, hint) in program.functions.iter_mut().zip(hints) {
            let (parameters, returns) = inference.signatures[&function.name].clone();
            for (parameter, var) in function.parameters.iter_mut().zip(parameters) {
                parameter.value_type = inference.resolved(var).ok_or_else(|| {
                    Error::unsupported(
                        parameter.span,
                        format!(
                            "cannot determine the type of parameter {:?} of {:?}: give it a type attribute or call the function",
                            parameter.name, function.name
                        ),
                    )
                })?;
            }
            function.return_type = match inference.resolved(returns) {
                Some(t) => t,
                None if !returns_a_value(&function.body) => ValueType::Unit,
                None => {
                    return Err(Error::unsupported(
                        hint.span,
                        format!(
                            "cannot determine the return type of {:?}: give it a returns attribute",
                            function.name
                        ),
                    ));
                }
            };
        }
        Ok(())
    }

    fn var(&mut self, known: Option<ValueType>) -> usize {
        self.parent.push(self.parent.len());
        self.known.push(known);
        self.parent.len() - 1
    }

    fn find(&mut self, mut v: usize) -> usize {
        while self.parent[v] != v {
            self.parent[v] = self.parent[self.parent[v]];
            v = self.parent[v];
        }
        v
    }

    fn resolved(&mut self, v: usize) -> Option<ValueType> {
        let root = self.find(v);
        self.known[root]
    }

    fn unify(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return;
        }
        match (self.known[a], self.known[b]) {
            (Some(x), Some(y)) if x != y => {}
            (x, y) => {
                self.parent[b] = a;
                self.known[a] = x.or(y);
            }
        }
    }

    fn fixed(&mut self, v: usize, t: ValueType) {
        let fixed = self.var(Some(t));
        self.unify(v, fixed);
    }

    fn block(&mut self, body: &[Statement], scoped: bool) {
        if scoped {
            self.scopes.push(HashMap::new());
        }
        for statement in body {
            match statement {
                Statement::Let {
                    name,
                    value_type,
                    value,
                    ..
                } => {
                    let v = self.expression(value);
                    let v = v.unwrap_or_else(|| self.var(None));
                    if let Some(t) = value_type {
                        self.fixed(v, *t);
                    }
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), v);
                    }
                }
                Statement::Assign { name, value, .. } => {
                    let target = self.lookup(name);
                    if let (Some(target), Some(v)) = (target, self.expression(value)) {
                        self.unify(target, v);
                    }
                }
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    self.condition(condition);
                    self.block(then_body, true);
                    self.block(else_body, true);
                }
                Statement::While {
                    condition, body, ..
                } => {
                    self.condition(condition);
                    self.block(body, true);
                }
                Statement::Return { value } => {
                    if let (Some(v), Some(r)) = (self.expression(value), self.current_return) {
                        self.unify(v, r);
                    }
                }
                Statement::Print { values } => {
                    for value in values {
                        self.expression(value);
                    }
                }
                Statement::Assert { condition } => self.condition(condition),
                Statement::Evaluate { value } => {
                    self.expression(value);
                }
                Statement::Store { address, value, .. } => {
                    self.expression(address);
                    self.expression(value);
                }
                Statement::Set { value, .. } => {
                    self.expression(value);
                }
                Statement::Push { list, value } => {
                    self.expression(list);
                    self.expression(value);
                }
                Statement::Break { .. }
                | Statement::Continue { .. }
                | Statement::Goto { .. }
                | Statement::Label { .. } => {}
                // Dynamic statements have no static types to infer.
                Statement::ForEach { .. }
                | Statement::Try { .. }
                | Statement::Raise { .. }
                | Statement::Remove { .. }
                | Statement::Spread { .. }
                | Statement::Unbind { .. }
                | Statement::Match { .. }
                | Statement::Defer { .. }
                | Statement::TypedTry { .. }
                | Statement::TypedRaise { .. }
                | Statement::VolatileStore { .. }
                | Statement::Fence { .. }
                | Statement::MapInsert { .. }
                | Statement::SetInsert { .. }
                | Statement::ContainerRemove { .. }
                | Statement::Select { .. } => {}
            }
        }
        if scoped {
            self.scopes.pop();
        }
    }

    fn condition(&mut self, condition: &Expression) {
        if let Some(v) = self.expression(condition) {
            self.fixed(v, ValueType::Boolean);
        }
    }

    fn lookup(&self, name: &str) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    fn expression(&mut self, expression: &Expression) -> Option<usize> {
        match &expression.kind {
            ExpressionKind::Literal(literal) => Some(self.var(Some(match literal {
                Literal::Integer(_) => ValueType::Integer,
                Literal::Float(_) => ValueType::Float,
                Literal::Boolean(_) => ValueType::Boolean,
                Literal::String(_) => ValueType::String,
                Literal::Bytes(_) => ValueType::Bytes,
                Literal::Unit => ValueType::Unit,
                Literal::Fixed {
                    bits, signedness, ..
                } => ValueType::Fixed {
                    bits: *bits,
                    signedness: *signedness,
                },
                Literal::Char(_) => ValueType::Char,
                Literal::Decimal {
                    precision, scale, ..
                } => ValueType::Decimal {
                    precision: *precision,
                    scale: *scale,
                },
            }))),
            ExpressionKind::Name(name) => self.lookup(name),
            ExpressionKind::Call {
                function,
                arguments,
            } => {
                let signature = self.signatures.get(function).cloned();
                for (index, argument) in arguments.iter().enumerate() {
                    let v = self.expression(argument);
                    let parameter = signature.as_ref().and_then(|(p, _)| p.get(index).copied());
                    if let (Some(v), Some(p)) = (v, parameter) {
                        self.unify(v, p);
                    }
                }
                signature.map(|(_, r)| r)
            }
            ExpressionKind::Unary { op, operand } => {
                let v = self.expression(operand)?;
                match op {
                    UnaryOp::Negate | UnaryOp::BitNot => Some(v),
                    UnaryOp::Not => {
                        self.fixed(v, ValueType::Boolean);
                        Some(v)
                    }
                }
            }
            ExpressionKind::Convert { to, value } => {
                self.expression(value);
                Some(self.var(Some(*to)))
            }
            ExpressionKind::Load {
                value_type,
                address,
                ..
            } => {
                self.expression(address);
                Some(self.var(Some(*value_type)))
            }
            ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Text { .. }
            | ExpressionKind::Measure { .. }
            | ExpressionKind::Count { .. }
            | ExpressionKind::Duplicate { .. }
            | ExpressionKind::Move { .. }
            | ExpressionKind::Target { .. } => Some(self.var(None)),
            ExpressionKind::Record { value_type, .. }
            | ExpressionKind::Array { value_type, .. }
            | ExpressionKind::Zero(value_type)
            | ExpressionKind::Own { value_type, .. }
            | ExpressionKind::Repeat { value_type, .. }
            | ExpressionKind::Borrow { value_type, .. } => Some(self.var(Some(*value_type))),
            ExpressionKind::Resize { count, value, .. } => {
                self.expression(count);
                self.expression(value);
                Some(self.var(Some(ValueType::Unit)))
            }
            ExpressionKind::New { value_type, fields } => {
                for (_, value) in fields {
                    self.expression(value);
                }
                Some(self.var(Some(*value_type)))
            }
            ExpressionKind::Sequence {
                value_type,
                elements,
            } => {
                for element in elements {
                    self.expression(element);
                }
                Some(self.var(Some(*value_type)))
            }
            ExpressionKind::Length { value, value_type } => {
                self.expression(value);
                Some(self.var(Some(*value_type)))
            }
            ExpressionKind::Address(_) | ExpressionKind::FunctionAddress { .. } => {
                Some(self.var(Some(ValueType::Pointer)))
            }
            ExpressionKind::CallAddress {
                address,
                arguments,
                return_type,
            } => {
                self.expression(address);
                for argument in arguments {
                    self.expression(argument);
                }
                Some(self.var(Some(*return_type)))
            }
            // Dynamic expressions have no static type to infer.
            ExpressionKind::Map { .. }
            | ExpressionKind::Tuple { .. }
            | ExpressionKind::Function { .. }
            | ExpressionKind::Invoke { .. }
            | ExpressionKind::Conditional { .. }
            | ExpressionKind::Slice { .. }
            | ExpressionKind::Import { .. }
            | ExpressionKind::Namespace { .. }
            | ExpressionKind::Class { .. }
            | ExpressionKind::Bound { .. }
            | ExpressionKind::Assign { .. }
            | ExpressionKind::CheckedBinary { .. }
            | ExpressionKind::CheckedUnary { .. }
            | ExpressionKind::Variant { .. }
            | ExpressionKind::Some { .. }
            | ExpressionKind::None { .. }
            | ExpressionKind::Closure { .. }
            | ExpressionKind::CallValue { .. }
            | ExpressionKind::Share { .. }
            | ExpressionKind::CloneRef { .. }
            | ExpressionKind::Downgrade { .. }
            | ExpressionKind::Upgrade { .. }
            | ExpressionKind::CellNew { .. }
            | ExpressionKind::CellGet { .. }
            | ExpressionKind::CellSet { .. }
            | ExpressionKind::IsInstance { .. }
            | ExpressionKind::Downcast { .. }
            | ExpressionKind::Await { .. }
            | ExpressionKind::Yield { .. }
            | ExpressionKind::Atomic { .. }
            | ExpressionKind::VolatileLoad { .. }
            | ExpressionKind::Spawn { .. }
            | ExpressionKind::Join { .. }
            | ExpressionKind::ChannelNew { .. }
            | ExpressionKind::Send { .. }
            | ExpressionKind::Receive { .. }
            | ExpressionKind::TypedTuple { .. }
            | ExpressionKind::TypedMap { .. }
            | ExpressionKind::SetLiteral { .. }
            | ExpressionKind::MapGet { .. }
            | ExpressionKind::MapContains { .. }
            | ExpressionKind::ContainerLen { .. } => None,
            ExpressionKind::Binary { op, left, right } => {
                use BinaryOp as B;
                let l = self.expression(left);
                let r = self.expression(right);
                if matches!(op, B::ShiftLeft | B::ShiftRight | B::Power) {
                    // A shift amount's width is independent of the shifted value's,
                    // and so is an exponent's.
                    return l;
                }
                if matches!(op, B::In | B::NotIn | B::Is | B::IsNot) {
                    // Membership and identity compare values of unrelated types.
                    return Some(self.var(Some(ValueType::Boolean)));
                }
                if let (Some(l), Some(r)) = (l, r) {
                    self.unify(l, r);
                }
                let operand = l.or(r);
                match op {
                    B::Add
                    | B::Subtract
                    | B::Multiply
                    | B::Remainder
                    | B::BitAnd
                    | B::BitOr
                    | B::BitXor
                    | B::ShiftLeft
                    | B::ShiftRight
                    | B::Power => operand,
                    B::Divide => {
                        operand.inspect(|&v| self.fixed(v, ValueType::Float));
                        operand
                    }
                    B::FloorDivide | B::Modulo => {
                        operand.inspect(|&v| self.fixed(v, ValueType::Integer));
                        operand
                    }
                    B::And | B::Or => {
                        operand.inspect(|&v| self.fixed(v, ValueType::Boolean));
                        operand
                    }
                    B::Equal
                    | B::NotEqual
                    | B::Less
                    | B::LessEqual
                    | B::Greater
                    | B::GreaterEqual
                    | B::In
                    | B::NotIn
                    | B::Is
                    | B::IsNot => Some(self.var(Some(ValueType::Boolean))),
                }
            }
        }
    }
}

fn returns_a_value(body: &[Statement]) -> bool {
    body.iter().any(|s| match s {
        Statement::Return { value } => value.kind != ExpressionKind::Literal(Literal::Unit),
        Statement::If {
            then_body,
            else_body,
            ..
        } => returns_a_value(then_body) || returns_a_value(else_body),
        Statement::While { body, .. } => returns_a_value(body),
        _ => false,
    })
}
