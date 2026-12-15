//! What expressions and statements read, write and call, for the passes that move
//! and drop them.

use crate::{Expression, ExpressionKind, Place, Projection, Statement, ValueType};
use std::collections::BTreeSet;

/// Calls `visit` with `expression` and each expression inside it, outermost first.
pub(crate) fn each<'e>(expression: &'e Expression, visit: &mut impl FnMut(&'e Expression)) {
    visit(expression);
    match &expression.kind {
        ExpressionKind::Literal(_) | ExpressionKind::Name(_) => {}
        ExpressionKind::Binary { left, right, .. } => {
            each(left, visit);
            each(right, visit);
        }
        ExpressionKind::Unary { operand, .. } => each(operand, visit),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                each(argument, visit);
            }
        }
        ExpressionKind::FunctionAddress { .. } => {}
        ExpressionKind::CallAddress {
            address, arguments, ..
        } => {
            each(address, visit);
            for argument in arguments {
                each(argument, visit);
            }
        }
        ExpressionKind::Convert { value, .. } => each(value, visit),
        ExpressionKind::Target { reference } => each(reference, visit),
        ExpressionKind::Own { value, .. } => each(value, visit),
        ExpressionKind::Repeat { value, count, .. }
        | ExpressionKind::Resize { value, count, .. } => {
            each(value, visit);
            each(count, visit);
        }
        ExpressionKind::Load { address, .. } => each(address, visit),
        ExpressionKind::Field { value, .. } => each(value, visit),
        ExpressionKind::Index { value, index } => {
            each(value, visit);
            each(index, visit);
        }
        ExpressionKind::Record { fields, .. } => {
            for (_, field) in fields {
                each(field, visit);
            }
        }
        ExpressionKind::Array { elements, .. } => {
            for (_, element) in elements {
                each(element, visit);
            }
        }
        ExpressionKind::Zero(_) | ExpressionKind::Text { .. } => {}
        ExpressionKind::Address(place)
        | ExpressionKind::Measure { place, .. }
        | ExpressionKind::Count { place, .. }
        | ExpressionKind::Duplicate { place, .. }
        | ExpressionKind::Move { place }
        | ExpressionKind::Borrow { place, .. } => {
            for index in indices(place) {
                each(index, visit);
            }
        }
        ExpressionKind::New { fields, .. } => {
            for (_, field) in fields {
                each(field, visit);
            }
        }
        ExpressionKind::Sequence { elements, .. } => {
            for element in elements {
                each(element, visit);
            }
        }
        ExpressionKind::Length { value, .. } => each(value, visit),
        ExpressionKind::Map { entries } => {
            for (key, value) in entries {
                each(key, visit);
                each(value, visit);
            }
        }
        ExpressionKind::Tuple { elements } => {
            for element in elements {
                each(element, visit);
            }
        }
        ExpressionKind::Function { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Namespace { .. }
        | ExpressionKind::Bound { .. } => {}
        ExpressionKind::Assign { value, .. } => each(value, visit),
        ExpressionKind::Invoke { callee, arguments } => {
            each(callee, visit);
            for argument in arguments {
                each(argument_value(argument), visit);
            }
        }
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            each(condition, visit);
            each(then_value, visit);
            each(else_value, visit);
        }
        ExpressionKind::Slice {
            value,
            start,
            stop,
            step,
        } => {
            each(value, visit);
            for bound in [start, stop, step].into_iter().flatten() {
                each(bound, visit);
            }
        }
        ExpressionKind::Class { bases, members, .. } => {
            for base in bases {
                each(base, visit);
            }
            each(members, visit);
        }
    }
}

