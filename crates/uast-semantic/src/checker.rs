use crate::*;
use std::collections::{HashMap, HashSet};
use uast_core::Span;

/// A callable's signature: a defined function's or a declared one's.
type Signature<'a> = (&'a [Parameter], ValueType);

struct Checker<'a> {
    functions: HashMap<&'a str, Signature<'a>>,
    scopes: Vec<HashMap<String, SymbolId>>,
    /// The labels of the body being checked, and its enclosing loops' labels
    /// (`None` for an unlabelled loop), innermost last.
    labels: HashSet<String>,
    loops: Vec<Option<String>>,
    analysis: Analysis,
    errors: Vec<Diagnostic>,
}
pub(crate) fn check(program: &Program) -> Result<Analysis, Vec<Diagnostic>> {
    let mut c = Checker {
        functions: HashMap::new(),
        scopes: vec![],
        labels: HashSet::new(),
        loops: vec![],
        analysis: Analysis {
            symbols: vec![],
            references: vec![],
        },
        errors: vec![],
    };
    for f in &program.functions {
        if f.name.is_empty()
            || c.functions
                .insert(&f.name, (&f.parameters, f.return_type))
                .is_some()
        {
            c.error(f.span, "empty or duplicate function name");
        }
    }
    for d in &program.declarations {
        if d.name.is_empty()
            || c.functions
                .insert(&d.name, (&d.parameters, d.return_type))
                .is_some()
        {
            c.error(d.span, "empty or duplicate function name");
        }
    }
    for f in &program.functions {
        c.collect_labels(&f.body, f.span);
        c.scopes.push(HashMap::new());
        for p in &f.parameters {
            c.declare(&p.name, p.value_type, p.span);
        }
        let returns = c.block(&f.body, Some(f.return_type), false);
        if f.return_type != ValueType::Unit && !returns {
            c.error(f.span, "not all paths return a value");
        }
        c.scopes.pop();
    }
    c.collect_labels(&program.body, Span::EMPTY);
    c.block(&program.body, None, true);
    if c.errors.is_empty() {
        Ok(c.analysis)
    } else {
        Err(c.errors)
    }
}
impl Checker<'_> {
    fn error(&mut self, span: Span, message: &str) {
        self.errors.push(Diagnostic {
            span,
            message: message.into(),
        });
    }
    /// Gathers the labels of one body, so a `Goto` may jump forward.
    fn collect_labels(&mut self, body: &[Statement], span: Span) {
        fn walk(body: &[Statement], labels: &mut Vec<String>) {
            for statement in body {
                match statement {
                    Statement::Label { name } => labels.push(name.clone()),
                    Statement::If {
                        then_body,
                        else_body,
                        ..
                    } => {
                        walk(then_body, labels);
                        walk(else_body, labels);
                    }
                    Statement::While { body, .. } => walk(body, labels),
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        walk(body, &mut found);
        self.labels.clear();
        for label in found {
            if label.is_empty() || !self.labels.insert(label.clone()) {
                self.error(span, &format!("empty or duplicate label {label:?}"));
            }
        }
    }
    /// Whether a `Break` or `Continue` with `label` has a loop to act on.
    fn check_loop_exit(&mut self, label: &Option<String>, what: &str) {
        let found = match label {
            None => !self.loops.is_empty(),
            Some(label) => self.loops.iter().any(|l| l.as_ref() == Some(label)),
        };
        if !found {
            self.error(Span::EMPTY, &format!("{what} outside a loop it can name"));
        }
    }
    fn declare(&mut self, name: &str, ty: ValueType, span: Span) {
        if name.is_empty()
            || self.scopes.last().is_some_and(|s| s.contains_key(name))
            || self.functions.contains_key(name)
        {
            self.error(
                span,
                &format!("empty, duplicate, or function-conflicting binding {name:?}"),
            );
            return;
        }
        let Ok(index) = u32::try_from(self.analysis.symbols.len()) else {
            self.error(span, "too many symbols");
            return;
        };
        let id = SymbolId(index);
        self.analysis.symbols.push(Symbol {
            id,
            name: name.into(),
            value_type: ty,
            declaration: span,
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.into(), id);
        }
    }
    fn lookup(&mut self, name: &str, span: Span) -> Option<ValueType> {
        for scope in self.scopes.iter().rev() {
            if let Some(&symbol) = scope.get(name) {
                self.analysis.references.push(ResolvedName { span, symbol });
                return Some(self.analysis.symbols[symbol.0 as usize].value_type);
            }
        }
        self.error(span, &format!("unresolved name {name:?}"));
        None
    }
    fn expect(&mut self, value: &Expression, expected: ValueType) {
        if let Some(actual) = self.expression(value)
            && actual != expected
        {
            self.error(
                value.span,
                &format!("expected {expected:?}, found {actual:?}"),
            );
        }
    }
    fn block(&mut self, body: &[Statement], returns: Option<ValueType>, scoped: bool) -> bool {
        if scoped {
            self.scopes.push(HashMap::new());
        }
        let mut guaranteed = false;
        for statement in body {
            match statement {
                Statement::Let {
                    name,
                    value_type,
                    value,
                    span,
                } => {
                    if let Some(actual) = self.expression(value) {
                        if value_type.is_some_and(|t| t != actual) {
                            self.error(*span, "binding annotation does not match initializer");
                        }
                        self.declare(name, value_type.unwrap_or(actual), *span);
                    }
                }
                Statement::Assign { name, value, span } => {
                    let expected = self.lookup(name, *span);
                    let actual = self.expression(value);
                    if expected.is_some() && actual.is_some() && expected != actual {
                        self.error(*span, "assignment changes binding type");
                    }
                }
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    self.expect(condition, ValueType::Boolean);
                    let then_returns = self.block(then_body, returns, true);
                    let else_returns = self.block(else_body, returns, true);
                    guaranteed |= then_returns && else_returns;
                }
                Statement::While {
                    condition,
                    body,
                    label,
                } => {
                    self.expect(condition, ValueType::Boolean);
                    if label
                        .as_ref()
                        .is_some_and(|l| l.is_empty() || self.loops.contains(&Some(l.clone())))
                    {
                        self.error(condition.span, "empty or shadowing loop label");
                    }
                    self.loops.push(label.clone());
                    self.block(body, returns, true);
                    self.loops.pop();
                    // A `while true` no `break` leaves never ends.
                    let forever = condition.kind == ExpressionKind::Literal(Literal::Boolean(true));
                    guaranteed |= forever && !breaks(body, label.as_deref(), true);
                }
                Statement::Return { value } => {
                    if let Some(ty) = returns {
                        self.expect(value, ty);
                    } else {
                        self.error(value.span, "return outside function");
                    }
                    guaranteed = true;
                }
                Statement::Print { values } => {
                    for value in values {
                        self.expression(value);
                    }
                }
                Statement::Assert { condition } => self.expect(condition, ValueType::Boolean),
                Statement::Evaluate { value } => {
                    self.expression(value);
                }
                Statement::Store {
                    address,
                    value,
                    order,
                } => {
                    self.expect(address, ValueType::Pointer);
                    if let Some(ty) = self.expression(value) {
                        if !storable(ty) {
                            self.error(value.span, &format!("cannot store a {ty:?}"));
                        } else if order.is_some() != wider_than_a_byte(ty) {
                            self.error(value.span, "byte order stated for one byte, or missing");
                        }
                    }
                }
                Statement::Break { label } => self.check_loop_exit(label, "break"),
                Statement::Continue { label } => self.check_loop_exit(label, "continue"),
                Statement::Goto { label } => {
                    if !self.labels.contains(label) {
                        self.error(Span::EMPTY, &format!("goto unknown label {label:?}"));
                    }
                    // Control does not go on past a jump.
                    guaranteed = true;
                }
                // Control arrives here from a jump, whatever came before.
                Statement::Label { .. } => guaranteed = false,
            }
        }
        if scoped {
            self.scopes.pop();
        }
        guaranteed
    }
    fn expression(&mut self, expression: &Expression) -> Option<ValueType> {
        use ValueType as T;
        match &expression.kind {
            ExpressionKind::Literal(value) => Some(match value {
                Literal::Integer(s) => {
                    let digits = s.strip_prefix('-').unwrap_or(s);
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        self.error(expression.span, "invalid decimal integer literal");
                    }
                    T::Integer
                }
                Literal::Float(s) => {
                    if !s.parse::<f64>().is_ok_and(f64::is_finite) {
                        self.error(expression.span, "invalid finite binary64 literal");
                    }
                    T::Float
                }
                Literal::Boolean(_) => T::Boolean,
                Literal::String(_) => T::String,
                Literal::Unit => T::Unit,
                Literal::Fixed {
                    value,
                    bits,
                    signedness,
                } => {
                    let ty = T::Fixed {
                        bits: *bits,
                        signedness: *signedness,
                    };
                    if !fits(value, *bits, *signedness) {
                        self.error(expression.span, &format!("{value:?} does not fit {ty:?}"));
                    }
                    ty
                }
            }),
            ExpressionKind::Name(name) => self.lookup(name, expression.span),
            ExpressionKind::Call {
                function,
                arguments,
            } => {
                if self.scopes.iter().rev().any(|s| s.contains_key(function)) {
                    self.error(expression.span, "a local binding is not callable");
                    return None;
                }
                let Some((parameters, return_type)) =
                    self.functions.get(function.as_str()).copied()
                else {
                    self.error(expression.span, &format!("unknown function {function:?}"));
                    return None;
                };
                if parameters.len() != arguments.len() {
                    self.error(expression.span, "function argument count mismatch");
                }
                for (index, arg) in arguments.iter().enumerate() {
                    if let Some(param) = parameters.get(index) {
                        self.expect(arg, param.value_type);
                    } else {
                        self.expression(arg);
                    }
                }
                Some(return_type)
            }
            ExpressionKind::Convert { to, value } => {
                if matches!(to, T::Fixed { bits: 0, .. }) {
                    self.error(expression.span, "a fixed integer has at least one bit");
                }
                let from = self.expression(value)?;
                let allowed = match (from, *to) {
                    (a, b) if a == b => true,
                    (T::Fixed { .. }, T::Fixed { .. } | T::Boolean | T::Pointer) => true,
                    (T::Boolean | T::Integer | T::Pointer, T::Fixed { .. }) => true,
                    (T::Integer, T::Boolean) => true,
                    _ => false,
                };
                if !allowed {
                    self.error(
                        expression.span,
                        &format!("no conversion from {from:?} to {to:?}"),
                    );
                    return None;
                }
                Some(*to)
            }
            ExpressionKind::Load {
                value_type,
                address,
                order,
            } => {
                if storable(*value_type) && order.is_some() != wider_than_a_byte(*value_type) {
                    self.error(
                        expression.span,
                        "byte order stated for one byte, or missing",
                    );
                }
                self.expect(address, T::Pointer);
                if !storable(*value_type) || matches!(value_type, T::Fixed { bits: 0, .. }) {
                    self.error(expression.span, &format!("cannot load a {value_type:?}"));
                }
                Some(*value_type)
            }
            ExpressionKind::Unary { op, operand } => {
                let ty = self.expression(operand)?;
                if !matches!(
                    (op, ty),
                    (UnaryOp::Negate, T::Integer | T::Float | T::Fixed { .. })
                        | (UnaryOp::Not, T::Boolean)
                        | (UnaryOp::BitNot, T::Fixed { .. })
                ) {
                    self.error(expression.span, "invalid unary operand");
                    return None;
                }
                Some(ty)
            }
            ExpressionKind::Binary { op, left, right } => {
                let a = self.expression(left);
                let b = self.expression(right);
                let (Some(a), Some(b)) = (a, b) else {
                    return None;
                };
                use BinaryOp as B;
                // The operators whose operands may differ in type.
                match (op, a, b) {
                    (B::ShiftLeft | B::ShiftRight, T::Fixed { .. }, T::Fixed { .. }) => {
                        return Some(a);
                    }
                    (B::Add | B::Subtract, T::Pointer, T::Fixed { .. }) => return Some(a),
                    (B::Add, T::Fixed { .. }, T::Pointer) => return Some(b),
                    _ => {}
                }
                if a != b {
                    self.error(
                        expression.span,
                        "binary operands have different types; insert an explicit conversion",
                    );
                    return None;
                }
                let fixed = matches!(a, T::Fixed { .. });
                let ty = match op {
                    B::Add if matches!(a, T::Integer | T::Float | T::String) || fixed => a,
                    B::Subtract | B::Multiply if matches!(a, T::Integer | T::Float) || fixed => a,
                    B::Divide if a == T::Float || fixed => a,
                    B::FloorDivide | B::Modulo if a == T::Integer => a,
                    B::Remainder | B::BitAnd | B::BitOr | B::BitXor if fixed => a,
                    B::Equal | B::NotEqual => T::Boolean,
                    B::Less | B::LessEqual | B::Greater | B::GreaterEqual
                        if matches!(a, T::Integer | T::Float | T::String | T::Pointer) || fixed =>
                    {
                        T::Boolean
                    }
                    B::And | B::Or if a == T::Boolean => T::Boolean,
                    _ => {
                        self.error(
                            expression.span,
                            "operator is not defined for these scalar types",
                        );
                        return None;
                    }
                };
                Some(ty)
            }
        }
    }
}

