use crate::liveness::Liveness;
use crate::names::{
    bodies, bodies_mut, calls, count, each_statement, expressions, expressions_mut, loads,
    mentions, reads, same, substitute, written,
};
use crate::prune::Prune;
use crate::{
    BinaryOp, Expression, ExpressionKind, Literal, Parameter, Signedness, Statement, UnaryOp,
    ValueType,
};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Folds one body into fewer, larger statements (plan step L5c); see
/// [`Program::simplify`](crate::Program::simplify).
pub(crate) struct Simplifier<'a> {
    /// The result type of each function the program defines or declares.
    returns: &'a HashMap<String, ValueType>,
    /// The type of each variable, where it is known.
    types: HashMap<String, Option<ValueType>>,
}

/// A constant's value, width and signedness, when it is at most 128 bits wide, so its
/// arithmetic wraps where `u128`'s does.
fn literal_bits(expression: &Expression) -> Option<(u128, u16, Signedness)> {
    match &expression.kind {
        ExpressionKind::Literal(Literal::Fixed {
            value,
            bits,
            signedness,
        }) if *bits <= 128 => Some((value.parse().ok()?, *bits, *signedness)),
        _ => None,
    }
}

fn mask(bits: u16) -> u128 {
    if bits >= 128 {
        u128::MAX
    } else {
        (1u128 << bits) - 1
    }
}

/// Whether `statement` only computes and writes, holding no statements and never
/// jumping.
fn straight(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Let { .. }
            | Statement::Assign { .. }
            | Statement::Store { .. }
            | Statement::Evaluate { .. }
            | Statement::Print { .. }
            | Statement::Assert { .. }
    )
}

impl<'a> Simplifier<'a> {
    /// Simplifies `body`, which takes `parameters`. A body that binds one name twice
    /// is left as it is.
    pub(crate) fn body(
        returns: &'a HashMap<String, ValueType>,
        parameters: &[Parameter],
        body: &mut Vec<Statement>,
    ) {
        let mut simplifier = Self {
            returns,
            types: HashMap::new(),
        };
        let mut unique = true;
        for parameter in parameters {
            unique &= simplifier
                .types
                .insert(parameter.name.clone(), Some(parameter.value_type))
                .is_none();
        }
        let mut lets = Vec::new();
        each_statement(body, &mut |statement| {
            if let Statement::Let {
                name,
                value_type,
                value,
                ..
            } = statement
            {
                lets.push((name.clone(), *value_type, value.clone()));
            }
        });
        for (name, value_type, _) in &lets {
            unique &= simplifier.types.insert(name.clone(), *value_type).is_none();
        }
        if !unique {
            return;
        }
        for (name, value_type, value) in &lets {
            if value_type.is_none() {
                let inferred = simplifier.type_of(value);
                simplifier.types.insert(name.clone(), inferred);
            }
        }
        loop {
            let mut changed = simplifier.shape(body);
            changed |= simplifier.peephole(body);
            let counts = Self::counts(body);
            let mut targets = HashSet::new();
            each_statement(body, &mut |statement| {
                if let Statement::Goto { label } = statement {
                    targets.insert(label.clone());
                }
            });
            let live = Liveness::of(body);
            changed |= simplifier.prune(body, &live, &counts, &targets);
            if !changed {
                let live = Liveness::of(body);
                changed = simplifier.fold(body, &live, &counts);
            }
            if !changed {
                break;
            }
        }
    }