/// Calls `visit` with `expression` and each expression inside it,
/// outermost first, to change: what `visit` leaves in an expression is
/// what is gone into. The statements a
/// [`Namespace`](ExpressionKind::Namespace) holds are not gone into.
pub(crate) fn each_mut(expression: &mut Expression, visit: &mut impl FnMut(&mut Expression)) {
    visit(expression);
    match &mut expression.kind {
        ExpressionKind::Literal(_) | ExpressionKind::Name(_) => {}
        ExpressionKind::Binary { left, right, .. } => {
            each_mut(left, visit);
            each_mut(right, visit);
        }
        ExpressionKind::Unary { operand, .. } => each_mut(operand, visit),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                each_mut(argument, visit);
            }
        }
        ExpressionKind::FunctionAddress { .. } => {}
        ExpressionKind::CallAddress {
            address, arguments, ..
        } => {
            each_mut(address, visit);
            for argument in arguments {
                each_mut(argument, visit);
            }
        }
        ExpressionKind::Convert { value, .. } => each_mut(value, visit),
        ExpressionKind::Target { reference } => each_mut(reference, visit),
        ExpressionKind::Own { value, .. } => each_mut(value, visit),
        ExpressionKind::Repeat { value, count, .. } => {
            each_mut(value, visit);
            each_mut(count, visit);
        }
        ExpressionKind::Resize {
            place,
            value,
            count,
        } => {
            for index in indices_mut(place) {
                each_mut(index, visit);
            }
            each_mut(value, visit);
            each_mut(count, visit);
        }
        ExpressionKind::Load { address, .. } => each_mut(address, visit),
        ExpressionKind::Field { value, .. } => each_mut(value, visit),
        ExpressionKind::Index { value, index } => {
            each_mut(value, visit);
            each_mut(index, visit);
        }
        ExpressionKind::Record { fields, .. } | ExpressionKind::New { fields, .. } => {
            for (_, field) in fields {
                each_mut(field, visit);
            }
        }
        ExpressionKind::Array { elements, .. } => {
            for (_, element) in elements {
                each_mut(element, visit);
            }
        }
        ExpressionKind::Zero(_) | ExpressionKind::Text { .. } => {}
        ExpressionKind::Address(place)
        | ExpressionKind::Measure { place, .. }
        | ExpressionKind::Count { place, .. }
        | ExpressionKind::Duplicate { place, .. }
        | ExpressionKind::Move { place }
        | ExpressionKind::Borrow { place, .. } => {
            for index in indices_mut(place) {
                each_mut(index, visit);
            }
        }
        ExpressionKind::Sequence { elements, .. } | ExpressionKind::Tuple { elements } => {
            for element in elements {
                each_mut(element, visit);
            }
        }
        ExpressionKind::Length { value, .. } => each_mut(value, visit),
        ExpressionKind::Map { entries } => {
            for (key, value) in entries {
                each_mut(key, visit);
                each_mut(value, visit);
            }
        }
        ExpressionKind::Function { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Namespace { .. }
        | ExpressionKind::Bound { .. } => {}
        ExpressionKind::Assign { value, .. } => each_mut(value, visit),
        ExpressionKind::Invoke { callee, arguments } => {
            each_mut(callee, visit);
            for argument in arguments {
                each_mut(argument_value_mut(argument), visit);
            }
        }
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            each_mut(condition, visit);
            each_mut(then_value, visit);
            each_mut(else_value, visit);
        }
        ExpressionKind::Slice {
            value,
            start,
            stop,
            step,
        } => {
            each_mut(value, visit);
            for bound in [start, stop, step].into_iter().flatten() {
                each_mut(bound, visit);
            }
        }
        ExpressionKind::Class { bases, members, .. } => {
            for base in bases {
                each_mut(base, visit);
            }
            each_mut(members, visit);
        }
    }
}

/// The expression an argument passes.
pub(crate) fn argument_value(argument: &crate::Argument) -> &Expression {
    match argument {
        crate::Argument::Positional(e)
        | crate::Argument::Keyword(_, e)
        | crate::Argument::Spread(e)
        | crate::Argument::SpreadKeywords(e) => e,
    }
}

fn argument_value_mut(argument: &mut crate::Argument) -> &mut Expression {
    match argument {
        crate::Argument::Positional(e)
        | crate::Argument::Keyword(_, e)
        | crate::Argument::Spread(e)
        | crate::Argument::SpreadKeywords(e) => e,
    }
}

/// The index expressions along a place's path.
pub(crate) fn indices(place: &Place) -> impl Iterator<Item = &Expression> {
    place.path.iter().filter_map(|step| match step {
        Projection::Index(index) => Some(index),
        Projection::Field(_) | Projection::Target => None,
    })
}