/// Whether a `Break` in `body` leaves the loop labelled `label` whose body it is:
/// an unlabelled one when `innermost`, since it is not inside a nested loop.
fn breaks(body: &[Statement], label: Option<&str>, innermost: bool) -> bool {
    body.iter().any(|statement| match statement {
        Statement::Break { label: None } => innermost,
        Statement::Break { label: Some(name) } => Some(name.as_str()) == label,
        Statement::If {
            then_body,
            else_body,
            ..
        } => breaks(then_body, label, innermost) || breaks(else_body, label, innermost),
        Statement::While { body, .. } => breaks(body, label, false),
        _ => false,
    })
}

/// Whether a value of this type spans more than one byte, so its byte order matters.
fn wider_than_a_byte(ty: ValueType) -> bool {
    !matches!(ty, ValueType::Fixed { bits, .. } if bits <= 8)
}

/// Whether memory holds values of this type.
fn storable(ty: ValueType) -> bool {
    matches!(
        ty,
        ValueType::Fixed { .. } | ValueType::Pointer | ValueType::Float
    )
}

/// Whether the decimal `value` fits a `bits`-wide integer of this signedness.
fn fits(value: &str, bits: u16, signedness: Signedness) -> bool {
    let (negative, digits) = match value.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, value),
    };
    if bits == 0 || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    // Compare as decimal digit strings, so any width fits.
    let limit = |power: u16, minus_one: bool| {
        let mut digits = vec![1u8];
        for _ in 0..power {
            let mut carry = 0;
            for digit in digits.iter_mut() {
                let doubled = *digit * 2 + carry;
                *digit = doubled % 10;
                carry = doubled / 10;
            }
            if carry > 0 {
                digits.push(carry);
            }
        }
        if minus_one {
            // 2^n ends in 2, 4, 6 or 8, never 0, for n > 0, and is 1 for n = 0.
            digits[0] -= 1;
        }
        let text: String = digits.iter().rev().map(|d| char::from(b'0' + d)).collect();
        text
    };
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let at_most = |max: &str| (digits.len(), digits) <= (max.len(), max);
    match (signedness, negative) {
        (Signedness::Unsigned, true) => digits == "0",
        (Signedness::Unsigned, false) => at_most(&limit(bits, true)),
        (Signedness::Signed, false) => at_most(&limit(bits - 1, true)),
        (Signedness::Signed, true) => at_most(&limit(bits - 1, false)),
    }
}
