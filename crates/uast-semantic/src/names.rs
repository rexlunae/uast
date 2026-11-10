//! What expressions and statements read, write and call, for the passes that move
//! and drop them.

use crate::{Expression, ExpressionKind, Statement};
use std::collections::BTreeSet;

/// Calls `visit` with `expression` and each expression inside it, outermost first.
pub(crate) fn each(expression: &Expression, visit: &mut impl FnMut(&Expression)) {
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
        ExpressionKind::Convert { value, .. } => each(value, visit),
        ExpressionKind::Load { address, .. } => each(address, visit),
    }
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
        found |= matches!(e.kind, ExpressionKind::Call { .. });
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
        ExpressionKind::Convert { value: inner, .. } => substitute(inner, name, value),
        ExpressionKind::Load { address, .. } => substitute(address, name, value),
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
        Statement::Break { .. }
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
        Statement::Break { .. }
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
        Statement::While { body, .. } => vec![body],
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
        Statement::While { body, .. } => vec![body],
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
pub(crate) fn each_statement(body: &[Statement], visit: &mut impl FnMut(&Statement)) {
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