fn indices_mut(place: &mut Place) -> impl Iterator<Item = &mut Expression> {
    place.path.iter_mut().filter_map(|step| match step {
        Projection::Index(index) => Some(index),
        Projection::Field(_) | Projection::Target => None,
    })
}

/// Whether `body` keeps to what the simplifier and the retyper understand: scalar
/// bindings only, no record, array, address or partial write, and no global read or
/// written, since a call may change a global between two reads of it.
pub(crate) fn plain(body: &[Statement], globals: &std::collections::HashSet<&str>) -> bool {
    let mut plain = true;
    each_statement(body, &mut |statement| {
        match statement {
            Statement::Set { .. }
            | Statement::Push { .. }
            | Statement::ForEach { .. }
            | Statement::Try { .. }
            | Statement::Raise { .. }
            | Statement::Remove { .. }
            | Statement::Spread { .. }
            | Statement::Unbind { .. } => plain = false,
            Statement::Let {
                value_type: Some(ValueType::Dynamic),
                ..
            } => plain = false,
            Statement::Let {
                value_type: Some(ValueType::Aggregate(_) | ValueType::Reference(_)),
                ..
            } => plain = false,
            Statement::Assign { name, .. } if globals.contains(name.as_str()) => plain = false,
            _ => {}
        }
        for expression in expressions(statement) {
            each(expression, &mut |e| match &e.kind {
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
                | ExpressionKind::Assign { .. } => plain = false,
                ExpressionKind::Name(name) if globals.contains(name.as_str()) => plain = false,
                _ => {}
            });
        }
    });
    plain
}

/// Adds the names `expression` reads to `out`.
pub(crate) fn reads(expression: &Expression, out: &mut BTreeSet<String>) {
    each(expression, &mut |e| {
        if let ExpressionKind::Name(name) = &e.kind {
            out.insert(name.clone());
        }
    });
}

/// How many times `expression` reads `name`.
pub(crate) fn count(expression: &Expression, name: &str) -> usize {
    let mut n = 0;
    each(expression, &mut |e| {
        if matches!(&e.kind, ExpressionKind::Name(read) if read == name) {
            n += 1;
        }
    });
    n
}

/// Whether evaluating `expression` calls a function.
pub(crate) fn calls(expression: &Expression) -> bool {
    let mut found = false;
    each(expression, &mut |e| {
        found |= matches!(
            e.kind,
            ExpressionKind::Call { .. } | ExpressionKind::CallAddress { .. }
        );
    });
    found
}

/// Whether evaluating `expression` reads memory.
pub(crate) fn loads(expression: &Expression) -> bool {
    let mut found = false;
    each(expression, &mut |e| {
        found |= matches!(e.kind, ExpressionKind::Load { .. });
    });
    found
}

