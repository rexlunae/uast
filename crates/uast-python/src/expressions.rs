//! Python expressions into the semantic IR.

use crate::comprehension::Comprehension;
use crate::intrinsic::Intrinsic;
use crate::ir::*;
use crate::lowering::{Lowering, R, binary_op, deeper};
use crate::strings::{prefix, unbrace, unescape, unescape_bytes};
use uast_core::{NodeId, Span};
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Literal, Place, Projection, Statement,
    UnaryOp,
};

impl Lowering<'_> {
    pub fn expression(&mut self, n: NodeId) -> R<Expression> {
        deeper(|| self.expression_on_stack(n))
    }

    fn expression_on_stack(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        Ok(match t.kind(n) {
            "identifier" => name(t.text(n), span),
            "integer" => {
                let text = t.text(n).replace('_', "");
                let text = text.trim_end_matches(['l', 'L']);
                let lower = text.to_ascii_lowercase();
                let value = if lower.len() > 1
                    && lower.starts_with('0')
                    && lower[1..].chars().all(|c| c.is_ascii_digit())
                {
                    // Python 2 octal, kept for old scripts.
                    format!("0o{}", &lower[1..])
                } else {
                    lower
                };
                e(K::Literal(Literal::Integer(value)), span)
            }
            "float" => e(K::Literal(Literal::Float(t.text(n).replace('_', ""))), span),
            "true" => e(K::Literal(Literal::Boolean(true)), span),
            "false" => e(K::Literal(Literal::Boolean(false)), span),
            "none" => none(span),
            "ellipsis" => name("Ellipsis", span),
            "string" => self.string(n)?,
            "concatenated_string" => {
                let mut parts = t.children(n).into_iter();
                let first = parts
                    .next()
                    .ok_or_else(|| self.error(n, "an empty string"))?;
                let mut value = self.string(first)?;
                for part in parts {
                    let part = self.string(part)?;
                    value = binary(BinaryOp::Add, value, part, span);
                }
                value
            }
            "parenthesized_expression" => {
                let inner = t.children(n)[0];
                self.expression(inner)?
            }
            "list" => self.sequence(n, Intrinsic::List)?,
            "tuple" | "expression_list" | "pattern_list" => {
                let tuple = self.sequence(n, Intrinsic::Tuple)?;
                match tuple.kind {
                    K::Sequence { elements, .. } => e(K::Tuple { elements }, span),
                    other => e(other, span),
                }
            }
            "set" => {
                let elements = self.sequence(n, Intrinsic::List)?;
                call("set", vec![elements], span)
            }
            "dictionary" => self.dictionary(n)?,
            "binary_operator" => {
                let operator = t.text(t.required(n, "operator")?);
                let op = binary_op(operator)
                    .ok_or_else(|| self.error(n, &format!("the operator {operator}")))?;
                let left = self.expression(t.required(n, "left")?)?;
                let right = self.expression(t.required(n, "right")?)?;
                crate::ir::operate(op, left, right, span)
            }
            "boolean_operator" => {
                let operator = t.text(t.required(n, "operator")?);
                let op = if operator == "and" {
                    BinaryOp::And
                } else {
                    BinaryOp::Or
                };
                let left = self.expression(t.required(n, "left")?)?;
                let right = self.expression(t.required(n, "right")?)?;
                binary(op, left, right, span)
            }
            "not_operator" => {
                let operand = self.expression(t.required(n, "argument")?)?;
                unary(UnaryOp::Not, operand, span)
            }
            "unary_operator" => {
                let operator = t.text(t.required(n, "operator")?);
                let operand = self.expression(t.required(n, "argument")?)?;
                match operator {
                    "-" => unary(UnaryOp::Negate, operand, span),
                    "~" => unary(UnaryOp::BitNot, operand, span),
                    _ => run(Intrinsic::Positive, vec![operand], span),
                }
            }
            "comparison_operator" => self.comparison(n)?,
            "conditional_expression" => {
                let parts = t.children(n);
                let then_value = self.expression(parts[0])?;
                let condition = self.expression(parts[1])?;
                let else_value = self.expression(parts[2])?;
                e(
                    K::Conditional {
                        condition: Box::new(condition),
                        then_value: Box::new(then_value),
                        else_value: Box::new(else_value),
                    },
                    span,
                )
            }
            "attribute" => {
                let object = self.expression(t.required(n, "object")?)?;
                let attribute = self.mangled(t.text(t.required(n, "attribute")?));
                field(object, &attribute, span)
            }
            "subscript" => {
                let value = self.expression(t.required(n, "value")?)?;
                let subscripts = t.fields(n, "subscript");
                if subscripts.len() == 1 && t.kind(subscripts[0]) == "slice" {
                    self.slice(value, subscripts[0])?
                } else {
                    let key = self.subscript_key(&subscripts, span)?;
                    index(value, key, span)
                }
            }
            "call" => self.call(n)?,
            "lambda" => {
                let mut setup = vec![];
                let parameters = self.parameters(t.field(n, "parameters"), &mut setup)?;
                let body = t.required(n, "body")?;
                let value = self.inside("<lambda>", |this| this.expression(body))?;
                let function = self.function_of(
                    "<lambda>",
                    parameters,
                    vec![Statement::Return { value }],
                    span,
                );
                let lambda = e(K::Function { name: function }, span);
                if setup.is_empty() {
                    lambda
                } else {
                    // Its defaults are worked out where the lambda is and
                    // given to a function, called on the spot, that makes
                    // the lambda, which sees them as its parameters; the
                    // lambda stays an expression.
                    let mut held = vec![];
                    let mut values = vec![];
                    for statement in setup {
                        let Statement::Let { name, value, .. } = statement else {
                            return Err(self.error(n, "a lambda default of this form"));
                        };
                        held.push(uast_semantic::Parameter::new(
                            &name,
                            uast_semantic::ValueType::Dynamic,
                            span,
                        ));
                        values.push(uast_semantic::Argument::Positional(value));
                    }
                    let body = vec![Statement::Return { value: lambda }];
                    let maker = self.function_of("lambda_defaults", held, body, span);
                    invoke(e(K::Function { name: maker }, span), values, span)
                }
            }
            "list_comprehension"
            | "set_comprehension"
            | "generator_expression"
            | "dictionary_comprehension" => self.comprehension(n)?,
            "keyword_argument" => return Err(self.error(n, "a keyword argument here")),
            "named_expression" => {
                let name = self.mangled(t.text(t.required(n, "name")?));
                let value = self.expression(t.required(n, "value")?)?;
                e(
                    K::Assign {
                        name,
                        value: Box::new(value),
                    },
                    span,
                )
            }
            "await" => return Err(self.error(n, "await")),
            "yield" => self.yield_expression(n)?,
            other => return Err(self.error(n, &format!("the expression {other}"))),
        })
    }

    /// A function of the program made from statements already lowered.
    pub(crate) fn function_of(
        &mut self,
        base: &str,
        parameters: Vec<uast_semantic::Parameter>,
        body: Vec<Statement>,
        span: Span,
    ) -> String {
        let qualified = self.fresh(&format!("{}#", self.qualified(base)));
        self.functions.push(uast_semantic::Function {
            name: qualified.clone(),
            parameters,
            return_type: uast_semantic::ValueType::Dynamic,
            body,
            span,
        });
        qualified
    }

    fn string(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let mut raw = false;
        let mut formatted = false;
        let mut is_bytes = false;
        let mut parts: Vec<Expression> = vec![];
        let mut text = String::new();
        for c in t.all_children(n) {
            match t.kind(c) {
                "string_start" => {
                    let p = prefix(t.text(c));
                    raw = p.contains('r');
                    formatted = p.contains('f');
                    is_bytes = p.contains('b');
                }
                "string_content" => {
                    let content = t.text(c);
                    let content = if raw {
                        content.to_string()
                    } else {
                        self.unescaped(c, is_bytes)?
                    };
                    text.push_str(&if formatted {
                        unbrace(&content)
                    } else {
                        content
                    });
                }
                "escape_sequence" => text.push_str(&self.unescaped(c, is_bytes)?),
                "interpolation" => {
                    let written = written(t, c);
                    text.push_str(written.unwrap_or_default());
                    if !text.is_empty() {
                        parts.push(string(&std::mem::take(&mut text), span));
                    }
                    parts.push(self.field_value(c, written.is_some())?);
                }
                _ => {}
            }
        }
        if is_bytes {
            // Bytes are never formatted; each character of the decoded text
            // is one byte (escapes give at most `\xff`).
            return Ok(bytes(&text, span));
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(string(&text, span));
        }
        let mut parts = parts.into_iter();
        let first = parts.next().unwrap_or_else(|| string("", span));
        Ok(parts.fold(first, |acc, p| binary(BinaryOp::Add, acc, p, span)))
    }

    /// The text of the string part `n` with its backslash escapes decoded,
    /// as a string's or as those of bytes.
    fn unescaped(&self, n: NodeId, is_bytes: bool) -> R<String> {
        let text = self.t.text(n);
        let decoded = if is_bytes {
            unescape_bytes(text)
        } else {
            unescape(text)
        };
        decoded.map_err(|message| self.error(n, &message))
    }

    /// The value of the f-string field `n` as the field says to format it:
    /// by its conversion (`!r`) and its format specifier. A field that
    /// writes its expression too (`shown`) and says neither gives the
    /// value's `repr`.
    fn field_value(&mut self, n: NodeId, shown: bool) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let value = self.expression(t.required(n, "expression")?)?;
        let conversion = t
            .field(n, "type_conversion")
            .map(|v| t.text(v).trim_start_matches('!'));
        let specifier = t.field(n, "format_specifier");
        let conversion = match (conversion, specifier) {
            (Some(conversion), _) => conversion,
            (None, None) if shown => "r",
            (None, _) => "",
        };
        let spec = match specifier {
            Some(s) => self.format_spec(s)?,
            None => string("", span),
        };
        Ok(run(
            Intrinsic::Format,
            vec![value, string(conversion, span), spec],
            span,
        ))
    }

    /// A format specifier's text, with the values of the fields in it
    /// (`{value:{width}}`).
    fn format_spec(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let whole = t.text(n);
        let within = |at: u64| usize::try_from(at - span.start).unwrap_or(whole.len());
        let mut parts = vec![];
        // Where the text not yet taken starts: after the colon, at first.
        let mut at = usize::from(whole.starts_with(':'));
        for c in t.all_children(n) {
            if !matches!(t.kind(c), "format_expression" | "interpolation") {
                continue;
            }
            let (from, to) = (within(t.span(c).start), within(t.span(c).end));
            // A field here writes its expression too when it says so
            // (`{value:{width=}}`), as one of the string itself does.
            let written = written(t, c);
            let mut text = whole.get(at..from).unwrap_or_default().to_string();
            text.push_str(written.unwrap_or_default());
            if !text.is_empty() {
                parts.push(string(&text, span));
            }
            parts.push(self.field_value(c, written.is_some())?);
            at = to;
        }
        match whole.get(at..) {
            Some(rest) if !rest.is_empty() || parts.is_empty() => parts.push(string(rest, span)),
            _ => {}
        }
        let mut parts = parts.into_iter();
        let first = parts.next().unwrap_or_else(|| string("", span));
        Ok(parts.fold(first, |acc, p| binary(BinaryOp::Add, acc, p, span)))
    }

    /// The elements of a list, tuple or set display; with a `*spread`, a
    /// call of the host's `builder` with them.
    fn sequence(&mut self, n: NodeId, builder: Intrinsic) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let children = t.children(n);
        if children.iter().any(|&c| t.kind(c) == "list_splat") {
            let mut arguments = vec![];
            for c in children {
                if t.kind(c) == "list_splat" {
                    arguments.push(Argument::Spread(self.expression(t.children(c)[0])?));
                } else {
                    arguments.push(Argument::Positional(self.expression(c)?));
                }
            }
            return Ok(invoke(intrinsic(builder, span), arguments, span));
        }
        let mut elements = vec![];
        for c in children {
            elements.push(self.expression(c)?);
        }
        Ok(list(elements, span))
    }

    fn dictionary(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let children = t.children(n);
        if children.iter().any(|&c| t.kind(c) == "dictionary_splat") {
            let mut arguments = vec![];
            for c in children {
                if t.kind(c) == "dictionary_splat" {
                    arguments.push(Argument::Positional(self.expression(t.children(c)[0])?));
                } else {
                    let key = self.expression(t.required(c, "key")?)?;
                    let value = self.expression(t.required(c, "value")?)?;
                    arguments.push(Argument::Positional(e(
                        K::Map {
                            entries: vec![(key, value)],
                        },
                        span,
                    )));
                }
            }
            return Ok(invoke(intrinsic(Intrinsic::Dict, span), arguments, span));
        }
        let mut entries = vec![];
        for c in children {
            let key = self.expression(t.required(c, "key")?)?;
            let value = self.expression(t.required(c, "value")?)?;
            entries.push((key, value));
        }
        Ok(e(K::Map { entries }, span))
    }

    /// `a < b <= c` holds when each comparison does.
    fn comparison(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let operands = t.unfielded(n);
        let operators = t.fields(n, "operators");
        if operands.len() != operators.len() + 1 {
            return Err(self.error(n, "a malformed comparison"));
        }
        let mut values = vec![];
        for &o in &operands {
            values.push(self.expression(o)?);
        }
        let mut ops = vec![];
        for &operator in &operators {
            let spelled = t
                .text(operator)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            ops.push(
                binary_op(&spelled)
                    .ok_or_else(|| self.error(operator, &format!("the comparison {spelled}")))?,
            );
        }
        if ops.len() == 1 {
            let right = values.pop().unwrap_or_else(|| none(span));
            let left = values.pop().unwrap_or_else(|| none(span));
            return Ok(binary(ops[0], left, right, span));
        }
        // A chain evaluates each operand once, and stops at the first
        // comparison that fails: in a namespace of its own, each operand is
        // bound to a temporary as it is reached, and the result is the last
        // comparison made.
        let result = self.fresh("compared");
        let temporaries: Vec<String> = (0..values.len()).map(|_| self.fresh("operand")).collect();
        let mut values = values.into_iter();
        let mut body: Vec<Statement> = vec![];
        for i in (1..temporaries.len()).rev() {
            let right = values.next_back().unwrap_or_else(|| none(span));
            let compared = binary(
                ops[i - 1],
                name(&temporaries[i - 1], span),
                name(&temporaries[i], span),
                span,
            );
            let mut step = vec![
                let_(&temporaries[i], right, span),
                assign(&result, compared, span),
            ];
            if !body.is_empty() {
                step.push(Statement::If {
                    condition: name(&result, span),
                    then_body: body,
                    else_body: vec![],
                });
            }
            body = step;
        }
        let first = values.next().unwrap_or_else(|| none(span));
        body.insert(0, let_(&temporaries[0], first, span));
        body.insert(0, let_(&result, none(span), span));
        let namespace = e(K::Namespace { body }, span);
        Ok(index(namespace, string(&result, span), span))
    }

    /// The start, stop and step of a slice, each `None` when left out.
    pub fn slice_bounds(&mut self, n: NodeId) -> R<[Expression; 3]> {
        let t = self.t;
        let span = t.span(n);
        let mut bounds = [none(span), none(span), none(span)];
        let mut at = 0;
        for c in t.all_children(n) {
            if t.kind(c) == ":" {
                at += 1;
                continue;
            }
            if at < 3 {
                bounds[at] = self.expression(c)?;
            }
        }
        Ok(bounds)
    }

    fn slice(&mut self, value: Expression, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let mut bounds: [Option<Box<Expression>>; 3] = [None, None, None];
        let mut at = 0;
        for c in t.all_children(n) {
            if t.kind(c) == ":" {
                at += 1;
                continue;
            }
            if at < 3 {
                bounds[at] = Some(Box::new(self.expression(c)?));
            }
        }
        let [start, stop, step] = bounds;
        Ok(e(
            K::Slice {
                value: Box::new(value),
                start,
                stop,
                step,
            },
            span,
        ))
    }

    fn call(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let function = t.required(n, "function")?;
        let arguments_node = t.required(n, "arguments")?;
        // super() with no arguments names the method's class and object.
        if t.kind(function) == "identifier"
            && t.text(function) == "super"
            && t.children(arguments_node).is_empty()
        {
            let frame = self.frames.last().expect("a frame");
            let (Some(class), Some(object)) = (frame.class.clone(), frame.first_parameter.clone())
            else {
                return Err(self.error(n, "super() outside a method"));
            };
            return Ok(call(
                "super",
                vec![name(&class, span), name(&object, span)],
                span,
            ));
        }
        // locals(): what the body has bound so far, by name; dir() is
        // their names, sorted.
        if t.kind(function) == "identifier"
            && matches!(t.text(function), "locals" | "dir")
            && t.children(arguments_node).is_empty()
            && let Some(locals) = self.locals_snapshot(span)
        {
            return Ok(match t.text(function) {
                // Unless `dir` names something else where it is called.
                "dir" => e(
                    K::Conditional {
                        condition: Box::new(binary(
                            uast_semantic::BinaryOp::Is,
                            name("dir", span),
                            intrinsic(Intrinsic::Dir, span),
                            span,
                        )),
                        then_value: Box::new(call("sorted", vec![locals], span)),
                        else_value: Box::new(invoke(name("dir", span), vec![], span)),
                    },
                    span,
                ),
                _ => locals,
            });
        }
        let callee = self.expression(function)?;
        let mut arguments = vec![];
        if t.kind(arguments_node) == "generator_expression" {
            arguments.push(Argument::Positional(self.expression(arguments_node)?));
        } else {
            for a in t.children(arguments_node) {
                arguments.push(match t.kind(a) {
                    "keyword_argument" => {
                        let key = t.text(t.required(a, "name")?).to_string();
                        Argument::Keyword(key, self.expression(t.required(a, "value")?)?)
                    }
                    "list_splat" => Argument::Spread(self.expression(t.children(a)[0])?),
                    "dictionary_splat" => {
                        Argument::SpreadKeywords(self.expression(t.children(a)[0])?)
                    }
                    _ => Argument::Positional(self.expression(a)?),
                });
            }
        }
        Ok(invoke(callee, arguments, span))
    }

    /// What the body being lowered has bound so far, by name, as `locals()`
    /// gives it; `None` at a module's top level.
    fn locals_snapshot(&mut self, span: Span) -> Option<Expression> {
        let namespace = self.namespaces.last_mut()?;
        namespace.used = true;
        let names = namespace.names.clone();
        let class_locals = namespace.class_locals.clone();
        let entries = names
            .iter()
            .map(|n| {
                let value = e(
                    K::Conditional {
                        condition: Box::new(e(K::Bound { name: n.clone() }, span)),
                        then_value: Box::new(name(n, span)),
                        else_value: Box::new(intrinsic(Intrinsic::Unbound, span)),
                    },
                    span,
                );
                (string(n, span), value)
            })
            .collect();
        let snapshot = e(K::Map { entries }, span);
        Some(match class_locals {
            Some(held) => run(
                Intrinsic::ClassLocalsSync,
                vec![name(&held, span), snapshot],
                span,
            ),
            None => run(Intrinsic::Locals, vec![snapshot], span),
        })
    }

    /// A comprehension as a function called where it stands, so its loop
    /// variables stay inside it as in Python 3.
    fn comprehension(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let Some(kind) = Comprehension::from_kind(t.kind(n)) else {
            return Err(self.error(n, "not a comprehension"));
        };
        let result = self.fresh("result");
        let body = t.required(n, "body")?;
        let clauses: Vec<NodeId> = t
            .children(n)
            .into_iter()
            .filter(|&c| matches!(t.kind(c), "for_in_clause" | "if_clause"))
            .collect();
        let mut statements: Vec<Statement> = vec![];
        let targets = self.comprehension_targets(&clauses);
        statements.extend(targets.iter().map(|n| let_(n, none(span), span)));
        // As in Python, the first iterable is evaluated where the
        // comprehension stands (in its scope, and when a generator is made),
        // and handed to the function the comprehension runs in.
        let mut outer = None;
        let mut given = vec![];
        let mut parameters = vec![];
        if let Some(&first) = clauses.first()
            && t.kind(first) == "for_in_clause"
            && let Some(&iterable) = t.fields(first, "right").first()
        {
            let held = self.fresh("outer");
            given.push(Argument::Positional(self.expression(iterable)?));
            parameters.push(uast_semantic::Parameter::new(
                held.clone(),
                uast_semantic::ValueType::Dynamic,
                span,
            ));
            outer = Some(held);
        }
        if kind == Comprehension::Generator {
            // A generator giving each value as it is asked for: its loops
            // run in a body of their own, which the generator resumes.
            self.frames.push(crate::function_frame::FunctionFrame {
                generator: true,
                ..Default::default()
            });
            self.held_iterable = outer;
            // What is made in a generator expression is named within it
            // (`f.<locals>.<genexpr>.<lambda>`), with no `<locals>`: the
            // other comprehensions run where they stand, and name nothing.
            let named = self.qualified("<genexpr>");
            self.within.push("<genexpr>".to_string());
            let inner = self.comprehension_body(&clauses, body, &result, kind);
            self.within.pop();
            self.held_iterable = None;
            self.frames.pop();
            let loops = self.function_of("genexpr", vec![], inner?, span);
            statements.push(Statement::Return {
                value: run(
                    Intrinsic::Generator,
                    vec![
                        e(K::Function { name: loops }, span),
                        crate::ir::string(&named, span),
                    ],
                    span,
                ),
            });
            let function = self.function_of("comprehension", parameters, statements, span);
            return Ok(invoke(e(K::Function { name: function }, span), given, span));
        }
        let start = match kind {
            Comprehension::Dict => e(K::Map { entries: vec![] }, span),
            Comprehension::List | Comprehension::Set | Comprehension::Generator => {
                list(vec![], span)
            }
        };
        statements.push(let_(&result, start, span));
        self.frames.push(Default::default());
        self.held_iterable = outer;
        let inner = self.comprehension_body(&clauses, body, &result, kind);
        self.held_iterable = None;
        self.frames.pop();
        statements.extend(inner?);
        statements.push(Statement::Return {
            value: name(&result, span),
        });
        let function = self.function_of("comprehension", parameters, statements, span);
        let value = invoke(e(K::Function { name: function }, span), given, span);
        Ok(if kind == Comprehension::Set {
            call("set", vec![value], span)
        } else {
            value
        })
    }

    fn comprehension_targets(&self, clauses: &[NodeId]) -> Vec<String> {
        let t = self.t;
        let mut names = vec![];
        for &c in clauses {
            if t.kind(c) == "for_in_clause"
                && let Some(left) = t.field(c, "left")
            {
                collect_names(self, left, &mut names);
            }
        }
        names
    }

    fn comprehension_body(
        &mut self,
        clauses: &[NodeId],
        body: NodeId,
        result: &str,
        kind: Comprehension,
    ) -> R<Vec<Statement>> {
        let t = self.t;
        let span = t.span(body);
        let Some((&clause, rest)) = clauses.split_first() else {
            return Ok(match kind {
                Comprehension::Dict => {
                    let key = self.expression(t.required(body, "key")?)?;
                    let value = self.expression(t.required(body, "value")?)?;
                    vec![Statement::Set {
                        place: Place {
                            root: result.into(),
                            path: vec![Projection::Index(key)],
                        },
                        value,
                        span,
                    }]
                }
                Comprehension::Generator => vec![Statement::Evaluate {
                    value: run(Intrinsic::Yield, vec![self.expression(body)?], span),
                }],
                Comprehension::List | Comprehension::Set => vec![Statement::Push {
                    list: name(result, span),
                    value: self.expression(body)?,
                }],
            });
        };
        if t.kind(clause) == "if_clause" {
            let condition = self.expression(t.children(clause)[0])?;
            let then_body = self.comprehension_body(rest, body, result, kind)?;
            return Ok(vec![Statement::If {
                condition,
                then_body,
                else_body: vec![],
            }]);
        }
        let iterable = t
            .fields(clause, "right")
            .first()
            .copied()
            .ok_or_else(|| self.error(clause, "for without an iterable"))?;
        let iterable = match self.held_iterable.take() {
            Some(held) => name(&held, span),
            None => self.expression(iterable)?,
        };
        let each = self.fresh("each");
        let mut inner = self.assign_to(t.required(clause, "left")?, name(&each, span))?;
        inner.extend(self.comprehension_body(rest, body, result, kind)?);
        Ok(vec![Statement::ForEach {
            name: each,
            iterable,
            body: inner,
            label: None,
        }])
    }
}

fn collect_names(lowering: &Lowering<'_>, n: NodeId, names: &mut Vec<String>) {
    let t = lowering.t;
    if t.kind(n) == "identifier" {
        names.push(t.text(n).to_string());
        return;
    }
    for c in t.children(n) {
        deeper(|| collect_names(lowering, c, names));
    }
}

fn unary(op: UnaryOp, operand: Expression, span: Span) -> Expression {
    e(
        K::Unary {
            op,
            operand: Box::new(operand),
        },
        span,
    )
}

/// What the f-string field `n` writes before its value when it ends its
/// expression with `=` (`{count = }`): the expression as it is written,
/// with the `=` and the spaces around it.
fn written<'a>(t: crate::source_tree::SourceTree<'a>, n: NodeId) -> Option<&'a str> {
    let parts = t.all_children(n);
    let sign = parts.iter().position(|&part| t.kind(part) == "=")?;
    let end = match parts.get(sign + 1) {
        Some(&next) => t.span(next).start,
        None => t.span(n).end,
    };
    let text = t.text(n);
    text.get(1..usize::try_from(end - t.span(n).start).ok()?)
}
