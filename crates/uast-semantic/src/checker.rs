use crate::*;
use std::collections::HashMap;
use uast_core::Span;

struct Checker<'a> {
    functions: HashMap<&'a str, &'a Function>,
    scopes: Vec<HashMap<String, SymbolId>>,
    analysis: Analysis,
    errors: Vec<Diagnostic>,
}
pub(crate) fn check(program: &Program) -> Result<Analysis, Vec<Diagnostic>> {
    let mut c = Checker {
        functions: HashMap::new(),
        scopes: vec![],
        analysis: Analysis {
            symbols: vec![],
            references: vec![],
        },
        errors: vec![],
    };
    for f in &program.functions {
        if f.name.is_empty() || c.functions.insert(&f.name, f).is_some() {
            c.error(f.span, "empty or duplicate function name");
        }
    }
    for f in &program.functions {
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
                Statement::While { condition, body } => {
                    self.expect(condition, ValueType::Boolean);
                    self.block(body, returns, true);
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
                let Some(f) = self.functions.get(function.as_str()).copied() else {
                    self.error(expression.span, &format!("unknown function {function:?}"));
                    return None;
                };
                if f.parameters.len() != arguments.len() {
                    self.error(expression.span, "function argument count mismatch");
                }
                for (index, arg) in arguments.iter().enumerate() {
                    if let Some(param) = f.parameters.get(index) {
                        self.expect(arg, param.value_type);
                    } else {
                        self.expression(arg);
                    }
                }
                Some(f.return_type)
            }
            ExpressionKind::Unary { op, operand } => {
                let ty = self.expression(operand)?;
                if !matches!(
                    (op, ty),
                    (UnaryOp::Negate, T::Integer | T::Float) | (UnaryOp::Not, T::Boolean)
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
                if a != b {
                    self.error(
                        expression.span,
                        "binary operands have different types; insert an explicit conversion",
                    );
                    return None;
                }
                use BinaryOp as B;
                let ty = match op {
                    B::Add if matches!(a, T::Integer | T::Float | T::String) => a,
                    B::Subtract | B::Multiply if matches!(a, T::Integer | T::Float) => a,
                    B::Divide if a == T::Float => a,
                    B::FloorDivide | B::Modulo if a == T::Integer => a,
                    B::Equal | B::NotEqual => T::Boolean,
                    B::Less | B::LessEqual | B::Greater | B::GreaterEqual
                        if matches!(a, T::Integer | T::Float | T::String) =>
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
