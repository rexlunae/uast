//! Expressions with a value of their own.

use super::{Lowering, R, Target};
use crate::intrinsic::Intrinsic;
use crate::intrinsic_keyword::IntrinsicKeyword;
use crate::ir::*;
use crate::lowering::names::raw;
use uast_core::{NodeId, Span};
use uast_semantic::{Argument, BinaryOp, Expression, ExpressionKind as K, Literal, UnaryOp};

/// Methods whose result depends on the type the program wants of it,
/// given it as the keyword argument `$type`.
const TYPED: &[&str] = &[
    "parse",
    "collect",
    "sum",
    "product",
    "into",
    "try_into",
    "unwrap_or_default",
    "or_default",
];

/// Methods whose receiver has the type wanted of the call, wrapped in an
/// `Option` or `Result`, or is the same.
const PASSING: &[&str] = &[
    "unwrap",
    "expect",
    "unwrap_or",
    "unwrap_or_else",
    "unwrap_or_default",
    "ok",
    "ok_or",
    "ok_or_else",
    "map_err",
    "clone",
    "to_owned",
    "context",
    "with_context",
    "unwrap_unchecked",
];

/// Functions called by path whose result depends on a type argument.
const TYPED_FUNCTIONS: &[&str] = &[
    "size_of",
    "align_of",
    "type_name",
    "default",
    "size_of_val",
    "transmute",
];

/// `Option` methods that change the place they are called on.
/// The methods of a slice that change its elements.
const SLICE_WRITERS: &[&str] = &[
    "copy_from_slice",
    "clone_from_slice",
    "fill",
    "reverse",
    "sort",
    "sort_unstable",
    "sort_by",
    "sort_unstable_by",
    "sort_by_key",
    "sort_unstable_by_key",
    "swap",
    "rotate_left",
    "rotate_right",
];

const PLACE_METHODS: &[&str] = &[
    "take",
    "replace",
    "insert",
    "get_or_insert",
    "get_or_insert_with",
    "take_if",
];

