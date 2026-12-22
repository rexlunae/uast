use uast_semantic::{
    BinaryOp, Expression, ExpressionKind, Function, Literal, Signedness, Statement, UnaryOp,
    ValueType,
};

/// Writes a semantic function as C-like text, to read and to test the shape of.
pub struct Printer {
    out: String,
}

fn type_name(value_type: &ValueType) -> String {
    match value_type {
        ValueType::Fixed {
            bits,
            signedness: Signedness::Unsigned,
        } => format!("u{bits}"),
        ValueType::Fixed {
            bits,
            signedness: Signedness::Signed,
        } => format!("i{bits}"),
        other => format!("{other:?}").to_lowercase(),
    }
}

fn operator(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::FloorDivide => "//",
        BinaryOp::Modulo => "mod",
        BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Less => "<",
        BinaryOp::LessEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterEqual => ">=",
        BinaryOp::And => "&&",
        BinaryOp::Or => "||",
        BinaryOp::Remainder => "%",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::ShiftLeft => "<<",
        BinaryOp::ShiftRight => ">>",
        BinaryOp::Power => "**",
        BinaryOp::In => "in",
        BinaryOp::NotIn => "not in",
        BinaryOp::Is => "is",
        BinaryOp::IsNot => "is not",
    }
}

impl Printer {
    pub fn function(function: &Function) -> String {
        let mut printer = Self { out: String::new() };
        let parameters: Vec<String> = function
            .parameters
            .iter()
            .map(|p| format!("{}: {}", p.name, type_name(&p.value_type)))
            .collect();
        printer.out += &format!(
            "fn {}({}) -> {} {{\n",
            function.name,
            parameters.join(", "),
            type_name(&function.return_type)
        );
        printer.statements(&function.body, 1);
        printer.out += "}\n";
        printer.out
    }

    pub fn expression(expression: &Expression) -> String {
        match &expression.kind {
            ExpressionKind::Map { .. }
            | ExpressionKind::Tuple { .. }
            | ExpressionKind::Function { .. }
            | ExpressionKind::FunctionAddress { .. }
            | ExpressionKind::Invoke { .. }
            | ExpressionKind::CallAddress { .. }
            | ExpressionKind::Conditional { .. }
            | ExpressionKind::Slice { .. }
            | ExpressionKind::Import { .. }
            | ExpressionKind::Namespace { .. }
            | ExpressionKind::Class { .. }
            | ExpressionKind::Bound { .. }
            | ExpressionKind::Assign { .. } => format!("{:?}", expression.kind),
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
            | ExpressionKind::ContainerLen { .. } => format!("{:?}", expression.kind),
            ExpressionKind::Literal(literal) => match literal {
                Literal::Fixed { value, .. } | Literal::Integer(value) => value.clone(),
                Literal::Boolean(value) => value.to_string(),
                other => format!("{other:?}"),
            },
            ExpressionKind::Name(name) => name.clone(),
            ExpressionKind::Binary { op, left, right } => format!(
                "({} {} {})",
                Self::expression(left),
                operator(*op),
                Self::expression(right)
            ),
            ExpressionKind::Unary { op, operand } => {
                let op = match op {
                    UnaryOp::Negate => "-",
                    UnaryOp::Not => "!",
                    UnaryOp::BitNot => "~",
                };
                format!("{op}{}", Self::expression(operand))
            }
            ExpressionKind::Call {
                function,
                arguments,
            } => {
                let arguments: Vec<String> = arguments.iter().map(Self::expression).collect();
                format!("{function}({})", arguments.join(", "))
            }
            ExpressionKind::Convert { to, value } => {
                format!("{}({})", type_name(to), Self::expression(value))
            }
            ExpressionKind::Load {
                value_type,
                address,
                ..
            } => format!(
                "*({} *){}",
                type_name(value_type),
                Self::expression(address)
            ),
        }
    }

    fn line(&mut self, depth: usize, text: &str) {
        self.out += &"    ".repeat(depth);
        self.out += text;
        self.out += "\n";
    }

    fn statements(&mut self, body: &[Statement], depth: usize) {
        for statement in body {
            match statement {
                Statement::Set { .. } | Statement::Push { .. } => {
                    self.line(depth, &format!("{statement:?}"))
                }
                Statement::ForEach { .. }
                | Statement::Try { .. }
                | Statement::Raise { .. }
                | Statement::Remove { .. }
                | Statement::Spread { .. }
                | Statement::Unbind { .. } => self.line(depth, &format!("{statement:?}")),
                Statement::Let {
                    name,
                    value_type,
                    value,
                    ..
                } => {
                    let ty = value_type.map(|t| format!(": {}", type_name(&t)));
                    let text = format!(
                        "let {name}{} = {};",
                        ty.unwrap_or_default(),
                        Self::expression(value)
                    );
                    self.line(depth, &text);
                }
                Statement::Assign { name, value, .. } => {
                    let text = format!("{name} = {};", Self::expression(value));
                    self.line(depth, &text);
                }
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    self.line(depth, &format!("if {} {{", Self::expression(condition)));
                    self.statements(then_body, depth + 1);
                    if !else_body.is_empty() {
                        self.line(depth, "} else {");
                        self.statements(else_body, depth + 1);
                    }
                    self.line(depth, "}");
                }
                Statement::While {
                    condition,
                    body,
                    label,
                } => {
                    let label = label.as_ref().map(|l| format!("{l}: ")).unwrap_or_default();
                    let text = format!("{label}while {} {{", Self::expression(condition));
                    self.line(depth, &text);
                    self.statements(body, depth + 1);
                    self.line(depth, "}");
                }
                Statement::Return { value } => {
                    let text = format!("return {};", Self::expression(value));
                    self.line(depth, &text);
                }
                Statement::Print { values } => {
                    let values: Vec<String> = values.iter().map(Self::expression).collect();
                    self.line(depth, &format!("print({});", values.join(", ")));
                }
                Statement::Assert { condition } => {
                    let text = format!("assert({});", Self::expression(condition));
                    self.line(depth, &text);
                }
                Statement::Evaluate { value } => {
                    self.line(depth, &format!("{};", Self::expression(value)));
                }
                Statement::Store { address, value, .. } => {
                    let text = format!(
                        "*{} = {};",
                        Self::expression(address),
                        Self::expression(value)
                    );
                    self.line(depth, &text);
                }
                Statement::Break { label } => {
                    let text = format!("break {};", label.clone().unwrap_or_default());
                    self.line(depth, &text);
                }
                Statement::Continue { label } => {
                    let text = format!("continue {};", label.clone().unwrap_or_default());
                    self.line(depth, &text);
                }
                Statement::Goto { label } => self.line(depth, &format!("goto {label};")),
                Statement::Label { name } => {
                    self.line(depth.saturating_sub(1), &format!("{name}:"))
                }
                other => self.line(depth, &format!("{other:?}")),
            }
        }
    }
}