    /// How many times `body` reads or writes each name.
    fn counts(body: &[Statement]) -> HashMap<String, usize> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        each_statement(body, &mut |statement| {
            let mut read = Vec::new();
            for expression in expressions(statement) {
                crate::names::each(expression, &mut |e| {
                    if let ExpressionKind::Name(name) = &e.kind {
                        read.push(name.clone());
                    }
                });
            }
            read.extend(written(statement).map(str::to_string));
            for name in read {
                *counts.entry(name).or_default() += 1;
            }
        });
        counts
    }

    fn type_of(&self, expression: &Expression) -> Option<ValueType> {
        match &expression.kind {
            ExpressionKind::Literal(literal) => Some(match literal {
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
            }),
            ExpressionKind::Name(name) => self.types.get(name).copied().flatten(),
            ExpressionKind::Binary { op, left, right } => match op {
                // Vectors compare lane by lane, into a vector of masks.
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                    if matches!(self.type_of(left), Some(ValueType::Vector { .. })) =>
                {
                    self.type_of(left)
                }
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::And
                | BinaryOp::Or => Some(ValueType::Boolean),
                // A number plus a pointer is a pointer, as the checker has it.
                BinaryOp::Add if self.type_of(right) == Some(ValueType::Pointer) => {
                    Some(ValueType::Pointer)
                }
                _ => self.type_of(left),
            },
            ExpressionKind::Unary { op, operand } => match op {
                UnaryOp::Not => Some(ValueType::Boolean),
                UnaryOp::Negate | UnaryOp::BitNot => self.type_of(operand),
            },
            ExpressionKind::Call { function, .. } => self.returns.get(function).copied(),
            ExpressionKind::FunctionAddress { .. } => Some(ValueType::Pointer),
            ExpressionKind::CallAddress { return_type, .. } => Some(*return_type),
            ExpressionKind::Convert { to, .. } => Some(*to),
            ExpressionKind::Load { value_type, .. } => Some(*value_type),
            ExpressionKind::Record { value_type, .. }
            | ExpressionKind::Array { value_type, .. }
            | ExpressionKind::Zero(value_type)
            | ExpressionKind::New { value_type, .. }
            | ExpressionKind::Sequence { value_type, .. }
            | ExpressionKind::Length { value_type, .. } => Some(*value_type),
            ExpressionKind::Address(_) => Some(ValueType::Pointer),
            ExpressionKind::Borrow { value_type, .. }
            | ExpressionKind::Own { value_type, .. }
            | ExpressionKind::Repeat { value_type, .. } => Some(*value_type),
            ExpressionKind::Resize { .. } => Some(ValueType::Unit),
            ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Text { .. }
            | ExpressionKind::Measure { .. }
            | ExpressionKind::Move { .. }
            | ExpressionKind::Target { .. } => None,
            ExpressionKind::Count { value_type, .. }
            | ExpressionKind::Duplicate { value_type, .. } => Some(*value_type),
            ExpressionKind::Bound { .. } => Some(ValueType::Boolean),
            ExpressionKind::Assign { value, .. } => self.type_of(value),
            ExpressionKind::Map { .. }
            | ExpressionKind::Tuple { .. }
            | ExpressionKind::Function { .. }
            | ExpressionKind::Invoke { .. }
            | ExpressionKind::Conditional { .. }
            | ExpressionKind::Slice { .. }
            | ExpressionKind::Import { .. }
            | ExpressionKind::Namespace { .. }
            | ExpressionKind::Class { .. } => Some(ValueType::Dynamic),
            ExpressionKind::CheckedBinary {
                result_type, left, ..
            } => result_type.or_else(|| self.type_of(left)),
            ExpressionKind::CheckedUnary {
                result_type,
                operand,
                ..
            } => result_type.or_else(|| self.type_of(operand)),
            ExpressionKind::Variant { value_type, .. }
            | ExpressionKind::Some { value_type, .. }
            | ExpressionKind::None { value_type }
            | ExpressionKind::Closure { value_type, .. }
            | ExpressionKind::Share { value_type, .. }
            | ExpressionKind::Downgrade { value_type, .. }
            | ExpressionKind::Upgrade { value_type, .. }
            | ExpressionKind::CellNew { value_type, .. }
            | ExpressionKind::Atomic { value_type, .. }
            | ExpressionKind::VolatileLoad { value_type, .. }
            | ExpressionKind::ChannelNew { value_type }
            | ExpressionKind::TypedTuple { value_type, .. }
            | ExpressionKind::TypedMap { value_type, .. }
            | ExpressionKind::SetLiteral { value_type, .. }
            | ExpressionKind::ContainerLen { value_type, .. } => Some(*value_type),
            ExpressionKind::Downcast { result_type, .. }
            | ExpressionKind::Spawn { result_type, .. }
            | ExpressionKind::Receive { result_type, .. }
            | ExpressionKind::MapGet { result_type, .. } => Some(*result_type),
            ExpressionKind::CloneRef { reference } => self.type_of(reference),
            ExpressionKind::IsInstance { .. } | ExpressionKind::MapContains { .. } => {
                Some(ValueType::Boolean)
            }
            ExpressionKind::CellSet { .. } | ExpressionKind::Send { .. } => Some(ValueType::Unit),
            ExpressionKind::CallValue { .. }
            | ExpressionKind::CellGet { .. }
            | ExpressionKind::Await { .. }
            | ExpressionKind::Yield { .. }
            | ExpressionKind::Join { .. } => None,
        }
    }

    /// Rewrites the control statements of `body`: a conditional with only an else arm tests the opposite;
    /// a `Continue` that ends a loop's body, directly or by ending an arm of the
    /// conditional that does, is dropped; and `while true { if c { break } ... }`
    /// becomes `while !c { ... }`.
    fn shape(&self, body: &mut [Statement]) -> bool {
        let mut changed = false;
        for statement in body.iter_mut() {
            match statement {
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } if then_body.is_empty() && !else_body.is_empty() => {
                    *condition = Self::not(condition.clone());
                    std::mem::swap(then_body, else_body);
                    changed = true;
                }
                Statement::While {
                    condition,
                    body: inner,
                    label,
                } => {
                    changed |= Self::drop_continue(inner, label);
                    let leaves = match inner.first() {
                        Some(Statement::If {
                            then_body,
                            else_body,
                            ..
                        }) if else_body.is_empty() => match then_body.as_slice() {
                            [Statement::Break { label: None }] => true,
                            [Statement::Break { label: Some(name) }] => {
                                label.as_ref() == Some(name)
                            }
                            _ => false,
                        },
                        _ => false,
                    };
                    if leaves && condition.kind == ExpressionKind::Literal(Literal::Boolean(true)) {
                        let Statement::If {
                            condition: test, ..
                        } = inner.remove(0)
                        else {
                            unreachable!("a conditional")
                        };
                        *condition = Self::not(test);
                        changed = true;
                    }
                }
                _ => {}
            }
            for inner in bodies_mut(statement) {
                changed |= self.shape(inner);
            }
        }
        changed
    }

    /// Drops the `Continue` of the loop labelled `label` that ends `body`, directly or
    /// by ending an arm of the conditional that does.
    fn drop_continue(body: &mut Vec<Statement>, label: &Option<String>) -> bool {
        match body.last_mut() {
            Some(Statement::Continue { label: None }) => {
                body.pop();
                true
            }
            Some(Statement::Continue { label: Some(name) }) if label.as_ref() == Some(name) => {
                body.pop();
                true
            }
            Some(Statement::If {
                then_body,
                else_body,
                ..
            }) => Self::drop_continue(then_body, label) | Self::drop_continue(else_body, label),
            _ => false,
        }
    }

    /// Simplifies each expression of `body` on its own.
    fn peephole(&self, body: &mut [Statement]) -> bool {
        let mut changed = false;
        for statement in body {
            for expression in expressions_mut(statement) {
                changed |= self.expression(expression);
            }
            for inner in bodies_mut(statement) {
                changed |= self.peephole(inner);
            }
        }
        changed
    }

    /// Simplifies `expression`, inside out.
    fn expression(&self, expression: &mut Expression) -> bool {
        let mut changed = match &mut expression.kind {
            ExpressionKind::Literal(_) | ExpressionKind::Name(_) => false,
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left) | self.expression(right)
            }
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Call { arguments, .. } => {
                arguments.iter_mut().fold(false, |changed, argument| {
                    self.expression(argument) | changed
                })
            }
            ExpressionKind::FunctionAddress { .. } => false,
            ExpressionKind::CallAddress {
                address, arguments, ..
            } => arguments
                .iter_mut()
                .fold(self.expression(address), |changed, argument| {
                    self.expression(argument) | changed
                }),
            ExpressionKind::Convert { value, .. } => self.expression(value),
            ExpressionKind::Load { address, .. } => self.expression(address),
            // Bodies with these are not simplified.
            ExpressionKind::Field { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Record { .. }
            | ExpressionKind::Array { .. }
            | ExpressionKind::Zero(_)
            | ExpressionKind::Address(_)
            | ExpressionKind::Target { .. }
            | ExpressionKind::Own { .. }
            | ExpressionKind::Repeat { .. }
            | ExpressionKind::Resize { .. }
            | ExpressionKind::Text { .. }
            | ExpressionKind::Measure { .. }
            | ExpressionKind::Count { .. }
            | ExpressionKind::Duplicate { .. }
            | ExpressionKind::Move { .. }
            | ExpressionKind::Borrow { .. }
            | ExpressionKind::New { .. }
            | ExpressionKind::Sequence { .. }
            | ExpressionKind::Length { .. }
            | ExpressionKind::Map { .. }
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
            | ExpressionKind::ContainerLen { .. } => false,
        };
        while let Some(simpler) = self.rewrite(expression) {
            *expression = simpler;
            changed = true;
        }
        changed
    }

    /// `expression` in a simpler form of the same value and type, when there is one.
    fn rewrite(&self, expression: &Expression) -> Option<Expression> {
        let span = expression.span;
        match &expression.kind {
            ExpressionKind::Convert { to, value } => {
                if self.type_of(value) == Some(*to) {
                    return Some((**value).clone());
                }
                match (&value.kind, to) {
                    // Bits are nonzero when either side of their `|` is, and one-bit
                    // values when both sides of their `&` are.
                    // `||` and `&&` may skip their right side, so it must not call.
                    (ExpressionKind::Binary { op, left, right }, ValueType::Boolean)
                        if !calls(right)
                            && (*op == BinaryOp::BitOr
                                || (*op == BinaryOp::BitAnd
                                    && matches!(
                                        self.type_of(left),
                                        Some(ValueType::Fixed { bits: 1, .. })
                                    ))) =>
                    {
                        let test = |side: &Expression| {
                            Box::new(Expression::new(
                                ExpressionKind::Convert {
                                    to: ValueType::Boolean,
                                    value: Box::new(side.clone()),
                                },
                                side.span,
                            ))
                        };
                        Some(Expression::new(
                            ExpressionKind::Binary {
                                op: if *op == BinaryOp::BitOr {
                                    BinaryOp::Or
                                } else {
                                    BinaryOp::And
                                },
                                left: test(left),
                                right: test(right),
                            },
                            span,
                        ))
                    }
                    // The low bits of a sum, difference, product or bitwise result
                    // are those of its operands' low bits.
                    (
                        ExpressionKind::Binary {
                            op:
                                op @ (BinaryOp::Add
                                | BinaryOp::Subtract
                                | BinaryOp::Multiply
                                | BinaryOp::BitAnd
                                | BinaryOp::BitOr
                                | BinaryOp::BitXor),
                            left,
                            right,
                        },
                        ValueType::Fixed { bits, .. },
                    ) if matches!(
                        self.type_of(left),
                        Some(ValueType::Fixed { bits: wider, .. }) if wider > *bits
                    ) && matches!(self.type_of(right), Some(ValueType::Fixed { .. })) =>
                    {
                        let low = |side: &Expression| {
                            Box::new(Expression::new(
                                ExpressionKind::Convert {
                                    to: *to,
                                    value: Box::new(side.clone()),
                                },
                                side.span,
                            ))
                        };
                        Some(Expression::new(
                            ExpressionKind::Binary {
                                op: *op,
                                left: low(left),
                                right: low(right),
                            },
                            span,
                        ))
                    }
                    // A Boolean as bits, then as other bits: 0 or 1 either way.
                    (
                        ExpressionKind::Convert {
                            to: ValueType::Fixed { .. },
                            value: inner,
                        },
                        ValueType::Fixed { .. },
                    ) if self.type_of(inner) == Some(ValueType::Boolean) => Some(Expression::new(
                        ExpressionKind::Convert {
                            to: *to,
                            value: inner.clone(),
                        },
                        span,
                    )),
                    // A Boolean to bits and back.
                    (
                        ExpressionKind::Convert {
                            to: middle,
                            value: inner,
                        },
                        ValueType::Boolean,
                    ) if matches!(middle, ValueType::Fixed { .. })
                        && self.type_of(inner) == Some(ValueType::Boolean) =>
                    {
                        Some((**inner).clone())
                    }
                    // Bits kept through a conversion at least as wide as the result.
                    (
                        ExpressionKind::Convert {
                            to: ValueType::Fixed { bits: middle, .. },
                            value: inner,
                        },
                        ValueType::Fixed { bits, .. },
                    ) if middle >= bits
                        && matches!(self.type_of(inner), Some(ValueType::Fixed { .. })) =>
                    {
                        Some(Expression::new(
                            ExpressionKind::Convert {
                                to: *to,
                                value: inner.clone(),
                            },
                            span,
                        ))
                    }
                    // A small constant read as signed.
                    (
                        ExpressionKind::Literal(Literal::Fixed {
                            signedness: Signedness::Unsigned,
                            ..
                        }),
                        ValueType::Fixed {
                            bits,
                            signedness: Signedness::Signed,
                        },
                    ) => {
                        let (value, _, _) = literal_bits(value)?;
                        (*bits <= 128 && value <= mask(*bits) >> 1).then(|| {
                            Expression::new(
                                ExpressionKind::Literal(Literal::Fixed {
                                    value: value.to_string(),
                                    bits: *bits,
                                    signedness: Signedness::Signed,
                                }),
                                span,
                            )
                        })
                    }
                    (
                        ExpressionKind::Literal(Literal::Fixed {
                            signedness: Signedness::Unsigned,
                            ..
                        }),
                        ValueType::Fixed {
                            bits,
                            signedness: Signedness::Unsigned,
                        },
                    ) => {
                        let (value, _, _) = literal_bits(value)?;
                        Some(Expression::new(
                            ExpressionKind::Literal(Literal::Fixed {
                                value: (value & mask(*bits)).to_string(),
                                bits: *bits,
                                signedness: Signedness::Unsigned,
                            }),
                            span,
                        ))
                    }
                    _ => None,
                }
            }
            ExpressionKind::Binary { op, left, right } => {
                if let Some(folded) = Self::fold_constants(*op, left, right) {
                    return Some(Expression::new(folded, span));
                }
                // The rules that read an operand once where it was read twice keep
                // every call.
                let calling = calls(left) || calls(right);
                if let Some(compared) = self.compared(*op, left, right).filter(|_| !calling) {
                    return Some(compared);
                }
                if matches!(op, BinaryOp::BitAnd | BinaryOp::BitOr) && same(left, right) && !calling
                {
                    return Some((**left).clone());
                }
                let constant = literal_bits(right);
                // A Boolean or one bit, compared with zero.
                if let (BinaryOp::Equal | BinaryOp::NotEqual, Some((0, _, _))) = (op, constant) {
                    let test = match &left.kind {
                        ExpressionKind::Convert { value: inner, .. }
                            if self.type_of(inner) == Some(ValueType::Boolean) =>
                        {
                            Some((**inner).clone())
                        }
                        _ if matches!(
                            self.type_of(left),
                            Some(ValueType::Fixed { bits: 1, .. })
                        ) =>
                        {
                            Some(Expression::new(
                                ExpressionKind::Convert {
                                    to: ValueType::Boolean,
                                    value: left.clone(),
                                },
                                span,
                            ))
                        }
                        _ => None,
                    };
                    if let Some(test) = test {
                        return Some(if *op == BinaryOp::Equal {
                            Self::not(test)
                        } else {
                            test
                        });
                    }
                }
                // Adding a constant above half its range subtracts its negation.
                if let (
                    BinaryOp::Add | BinaryOp::Subtract,
                    Some((value, bits, Signedness::Unsigned)),
                    Some(ValueType::Fixed { .. }),
                ) = (op, constant, self.type_of(left))
                    && value > mask(bits) >> 1
                    && value != (mask(bits) >> 1) + 1
                {
                    let negated = (mask(bits) - value).wrapping_add(1);
                    return Some(Expression::new(
                        ExpressionKind::Binary {
                            op: if *op == BinaryOp::Add {
                                BinaryOp::Subtract
                            } else {
                                BinaryOp::Add
                            },
                            left: left.clone(),
                            right: Box::new(Expression::new(
                                ExpressionKind::Literal(Literal::Fixed {
                                    value: negated.to_string(),
                                    bits,
                                    signedness: Signedness::Unsigned,
                                }),
                                right.span,
                            )),
                        },
                        span,
                    ));
                }
                match (op, constant) {
                    (
                        BinaryOp::Add
                        | BinaryOp::Subtract
                        | BinaryOp::BitOr
                        | BinaryOp::BitXor
                        | BinaryOp::ShiftLeft
                        | BinaryOp::ShiftRight,
                        Some((0, _, _)),
                    )
                    | (BinaryOp::Multiply, Some((1, _, _))) => Some((**left).clone()),
                    (BinaryOp::BitAnd, Some((value, bits, Signedness::Unsigned)))
                        if value == mask(bits) =>
                    {
                        Some((**left).clone())
                    }
                    // a - b == 0 exactly when a == b, wrapping or not.
                    (BinaryOp::Equal | BinaryOp::NotEqual, Some((0, _, _))) => match &left.kind {
                        ExpressionKind::Binary {
                            op: BinaryOp::Subtract,
                            left: a,
                            right: b,
                        } => Some(Expression::new(
                            ExpressionKind::Binary {
                                op: *op,
                                left: a.clone(),
                                right: b.clone(),
                            },
                            span,
                        )),
                        _ => None,
                    },
                    _ => None,
                }
            }
            ExpressionKind::Unary {
                op: UnaryOp::Not,
                operand,
            } => match &operand.kind {
                ExpressionKind::Unary {
                    op: UnaryOp::Not,
                    operand: inner,
                } => Some((**inner).clone()),
                ExpressionKind::Literal(Literal::Boolean(value)) => Some(Expression::new(
                    ExpressionKind::Literal(Literal::Boolean(!value)),
                    span,
                )),
                // The comparison that holds when this one does not, on the same
                // operands in the same order: they are integers, bits or pointers,
                // which are totally ordered.
                ExpressionKind::Binary {
                    op:
                        op @ (BinaryOp::Equal
                        | BinaryOp::NotEqual
                        | BinaryOp::Less
                        | BinaryOp::LessEqual
                        | BinaryOp::Greater
                        | BinaryOp::GreaterEqual),
                    left,
                    right,
                } if !matches!(
                    self.type_of(left),
                    Some(ValueType::Float | ValueType::Float32) | None
                ) =>
                {
                    let op = match op {
                        BinaryOp::Equal => BinaryOp::NotEqual,
                        BinaryOp::NotEqual => BinaryOp::Equal,
                        BinaryOp::Less => BinaryOp::GreaterEqual,
                        BinaryOp::LessEqual => BinaryOp::Greater,
                        BinaryOp::Greater => BinaryOp::LessEqual,
                        _ => BinaryOp::Less,
                    };
                    Some(Expression::new(
                        ExpressionKind::Binary {
                            op,
                            left: left.clone(),
                            right: right.clone(),
                        },
                        span,
                    ))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The comparison flags test: the sign of `a - b` against its overflow, as a
    /// signed `a < b`, and an unsigned `b <= a` with `a != b` as `b < a`.
    fn compared(&self, op: BinaryOp, left: &Expression, right: &Expression) -> Option<Expression> {
        let span = left.span;
        let binary = |op, left: Expression, right: Expression| {
            Expression::new(
                ExpressionKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            )
        };
        match op {
            BinaryOp::Equal | BinaryOp::NotEqual => {
                let (signed, a, b) = Self::sign_of_difference(left)?;
                if !Self::overflow_of_difference(right, signed, a, b) {
                    return None;
                }
                let convert = |value: &Expression| {
                    Expression::new(
                        ExpressionKind::Convert {
                            to: signed,
                            value: Box::new(value.clone()),
                        },
                        span,
                    )
                };
                Some(if op == BinaryOp::NotEqual {
                    binary(BinaryOp::Less, convert(a), convert(b))
                } else {
                    binary(BinaryOp::LessEqual, convert(b), convert(a))
                })
            }
            BinaryOp::And => {
                let strict = |at_most: &Expression, differs: &Expression| {
                    let ExpressionKind::Binary {
                        op: BinaryOp::LessEqual,
                        left: x,
                        right: y,
                    } = &at_most.kind
                    else {
                        return None;
                    };
                    let ExpressionKind::Binary {
                        op: BinaryOp::NotEqual,
                        left: p,
                        right: q,
                    } = &differs.kind
                    else {
                        return None;
                    };
                    ((same(x, p) && same(y, q)) || (same(x, q) && same(y, p)))
                        .then(|| binary(BinaryOp::Less, (**x).clone(), (**y).clone()))
                };
                strict(left, right).or_else(|| strict(right, left))
            }
            _ => None,
        }
    }

    /// `a` and `b` and the signed type, when `bit` is `u1(sN(a - b) < 0)`.
    fn sign_of_difference(bit: &Expression) -> Option<(ValueType, &Expression, &Expression)> {
        let ExpressionKind::Convert { value, .. } = &bit.kind else {
            return None;
        };
        let ExpressionKind::Binary {
            op: BinaryOp::Less,
            left,
            right,
        } = &value.kind
        else {
            return None;
        };
        if !Self::zero(right) {
            return None;
        }
        let ExpressionKind::Convert {
            to:
                signed @ ValueType::Fixed {
                    signedness: Signedness::Signed,
                    ..
                },
            value: difference,
        } = &left.kind
        else {
            return None;
        };
        let ExpressionKind::Binary {
            op: BinaryOp::Subtract,
            left: a,
            right: b,
        } = &difference.kind
        else {
            return None;
        };
        Some((*signed, a, b))
    }

    /// Whether `bit` is `u1(sN((a ^ b) & (a ^ (a - b))) < 0)`, the overflow of `a - b`.
    fn overflow_of_difference(
        bit: &Expression,
        signed: ValueType,
        a: &Expression,
        b: &Expression,
    ) -> bool {
        let ExpressionKind::Convert { value, .. } = &bit.kind else {
            return false;
        };
        let ExpressionKind::Binary {
            op: BinaryOp::Less,
            left,
            right,
        } = &value.kind
        else {
            return false;
        };
        let ExpressionKind::Convert { to, value: mixed } = &left.kind else {
            return false;
        };
        let ExpressionKind::Binary {
            op: BinaryOp::BitAnd,
            left: differ,
            right: changed,
        } = &mixed.kind
        else {
            return false;
        };
        let (
            ExpressionKind::Binary {
                op: BinaryOp::BitXor,
                left: a1,
                right: b1,
            },
            ExpressionKind::Binary {
                op: BinaryOp::BitXor,
                left: a2,
                right: difference,
            },
        ) = (&differ.kind, &changed.kind)
        else {
            return false;
        };
        let ExpressionKind::Binary {
            op: BinaryOp::Subtract,
            left: a3,
            right: b3,
        } = &difference.kind
        else {
            return false;
        };
        *to == signed
            && Self::zero(right)
            && [a1, a2, a3].iter().all(|x| same(x, a))
            && [b1, b3].iter().all(|x| same(x, b))
    }

    /// Whether `expression` is a zero constant, of either signedness.
    fn zero(expression: &Expression) -> bool {
        match &expression.kind {
            ExpressionKind::Literal(Literal::Fixed { value, .. }) => value == "0",
            ExpressionKind::Convert { value, .. } => Self::zero(value),
            _ => false,
        }
    }

    /// Whether `statement` holds a label a `Goto` names.
    fn holds_target(statement: &Statement, targets: &HashSet<String>) -> bool {
        let mut found = false;
        each_statement(std::slice::from_ref(statement), &mut |s| {
            found |= matches!(s, Statement::Label { name } if targets.contains(name));
        });
        found
    }

    fn not(value: Expression) -> Expression {
        let span = value.span;
        Expression::new(
            ExpressionKind::Unary {
                op: UnaryOp::Not,
                operand: Box::new(value),
            },
            span,
        )
    }

    /// `left op right` worked out, when both are unsigned constants.
    fn fold_constants(
        op: BinaryOp,
        left: &Expression,
        right: &Expression,
    ) -> Option<ExpressionKind> {
        let (a, bits, Signedness::Unsigned) = literal_bits(left)? else {
            return None;
        };
        let (b, _, Signedness::Unsigned) = literal_bits(right)? else {
            return None;
        };
        let value = match op {
            BinaryOp::Add => a.wrapping_add(b),
            BinaryOp::Subtract => a.wrapping_sub(b),
            BinaryOp::Multiply => a.wrapping_mul(b),
            BinaryOp::BitAnd => a & b,
            BinaryOp::BitOr => a | b,
            BinaryOp::BitXor => a ^ b,
            BinaryOp::ShiftLeft if b < u128::from(bits) => a << b,
            BinaryOp::ShiftRight if b < u128::from(bits) => a >> b,
            _ => return None,
        };
        Some(ExpressionKind::Literal(Literal::Fixed {
            value: (value & mask(bits)).to_string(),
            bits,
            signedness: Signedness::Unsigned,
        }))
    }

    /// Drops what nothing needs: writes no path reads, bindings nothing names, code
    /// after a jump until the next label a `Goto` names, empty conditionals and labels
    /// no `Goto` names.
    fn prune(
        &self,
        body: &mut Vec<Statement>,
        live: &Liveness,
        counts: &HashMap<String, usize>,
        targets: &HashSet<String>,
    ) -> bool {
        let mut actions = Vec::with_capacity(body.len());
        let mut reachable = true;
        for statement in body.iter() {
            let action = match statement {
                Statement::Label { name } if !targets.contains(name) => Prune::Drop,
                Statement::Label { .. } => {
                    reachable = true;
                    Prune::Keep
                }
                // A binding stays while anything names it, reached or not.
                Statement::Let { name, value, .. } if counts.get(name) == Some(&1) => {
                    if calls(value) && reachable {
                        Prune::Evaluate
                    } else {
                        Prune::Drop
                    }
                }
                Statement::Let { .. } => Prune::Keep,
                // A label a `Goto` names inside makes the rest reachable again.
                _ if !reachable && Self::holds_target(statement, targets) => {
                    reachable = true;
                    Prune::Keep
                }
                _ if !reachable => Prune::Drop,
                Statement::Assign { name, value, .. } if !live.after(statement).contains(name) => {
                    if calls(value) {
                        Prune::Evaluate
                    } else {
                        Prune::Drop
                    }
                }
                Statement::Evaluate { value } if !calls(value) => Prune::Drop,
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } if then_body.is_empty() && else_body.is_empty() => {
                    if calls(condition) {
                        Prune::Evaluate
                    } else {
                        Prune::Drop
                    }
                }
                _ => Prune::Keep,
            };
            if matches!(
                statement,
                Statement::Return { .. }
                    | Statement::Goto { .. }
                    | Statement::Break { .. }
                    | Statement::Continue { .. }
            ) {
                reachable = false;
            }
            actions.push(action);
        }
        let mut changed = false;
        for (statement, action) in body.iter_mut().zip(&actions) {
            if *action == Prune::Keep {
                for inner in bodies_mut(statement) {
                    changed |= self.prune(inner, live, counts, targets);
                }
            }
        }
        if actions.iter().all(|action| *action == Prune::Keep) {
            return changed;
        }
        let old = std::mem::take(body);
        for (statement, action) in old.into_iter().zip(actions) {
            match action {
                Prune::Keep => body.push(statement),
                Prune::Drop => {}
                Prune::Evaluate => {
                    let value = expressions(&statement)[0].clone();
                    body.push(Statement::Evaluate { value });
                }
            }
        }
        true
    }

    /// Folds at most one definition of `body` into its single use, or moves one dead
    /// binding to where its variable is first written, then does the same in each body
    /// inside.
    fn fold(
        &self,
        body: &mut Vec<Statement>,
        live: &Liveness,
        counts: &HashMap<String, usize>,
    ) -> bool {
        let mut changed = false;
        for i in 0..body.len() {
            if let Some(j) = self.foldable(body, i, live, counts) {
                let definition = body.remove(i);
                let binding = match &definition {
                    Statement::Let { value_type, .. } => Some(*value_type),
                    _ => None,
                };
                let (Statement::Let { name, value, .. } | Statement::Assign { name, value, .. }) =
                    definition
                else {
                    unreachable!("a definition")
                };
                for expression in expressions_mut(&mut body[j - 1]) {
                    substitute(expression, &name, &value);
                }
                // A binding folded into the next write to its variable binds there.
                if let (Some(value_type), Statement::Assign { name: written, .. }) =
                    (binding, &body[j - 1])
                    && *written == name
                {
                    let Statement::Assign { value, span, .. } = body.remove(j - 1) else {
                        unreachable!("an assignment")
                    };
                    body.insert(
                        j - 1,
                        Statement::Let {
                            name,
                            value_type,
                            value,
                            span,
                        },
                    );
                }
                changed = true;
                break;
            }
            if let Some(j) = self.movable(body, i, live) {
                let Statement::Let {
                    name, value_type, ..
                } = body.remove(i)
                else {
                    unreachable!("a binding")
                };
                let Statement::Assign { value, span, .. } = body.remove(j - 1) else {
                    unreachable!("an assignment")
                };
                let value_type = value_type.or(self.types.get(&name).copied().flatten());
                body.insert(
                    j - 1,
                    Statement::Let {
                        name,
                        value_type,
                        value,
                        span,
                    },
                );
                changed = true;
                break;
            }
        }
        for statement in body.iter_mut() {
            for inner in bodies_mut(statement) {
                changed |= self.fold(inner, live, counts);
            }
        }
        changed
    }

    /// The index of the statement the definition at `i` can fold into: the next one
    /// to name its variable, reading it once and leaving it dead, with nothing between
    /// them that jumps, changes what the definition reads, or, when it reads memory,
    /// stores or calls.
    fn foldable(
        &self,
        body: &[Statement],
        i: usize,
        live: &Liveness,
        counts: &HashMap<String, usize>,
    ) -> Option<usize> {
        let (name, value, binds) = match &body[i] {
            Statement::Let { name, value, .. } => (name, value, true),
            Statement::Assign { name, value, .. } => (name, value, false),
            _ => return None,
        };
        // Folding `x = f(x)` reads the `x` before it at the use, which nothing between
        // changes; a binding cannot read itself.
        if calls(value) || (binds && count(value, name) > 0) {
            return None;
        }
        let mut read = BTreeSet::new();
        reads(value, &mut read);
        let memory = loads(value);
        let calling = |statement: &Statement| expressions(statement).into_iter().any(calls);
        let mut j = i + 1;
        loop {
            let statement = body.get(j)?;
            if mentions(statement, name) > 0 {
                break;
            }
            if !straight(statement)
                || written(statement).is_some_and(|w| read.contains(w))
                || (memory && (matches!(statement, Statement::Store { .. }) || calling(statement)))
            {
                return None;
            }
            j += 1;
        }
        let target = &body[j];
        let uses: usize = expressions(target)
            .into_iter()
            .map(|e| count(e, name))
            .sum();
        if uses != 1 || (memory && calling(target)) {
            return None;
        }
        // A binding folded into the next write to its variable becomes that write's
        // binding, so what names the variable after still finds it.
        if binds && matches!(target, Statement::Assign { name: written, .. } if written == name) {
            return Some(j);
        }
        let dead = match target {
            Statement::Assign { name: written, .. } if written == name => true,
            Statement::Return { .. } => true,
            Statement::Let { name: written, .. } if written != name => {
                !live.after(target).contains(name)
            }
            Statement::Assign { .. }
            | Statement::Store { .. }
            | Statement::Evaluate { .. }
            | Statement::Print { .. }
            | Statement::Assert { .. } => !live.after(target).contains(name),
            Statement::If {
                then_body,
                else_body,
                ..
            } => {
                let after = live.after(target);
                bodies(target)
                    .into_iter()
                    .flatten()
                    .all(|s| mentions(s, name) == 0)
                    && !live.entry(then_body, after).contains(name)
                    && !live.entry(else_body, after).contains(name)
            }
            _ => false,
        };
        if !dead || (binds && counts.get(name) != Some(&2)) {
            return None;
        }
        Some(j)
    }

    /// The index of the assignment the binding at `i` can move to: a binding whose
    /// value nothing reads, of a known type, followed by straight-line statements that
    /// do not name it and then an assignment to it.
    fn movable(&self, body: &[Statement], i: usize, live: &Liveness) -> Option<usize> {
        let Statement::Let {
            name,
            value_type,
            value,
            ..
        } = &body[i]
        else {
            return None;
        };
        if calls(value) || live.after(&body[i]).contains(name) {
            return None;
        }
        value_type.or(self.types.get(name).copied().flatten())?;
        let mut j = i + 1;
        loop {
            let statement = body.get(j)?;
            if mentions(statement, name) > 0 {
                break;
            }
            if !straight(statement) {
                return None;
            }
            j += 1;
        }
        match &body[j] {
            Statement::Assign {
                name: written,
                value,
                ..
            } if written == name && count(value, name) == 0 => Some(j),
            _ => None,
        }
    }
}