/// Replaces the reads of `name` in `expression` by `value`.
pub(crate) fn substitute(expression: &mut Expression, name: &str, value: &Expression) {
    match &mut expression.kind {
        ExpressionKind::Name(read) if read == name => *expression = value.clone(),
        ExpressionKind::Literal(_) | ExpressionKind::Name(_) => {}
        ExpressionKind::Binary { left, right, .. } => {
            substitute(left, name, value);
            substitute(right, name, value);
        }
        ExpressionKind::Unary { operand, .. } => substitute(operand, name, value),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                substitute(argument, name, value);
            }
        }
        ExpressionKind::FunctionAddress { .. } => {}
        ExpressionKind::CallAddress {
            address, arguments, ..
        } => {
            substitute(address, name, value);
            for argument in arguments {
                substitute(argument, name, value);
            }
        }
        ExpressionKind::Convert { value: inner, .. } => substitute(inner, name, value),
        ExpressionKind::Target { reference } => substitute(reference, name, value),
        ExpressionKind::Own { value: owned, .. } => substitute(owned, name, value),
        ExpressionKind::Repeat {
            value: each, count, ..
        }
        | ExpressionKind::Resize {
            value: each, count, ..
        } => {
            substitute(each, name, value);
            substitute(count, name, value);
        }
        ExpressionKind::Load { address, .. } => substitute(address, name, value),
        ExpressionKind::Field { value: inner, .. } => substitute(inner, name, value),
        ExpressionKind::Index {
            value: inner,
            index,
        } => {
            substitute(inner, name, value);
            substitute(index, name, value);
        }
        ExpressionKind::Record { fields, .. } => {
            for (_, field) in fields {
                substitute(field, name, value);
            }
        }
        ExpressionKind::Array { elements, .. } => {
            for (_, element) in elements {
                substitute(element, name, value);
            }
        }
        ExpressionKind::Zero(_) | ExpressionKind::Text { .. } => {}
        ExpressionKind::Address(place)
        | ExpressionKind::Measure { place, .. }
        | ExpressionKind::Count { place, .. }
        | ExpressionKind::Duplicate { place, .. }
        | ExpressionKind::Move { place }
        | ExpressionKind::Borrow { place, .. } => {
            for index in indices_mut(place) {
                substitute(index, name, value);
            }
        }
        ExpressionKind::New { fields, .. } => {
            for (_, field) in fields {
                substitute(field, name, value);
            }
        }
        ExpressionKind::Sequence { elements, .. } => {
            for element in elements {
                substitute(element, name, value);
            }
        }
        ExpressionKind::Length { value: inner, .. } => substitute(inner, name, value),
        ExpressionKind::Map { entries } => {
            for (k, v) in entries {
                substitute(k, name, value);
                substitute(v, name, value);
            }
        }
        ExpressionKind::Tuple { elements } => {
            for element in elements {
                substitute(element, name, value);
            }
        }
        ExpressionKind::Function { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Namespace { .. }
        | ExpressionKind::Bound { .. } => {}
        ExpressionKind::Assign {
            value: assigned, ..
        } => substitute(assigned, name, value),
        ExpressionKind::Invoke { callee, arguments } => {
            substitute(callee, name, value);
            for argument in arguments {
                substitute(argument_value_mut(argument), name, value);
            }
        }
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            substitute(condition, name, value);
            substitute(then_value, name, value);
            substitute(else_value, name, value);
        }
        ExpressionKind::Slice {
            value: inner,
            start,
            stop,
            step,
        } => {
            substitute(inner, name, value);
            for bound in [start, stop, step].into_iter().flatten() {
                substitute(bound, name, value);
            }
        }
        ExpressionKind::Class { bases, members, .. } => {
            for base in bases {
                substitute(base, name, value);
            }
            substitute(members, name, value);
        }
    }
}

/// The expressions `statement` evaluates itself, outside the statements it holds.
pub(crate) fn expressions(statement: &Statement) -> Vec<&Expression> {
    match statement {
        Statement::Let { value, .. }
        | Statement::Assign { value, .. }
        | Statement::Return { value }
        | Statement::Evaluate { value } => vec![value],
        Statement::If { condition, .. }
        | Statement::While { condition, .. }
        | Statement::Assert { condition } => vec![condition],
        Statement::Print { values } => values.iter().collect(),
        Statement::Store { address, value, .. } => vec![address, value],
        Statement::Push { list, value } => vec![list, value],
        Statement::Set { place, value, .. } => indices(place).chain([value]).collect(),
        Statement::ForEach { iterable, .. } => vec![iterable],
        Statement::Try { handlers, .. } => {
            handlers.iter().filter_map(|h| h.matches.as_ref()).collect()
        }
        Statement::Raise { value } => value.iter().collect(),
        Statement::Remove { container, key } => vec![container, key],
        Statement::Spread { from, .. } => vec![from],
        Statement::Unbind { .. }
        | Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. } => Vec::new(),
    }
}

