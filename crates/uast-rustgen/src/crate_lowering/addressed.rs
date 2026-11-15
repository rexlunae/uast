//! The functions a program takes the address of.

use std::collections::HashSet;

use uast_semantic::{Expression, ExpressionKind as K, Program, Projection, Statement};

use crate::dynamic::weight::each_part;

/// The names of the functions a [`FunctionAddress`](K::FunctionAddress)
/// in `program` names.
pub(crate) fn addressed(program: &Program) -> HashSet<String> {
    let mut out = HashSet::new();
    statements(&program.body, &mut out);
    for f in &program.functions {
        statements(&f.body, &mut out);
        for p in &f.parameters {
            if let Some(d) = &p.default {
                expression(d, &mut out);
            }
        }
    }
    for g in &program.globals {
        expression(&g.value, &mut out);
    }
    out
}

fn expression(e: &Expression, out: &mut HashSet<String>) {
    if let K::FunctionAddress { name } = &e.kind {
        out.insert(name.clone());
    }
    if let K::Address(place) = &e.kind {
        for step in &place.path {
            if let Projection::Index(i) = step {
                expression(i, out);
            }
        }
    }
    each_part(e, &mut |part| expression(part, out));
}

fn statements(body: &[Statement], out: &mut HashSet<String>) {
    for s in body {
        match s {
            Statement::Let { value, .. }
            | Statement::Assign { value, .. }
            | Statement::Return { value }
            | Statement::Evaluate { value } => expression(value, out),
            Statement::Set { place, value, .. } => {
                expression(value, out);
                for step in &place.path {
                    if let Projection::Index(i) = step {
                        expression(i, out);
                    }
                }
            }
            Statement::Push { list: a, value: b }
            | Statement::Store {
                address: a,
                value: b,
                ..
            }
            | Statement::Remove {
                container: a,
                key: b,
            } => {
                expression(a, out);
                expression(b, out);
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                expression(condition, out);
                statements(then_body, out);
                statements(else_body, out);
            }
            Statement::While {
                condition, body, ..
            } => {
                expression(condition, out);
                statements(body, out);
            }
            Statement::ForEach { iterable, body, .. } => {
                expression(iterable, out);
                statements(body, out);
            }
            Statement::Print { values } => values.iter().for_each(|v| expression(v, out)),
            Statement::Assert { condition } => expression(condition, out),
            Statement::Raise { value } => value.iter().for_each(|v| expression(v, out)),
            Statement::Spread { from, .. } => expression(from, out),
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                statements(body, out);
                for h in handlers {
                    statements(&h.body, out);
                }
                statements(else_body, out);
                statements(finally_body, out);
            }
            Statement::Break { .. }
            | Statement::Continue { .. }
            | Statement::Goto { .. }
            | Statement::Label { .. }
            | Statement::Unbind { .. } => {}
        }
    }
}