impl Lowering<'_> {
    pub fn expr(&mut self, n: NodeId) -> R<Expression> {
        self.expr_hinted(n, None)
    }

    /// Lowers `n`, whose value the program wants as the type written
    /// `hint` when that is known.
    pub fn expr_hinted(&mut self, n: NodeId, hint: Option<&str>) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        Ok(match t.kind(n) {
            "integer_literal" => self.integer(n)?,
            "float_literal" => {
                let text = t.text(n).replace('_', "");
                let text = text.trim_end_matches("f32").trim_end_matches("f64");
                e(K::Literal(Literal::Float(text.to_string())), span)
            }
            "boolean_literal" => bool_(t.text(n) == "true", span),
            "string_literal" => {
                let text = t.text(n);
                if text.starts_with('b') {
                    bytes(
                        self.unescape(n, &text[2..text.len() - 1])?
                            .chars()
                            .map(|c| c as u32 as u8)
                            .collect(),
                        span,
                    )
                } else if text.starts_with('c') {
                    // A `\\x` escape is a byte of its own; the rest is text,
                    // kept as its UTF-8 bytes.
                    let inner = &text[2..text.len() - 1];
                    let mut b = Vec::new();
                    let mut chunk = String::new();
                    let mut chars = inner.chars().peekable();
                    while let Some(c) = chars.next() {
                        if c != '\\' {
                            chunk.push(c);
                            continue;
                        }
                        match chars.peek() {
                            Some('x') => {
                                chars.next();
                                b.extend_from_slice(self.unescape(n, &chunk)?.as_bytes());
                                chunk.clear();
                                let hex: String = chars.by_ref().take(2).collect();
                                b.push(u8::from_str_radix(&hex, 16).unwrap_or(0));
                            }
                            Some(_) => {
                                chunk.push(c);
                                chunk.extend(chars.next());
                            }
                            None => chunk.push(c),
                        }
                    }
                    b.extend_from_slice(self.unescape(n, &chunk)?.as_bytes());
                    call(Intrinsic::Cstr, vec![bytes(b, span)], span)
                } else {
                    let decoded = self.unescape(n, &text[1..text.len() - 1])?;
                    string(&decoded, span)
                }
            }
            "raw_string_literal" => {
                let text = t.text(n);
                let content = t
                    .children(n)
                    .into_iter()
                    .find(|c| t.kind(*c) == "string_content")
                    .map(|c| t.text(c))
                    .unwrap_or("");
                if text.starts_with('b') {
                    bytes(content.as_bytes().to_vec(), span)
                } else {
                    string(content, span)
                }
            }
            "char_literal" => {
                let text = t.text(n);
                if let Some(inner) = text.strip_prefix("b'") {
                    let decoded = self.unescape(n, &inner[..inner.len() - 1])?;
                    int(decoded.chars().next().map_or(0, |c| c as i128), span)
                } else {
                    let decoded = self.unescape(n, &text[1..text.len() - 1])?;
                    call(Intrinsic::Char, vec![string(&decoded, span)], span)
                }
            }
            "identifier" => self.path(&[raw(t.text(n))], span),
            "self" => name("self", span),
            "scoped_identifier" | "generic_type" | "scoped_type_identifier" | "type_identifier" => {
                let segments = self.segments(n)?;
                self.path(&segments, span)
            }
            "generic_function" => {
                let function = t.required(n, "function")?;
                self.expr(function)?
            }
            "parenthesized_expression" => {
                let inner = t.children(n)[0];
                self.expr_hinted(inner, hint)?
            }
            "unit_expression" => none(span),
            "tuple_expression" => {
                let elements = t
                    .children(n)
                    .into_iter()
                    .map(|c| self.expr(c))
                    .collect::<R<Vec<_>>>()?;
                tuple(elements, span)
            }
            "array_expression" => {
                if let Some(length) = t.field(n, "length") {
                    let value = t
                        .children(n)
                        .into_iter()
                        .find(|c| *c != length)
                        .ok_or_else(|| self.error(n, "an array without its value"))?;
                    let value = self.expr(value)?;
                    let length = self.expr(length)?;
                    call(Intrinsic::Repeat, vec![value, length], span)
                } else {
                    let elements = t
                        .children(n)
                        .into_iter()
                        .map(|c| self.expr(c))
                        .collect::<R<Vec<_>>>()?;
                    call(Intrinsic::Array, vec![list(elements, span)], span)
                }
            }
            "field_expression" => {
                let value = self.expr(t.required(n, "value")?)?;
                let member = t.text(t.required(n, "field")?);
                field(value, &raw(member), span)
            }
            "call_expression" => self.call(n, hint)?,
            "macro_invocation" => self.macro_value(n, hint)?,
            "binary_expression" => self.binary(n)?,
            "unary_expression" => {
                let operand = t.children(n)[0];
                let value = self.expr(operand)?;
                match t.text(n).chars().next() {
                    Some('-') => match &value.kind {
                        K::Literal(Literal::Integer(digits)) => {
                            e(K::Literal(Literal::Integer(format!("-{digits}"))), span)
                        }
                        _ => e(
                            K::Unary {
                                op: UnaryOp::Negate,
                                operand: Box::new(value),
                            },
                            span,
                        ),
                    },
                    Some('!') => call(Intrinsic::Not, vec![value], span),
                    Some('*') => call(Intrinsic::Deref, vec![value], span),
                    _ => return self.unsupported(n, "the operator"),
                }
            }
            "reference_expression" => {
                let value = t.required(n, "value")?;
                let mutable = t
                    .children(n)
                    .iter()
                    .any(|c| t.kind(*c) == "mutable_specifier");
                if mutable {
                    self.reference(value)?
                } else {
                    self.expr_hinted(value, hint)?
                }
            }
            "try_expression" => {
                let inner = t.children(n)[0];
                let value = self.expr_hinted(inner, hint)?;
                let temp = self.fresh("try");
                let returns = self.s.returns.last().cloned().flatten().unwrap_or_default();
                self.s.pre.push(let_(&temp, value, span));
                self.s.pre.push(if_(
                    call(Intrinsic::IsBreak, vec![name(&temp, span)], span),
                    vec![uast_semantic::Statement::Return {
                        value: call(
                            Intrinsic::Residual,
                            vec![name(&temp, span), string(&returns, span)],
                            span,
                        ),
                    }],
                    vec![],
                ));
                call(Intrinsic::Output, vec![name(&temp, span)], span)
            }
            "type_cast_expression" => {
                let value = self.expr(t.required(n, "value")?)?;
                let ty = t.text(t.required(n, "type")?);
                call(Intrinsic::Cast, vec![value, string(ty, span)], span)
            }
            "index_expression" => {
                let children = t.children(n);
                let value = self.expr(children[0])?;
                let at = self.expr(children[1])?;
                call(Intrinsic::Index, vec![value, at], span)
            }
            "range_expression" => self.range(n)?,
            "closure_expression" => self.closure(n)?,
            "struct_expression" => self.struct_expression(n)?,
            // `..=end`, which the grammar reads as `..` assigned `end`.
            "assignment_expression"
                if t.field(n, "left")
                    .is_some_and(|l| t.kind(l) == "range_expression" && t.text(l) == "..") =>
            {
                let end = self.expr(t.required(n, "right")?)?;
                call(
                    Intrinsic::Range,
                    vec![none(span), end, bool_(true, span)],
                    span,
                )
            }
            "block"
            | "if_expression"
            | "match_expression"
            | "loop_expression"
            | "while_expression"
            | "for_expression"
            | "unsafe_block"
            | "const_block"
            | "return_expression"
            | "break_expression"
            | "continue_expression"
            | "assignment_expression"
            | "compound_assignment_expr" => {
                let temp = self.fresh("value");
                let mut statements = vec![let_(&temp, none(span), span)];
                if let Some(hint) = hint {
                    self.s.wanted.insert(temp.clone(), hint.to_string());
                }
                self.expr_into(n, Target::Assign(temp.clone()), &mut statements)?;
                self.s.wanted.remove(&temp);
                self.s.pre.extend(statements);
                name(&temp, span)
            }
            "await_expression" | "async_block" | "yield_expression" => {
                return self.unsupported(n, "the asynchronous expression");
            }
            _ => return self.unsupported(n, "the expression"),
        })
    }

    fn integer(&self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let text = t.text(n).replace('_', "");
        let (digits, radix) = if let Some(h) = text.strip_prefix("0x") {
            (h.to_string(), 16)
        } else if let Some(o) = text.strip_prefix("0o") {
            (o.to_string(), 8)
        } else if let Some(b) = text.strip_prefix("0b") {
            (b.to_string(), 2)
        } else {
            (text.clone(), 10)
        };
        // The suffix naming its type (`u8`, `i64`, `usize`): neither letter
        // is a digit in any radix.
        let digits = match digits.find(['u', 'i']) {
            Some(at) => digits[..at].to_string(),
            None => digits,
        };
        let digits = digits.trim_end_matches("f32").trim_end_matches("f64");
        match u128::from_str_radix(digits, radix) {
            Ok(v) => Ok(e(K::Literal(Literal::Integer(v.to_string())), t.span(n))),
            Err(_) => Err(self.error(n, &format!("the integer {text}"))),
        }
    }

    /// The text of a string or character literal's contents with Rust's
    /// escapes undone.
    pub fn unescape(&self, n: NodeId, text: &str) -> R<String> {
        let mut out = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some('\\') => out.push('\\'),
                Some('\'') => out.push('\''),
                Some('"') => out.push('"'),
                Some('x') => {
                    let hex: String = chars.by_ref().take(2).collect();
                    let v = u32::from_str_radix(&hex, 16)
                        .map_err(|_| self.error(n, "a bad \\x escape"))?;
                    out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                }
                Some('u') => {
                    let mut hex = String::new();
                    if chars.next() != Some('{') {
                        return Err(self.error(n, "a bad \\u escape"));
                    }
                    for c in chars.by_ref() {
                        if c == '}' {
                            break;
                        }
                        if c != '_' {
                            hex.push(c);
                        }
                    }
                    let v = u32::from_str_radix(&hex, 16)
                        .map_err(|_| self.error(n, "a bad \\u escape"))?;
                    out.push(char::from_u32(v).ok_or_else(|| self.error(n, "a bad \\u escape"))?);
                }
                Some('\n') => {
                    // A line continued: the next line's leading space goes.
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some('\r') => {
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some(other) => return Err(self.error(n, &format!("the escape \\{other}"))),
                None => return Err(self.error(n, "a string ending in \\")),
            }
        }
        Ok(out)
    }

    pub(crate) fn arguments(&mut self, n: NodeId) -> R<Vec<Argument>> {
        let t = self.t;
        t.children(n)
            .into_iter()
            .filter(|c| t.kind(*c) != "attribute_item")
            .map(|c| self.expr(c).map(Argument::Positional))
            .collect()
    }

    fn call(&mut self, n: NodeId, hint: Option<&str>) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let function = t.required(n, "function")?;
        let arguments_node = t.required(n, "arguments")?;
        let (callee, turbofish) = match t.kind(function) {
            "generic_function" => (
                t.required(function, "function")?,
                t.field(function, "type_arguments").map(|a| {
                    let text = t.text(a);
                    text[1..text.len() - 1].to_string()
                }),
            ),
            _ => (function, None),
        };
        let wanted = turbofish.clone().or_else(|| hint.map(str::to_string));
        if t.kind(callee) == "field_expression" {
            let method = raw(t.text(t.required(callee, "field")?));
            let receiver_hint =
                if PASSING.contains(&method.as_str()) || TYPED.contains(&method.as_str()) {
                    hint.map(str::to_string)
                } else {
                    None
                };
            let receiver_node = t.required(callee, "value")?;
            // `Option`'s methods that change the place they are called on
            // (`slot.take()`) get the place; the runtime calls the plain
            // method when the value is no `Option`.
            if PLACE_METHODS.contains(&method.as_str())
                && matches!(
                    t.kind(receiver_node),
                    "identifier" | "self" | "field_expression" | "index_expression"
                )
            {
                let place = self.reference(receiver_node)?;
                let mut arguments = vec![
                    Argument::Positional(string(&method, span)),
                    Argument::Positional(place),
                ];
                arguments.extend(self.arguments(arguments_node)?);
                return Ok(invoke(
                    intrinsic(Intrinsic::OptionMethod, span),
                    arguments,
                    span,
                ));
            }
            // A method that changes a slice of a container
            // (`buf[..n].copy_from_slice(b)`) changes the container.
            if SLICE_WRITERS.contains(&method.as_str())
                && t.kind(receiver_node) == "index_expression"
                && let [container, at] = t.children(receiver_node)[..]
                && t.kind(at) == "range_expression"
            {
                let mut arguments = vec![
                    Argument::Positional(string(&method, span)),
                    Argument::Positional(self.expr(container)?),
                    Argument::Positional(self.expr(at)?),
                ];
                arguments.extend(self.arguments(arguments_node)?);
                return Ok(invoke(
                    intrinsic(Intrinsic::SliceMethod, span),
                    arguments,
                    span,
                ));
            }
            let receiver = self.expr_hinted(receiver_node, receiver_hint.as_deref())?;
            let mut arguments = self.arguments(arguments_node)?;
            if TYPED.contains(&method.as_str())
                && let Some(wanted) = &wanted
            {
                arguments.push(keyword(IntrinsicKeyword::Type, string(wanted, span)));
                // What `parse` is to give, as the value its name stands
                // for here and the name it was declared under: an import,
                // an alias and a path through a module are resolved where
                // they are written, among types.
                let target = crate::held_type::type_path(crate::held_type::held_type(wanted));
                if method == "parse"
                    && let Some((class, named)) = self.known_type(&target, span)
                {
                    arguments.push(keyword(IntrinsicKeyword::Class, class));
                    arguments.push(keyword(IntrinsicKeyword::Named, string(&named, span)));
                }
            }
            return Ok(invoke(field(receiver, &method, span), arguments, span));
        }
        let segments = self.segments(callee).ok();
        if let Some(segments) = &segments {
            let joined = segments.join("::");
            if matches!(
                joined.as_str(),
                "Default::default" | "std::default::Default::default"
            ) {
                let wanted = wanted.unwrap_or_default();
                return Ok(call(Intrinsic::Default, vec![string(&wanted, span)], span));
            }
            if self
                .names_location_caller(segments)
                .map_err(|m| self.error(n, &m))?
            {
                return Ok(self.caller_location(n));
            }
        }
        let callee_value = self.expr(callee)?;
        // `(record.level)()` calls what the field holds, not the method:
        // the field is read as a value, where it is, and what it holds is
        // called.
        let callee_value = if t.kind(callee) == "parenthesized_expression"
            && matches!(callee_value.kind, K::Field { .. })
        {
            call(Intrinsic::Held, vec![callee_value], span)
        } else {
            callee_value
        };
        let mut arguments = self.arguments(arguments_node)?;
        let tracked = match &segments {
            Some(segments) => self
                .calls_tracked(segments)
                .map_err(|m| self.error(n, &m))?,
            None => false,
        };
        if tracked {
            arguments.push(keyword(IntrinsicKeyword::Caller, self.caller_location(n)));
        }
        if let Some(segments) = &segments
            && let Some(last) = segments.last()
            && TYPED_FUNCTIONS.contains(&last.as_str())
        {
            // `transmute::<A, B>`: what it gives is the last.
            let turbofish = match turbofish {
                Some(args) if last == "transmute" => {
                    args.rsplit(',').next().map(|b| b.trim().to_string())
                }
                other => other,
            };
            let given = turbofish.or_else(|| {
                if last == "transmute" {
                    return None;
                }
                // `T::default()`: the type is the path before it.
                (segments.len() > 1).then(|| segments[segments.len() - 2].clone())
            });
            if let Some(given) = given.or(wanted) {
                arguments.push(keyword(IntrinsicKeyword::Type, string(&given, span)));
                // What `transmute` is to give, as the value its name stands
                // for here: an enum of the program's is chosen among.
                let target = crate::held_type::type_path(crate::held_type::held_type(&given));
                if last == "transmute"
                    && let Some((class, _)) = self.known_type(&target, span)
                {
                    arguments.push(keyword(IntrinsicKeyword::Class, class));
                }
            }
        }
        Ok(invoke(callee_value, arguments, span))
    }

    fn binary(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let operator = t.text(t.required(n, "operator")?).to_string();
        let left = self.expr(t.required(n, "left")?)?;
        let right_node = t.required(n, "right")?;
        if operator == "&&" || operator == "||" {
            let (pre, right) = self.isolated(|l| l.expr(right_node))?;
            let op = if operator == "&&" {
                BinaryOp::And
            } else {
                BinaryOp::Or
            };
            if pre.is_empty() {
                return Ok(binary(op, left, right, span));
            }
            // The right side runs statements: only when the left side lets
            // it.
            let temp = self.fresh("logic");
            self.s.pre.push(let_(&temp, left, span));
            let test = if op == BinaryOp::And {
                name(&temp, span)
            } else {
                not(name(&temp, span), span)
            };
            let mut body = pre;
            body.push(assign(&temp, right, span));
            self.s.pre.push(if_(test, body, vec![]));
            return Ok(name(&temp, span));
        }
        let right = self.expr(right_node)?;
        self.operator(&operator, left, right, span, n)
    }

    /// `left operator right`.
    pub fn operator(
        &self,
        operator: &str,
        left: Expression,
        right: Expression,
        span: Span,
        n: NodeId,
    ) -> R<Expression> {
        let op = match operator {
            "+" => return Ok(call(Intrinsic::Add, vec![left, right], span)),
            "/" => return Ok(call(Intrinsic::Div, vec![left, right], span)),
            "&" => return Ok(call(Intrinsic::BitAnd, vec![left, right], span)),
            "|" => return Ok(call(Intrinsic::BitOr, vec![left, right], span)),
            "^" => return Ok(call(Intrinsic::BitXor, vec![left, right], span)),
            "-" => BinaryOp::Subtract,
            "*" => BinaryOp::Multiply,
            "%" => BinaryOp::Remainder,
            "<<" => BinaryOp::ShiftLeft,
            ">>" => BinaryOp::ShiftRight,
            "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                return Ok(call(
                    Intrinsic::Compare,
                    vec![string(operator, span), left, right],
                    span,
                ));
            }
            "&&" => BinaryOp::And,
            "||" => BinaryOp::Or,
            _ => return self.unsupported(n, "the operator"),
        };
        Ok(binary(op, left, right, span))
    }

    /// `&mut value`: a reference through which the program can change the
    /// place `value` names.
    fn reference(&mut self, value: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(value);
        Ok(match t.kind(value) {
            "identifier" | "self" => {
                let resolved = self.expr(value)?;
                match resolved.kind {
                    K::Name(n) => {
                        let marker = self.scope_marker(span);
                        call(Intrinsic::Ref, vec![string(&n, span), marker], span)
                    }
                    _ => resolved,
                }
            }
            "field_expression" => {
                let object = self.expr(t.required(value, "value")?)?;
                let member = raw(t.text(t.required(value, "field")?));
                call(
                    Intrinsic::RefField,
                    vec![object, string(&member, span)],
                    span,
                )
            }
            "index_expression" => {
                let children = t.children(value);
                let container = self.expr(children[0])?;
                let at = self.expr(children[1])?;
                call(Intrinsic::RefIndex, vec![container, at], span)
            }
            "parenthesized_expression" => {
                let inner = t.children(value)[0];
                self.reference(inner)?
            }
            _ => self.expr(value)?,
        })
    }

    fn range(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let all = t.all_children(n);
        let operator = all
            .iter()
            .position(|c| matches!(t.kind(*c), ".." | "..=" | "..."))
            .ok_or_else(|| self.error(n, "a range without `..`"))?;
        let inclusive = t.kind(all[operator]) != "..";
        let start = match all[..operator].iter().find(|c| t.named(**c)) {
            Some(c) => self.expr(*c)?,
            None => none(span),
        };
        let end = match all[operator + 1..].iter().find(|c| t.named(**c)) {
            Some(c) => self.expr(*c)?,
            None => none(span),
        };
        Ok(call(
            Intrinsic::Range,
            vec![start, end, bool_(inclusive, span)],
            span,
        ))
    }

    fn closure(&mut self, n: NodeId) -> R<Expression> {
        let unique = self.fresh("closure");
        // A closure's `Location::caller()` is its own place.
        let tracking = std::mem::replace(&mut self.s.tracking, false);
        let made = self.closure_tracked(n, unique);
        self.s.tracking = tracking;
        made
    }

    fn closure_tracked(&mut self, n: NodeId, unique: String) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let parameters_node = t.required(n, "parameters")?;
        let body = t.required(n, "body")?;
        let returns = t.field(n, "return_type").map(|r| t.text(r).to_string());
        self.s.returns.push(returns);
        let loops = std::mem::take(&mut self.s.loops);
        let pre = std::mem::take(&mut self.s.pre);
        let result = self.scoped(|l| {
            let mut parameters = vec![];
            let mut prologue = vec![];
            for p in t.parts(parameters_node) {
                let pspan = t.span(p);
                let pattern = match t.kind(p) {
                    "parameter" => t.required(p, "pattern")?,
                    _ => p,
                };
                match l.simple_binding(pattern) {
                    Some(simple) => {
                        l.bind_local(&simple);
                        parameters.push(uast_semantic::Parameter::new(
                            simple,
                            uast_semantic::ValueType::Dynamic,
                            pspan,
                        ));
                    }
                    None => {
                        let temp = l.fresh("arg");
                        parameters.push(uast_semantic::Parameter::new(
                            temp.clone(),
                            uast_semantic::ValueType::Dynamic,
                            pspan,
                        ));
                        l.bind_pattern(pattern, name(&temp, pspan), &mut prologue, false)?;
                    }
                }
            }
            let mut statements = prologue;
            l.expr_into(body, Target::Return, &mut statements)?;
            Ok(uast_semantic::Function {
                name: unique.clone(),
                parameters,
                return_type: uast_semantic::ValueType::Dynamic,
                body: statements,
                span,
            })
        });
        self.s.pre = pre;
        self.s.loops = loops;
        self.s.returns.pop();
        self.s.functions.push(result?);
        Ok(function(&unique, span))
    }

    /// A function that does nothing, made where it is written: what the
    /// runtime finds the scope of the variables there by.
    pub(crate) fn scope_marker(&mut self, span: Span) -> Expression {
        let unique = self.fresh("scope");
        self.s.functions.push(uast_semantic::Function {
            name: unique.clone(),
            parameters: vec![],
            return_type: uast_semantic::ValueType::Dynamic,
            body: vec![],
            span,
        });
        function(&unique, span)
    }

    fn struct_expression(&mut self, n: NodeId) -> R<Expression> {
        let t = self.t;
        let span = t.span(n);
        let type_node = t.required(n, "name")?;
        let segments = self.segments(type_node)?;
        let ty = self.path(&segments, span);
        let mut names = vec![];
        let mut values = vec![];
        let mut base = none(span);
        if let Some(body) = t.field(n, "body") {
            for f in t.children(body) {
                // A field configured out is not given.
                if self.configured_out(&self.cfg_within(f)) {
                    continue;
                }
                match t.kind(f) {
                    "field_initializer" => {
                        let member = raw(t.text(t.required(f, "field")?));
                        let value = self.expr(t.required(f, "value")?)?;
                        names.push(string(&member, span));
                        values.push(value);
                    }
                    "shorthand_field_initializer" => {
                        let member = raw(t.text(t.children(f)[0]));
                        names.push(string(&member, span));
                        values.push(self.path(&[member], span));
                    }
                    "base_field_initializer" => {
                        let inner = t.children(f)[0];
                        base = self.expr(inner)?;
                    }
                    "attribute_item" => {}
                    _ => return self.unsupported(f, "the field"),
                }
            }
        }
        Ok(call(
            Intrinsic::Struct,
            vec![ty, tuple(names, span), tuple(values, span), base],
            span,
        ))
    }
}