/// The expressions `statement` evaluates itself, to change.
pub(crate) fn expressions_mut(statement: &mut Statement) -> Vec<&mut Expression> {
    match statement {
        Statement::Let { value, .. }
        | Statement::Assign { value, .. }
        | Statement::Return { value }
        | Statement::Evaluate { value } => vec![value],
        Statement::If { condition, .. }
        | Statement::While { condition, .. }
        | Statement::Assert { condition } => vec![condition],
        Statement::Print { values } => values.iter_mut().collect(),
        Statement::Store { address, value, .. } => vec![address, value],
        Statement::Push { list, value } => vec![list, value],
        Statement::Set { place, value, .. } => indices_mut(place).chain([value]).collect(),
        Statement::ForEach { iterable, .. } => vec![iterable],
        Statement::Try { handlers, .. } => handlers
            .iter_mut()
            .filter_map(|h| h.matches.as_mut())
            .collect(),
        Statement::Raise { value } => value.iter_mut().collect(),
        Statement::Remove { container, key } => vec![container, key],
        Statement::Spread { from, .. } => vec![from],
        Statement::Unbind { .. }
        | Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. } => Vec::new(),
    }
}

/// The bodies `statement` holds.
pub(crate) fn bodies(statement: &Statement) -> Vec<&Vec<Statement>> {
    match statement {
        Statement::If {
            then_body,
            else_body,
            ..
        } => vec![then_body, else_body],
        Statement::While { body, .. } | Statement::ForEach { body, .. } => vec![body],
        Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        } => {
            let mut all = vec![body];
            all.extend(handlers.iter().map(|h| &h.body));
            all.push(else_body);
            all.push(finally_body);
            all
        }
        _ => Vec::new(),
    }
}

/// The bodies `statement` holds, to change.
pub(crate) fn bodies_mut(statement: &mut Statement) -> Vec<&mut Vec<Statement>> {
    match statement {
        Statement::If {
            then_body,
            else_body,
            ..
        } => vec![then_body, else_body],
        Statement::While { body, .. } | Statement::ForEach { body, .. } => vec![body],
        Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        } => {
            let mut all = vec![body];
            all.extend(handlers.iter_mut().map(|h| &mut h.body));
            all.push(else_body);
            all.push(finally_body);
            all
        }
        _ => Vec::new(),
    }
}

/// The variable `statement` binds or assigns itself.
pub(crate) fn written(statement: &Statement) -> Option<&str> {
    match statement {
        Statement::Let { name, .. } | Statement::Assign { name, .. } => Some(name),
        _ => None,
    }
}

/// How many times `statement`, and the statements it holds, read or write `name`.
pub(crate) fn mentions(statement: &Statement, name: &str) -> usize {
    let own = expressions(statement)
        .into_iter()
        .map(|e| count(e, name))
        .sum::<usize>()
        + usize::from(written(statement) == Some(name));
    own + bodies(statement)
        .into_iter()
        .flatten()
        .map(|s| mentions(s, name))
        .sum::<usize>()
}

/// Calls `visit` with each statement of `body` and of the bodies inside it.
pub(crate) fn each_statement<'e>(body: &'e [Statement], visit: &mut impl FnMut(&'e Statement)) {
    for statement in body {
        visit(statement);
        for inner in bodies(statement) {
            each_statement(inner, visit);
        }
    }
}

/// Whether `a` and `b` compute the same thing the same way, wherever they stand.
pub(crate) fn same(a: &Expression, b: &Expression) -> bool {
    match (&a.kind, &b.kind) {
        (ExpressionKind::Literal(x), ExpressionKind::Literal(y)) => x == y,
        (ExpressionKind::Name(x), ExpressionKind::Name(y)) => x == y,
        (
            ExpressionKind::Binary {
                op: p,
                left: l1,
                right: r1,
            },
            ExpressionKind::Binary {
                op: q,
                left: l2,
                right: r2,
            },
        ) => p == q && same(l1, l2) && same(r1, r2),
        (
            ExpressionKind::Unary { op: p, operand: x },
            ExpressionKind::Unary { op: q, operand: y },
        ) => p == q && same(x, y),
        (
            ExpressionKind::Call {
                function: f,
                arguments: x,
            },
            ExpressionKind::Call {
                function: g,
                arguments: y,
            },
        ) => f == g && x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (
            ExpressionKind::Convert { to: s, value: x },
            ExpressionKind::Convert { to: t, value: y },
        ) => s == t && same(x, y),
        (
            ExpressionKind::Load {
                value_type: s,
                address: x,
                order: o,
            },
            ExpressionKind::Load {
                value_type: t,
                address: y,
                order: p,
            },
        ) => s == t && o == p && same(x, y),
        _ => false,
    }
}
