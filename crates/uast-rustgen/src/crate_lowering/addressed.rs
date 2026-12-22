//! The functions a program takes the address of, and the walk of the
//! expressions of a body that finds them.

use std::collections::HashSet;

use uast_semantic::{Expression, ExpressionKind as K, Place, Program, Projection, Statement};

use crate::dynamic::weight::each_part;

/// The names of the functions a [`FunctionAddress`](K::FunctionAddress)
/// in `program` names.
pub(crate) fn addressed(program: &Program) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut named = |e: &Expression| {
        if let K::FunctionAddress { name } = &e.kind {
            out.insert(name.clone());
        }
    };
    each_expression(&program.body, &mut named);
    for f in &program.functions {
        each_expression(&f.body, &mut named);
        for p in &f.parameters {
            if let Some(d) = &p.default {
                each_inside(d, &mut named);
            }
        }
    }
    for g in &program.globals {
        each_inside(&g.value, &mut named);
    }
    out
}

/// Calls `visit` with `e` and each expression inside it, the indices of
/// the places it names among them.
pub(crate) fn each_inside(e: &Expression, visit: &mut dyn FnMut(&Expression)) {
    visit(e);
    if let K::Address(place)
    | K::Borrow { place, .. }
    | K::Move { place }
    | K::Measure { place, .. }
    | K::Resize { place, .. } = &e.kind
    {
        indices(place, visit);
    }
    each_part(e, &mut |part| each_inside(part, visit));
}

/// Calls `visit` with each index of `place` and each expression inside
/// one.
fn indices(place: &Place, visit: &mut dyn FnMut(&Expression)) {
    for step in &place.path {
        if let Projection::Index(i) = step {
            each_inside(i, visit);
        }
    }
}

/// Calls `visit` with each expression `body` evaluates, in the bodies of
/// its statements too, and each expression inside one.
pub(crate) fn each_expression(body: &[Statement], visit: &mut dyn FnMut(&Expression)) {
    for s in body {
        match s {
            Statement::Let { value, .. }
            | Statement::Assign { value, .. }
            | Statement::Return { value }
            | Statement::Evaluate { value } => each_inside(value, visit),
            Statement::Set { place, value, .. } => {
                each_inside(value, visit);
                indices(place, visit);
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
                each_inside(a, visit);
                each_inside(b, visit);
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                each_inside(condition, visit);
                each_expression(then_body, visit);
                each_expression(else_body, visit);
            }
            Statement::While {
                condition, body, ..
            } => {
                each_inside(condition, visit);
                each_expression(body, visit);
            }
            Statement::ForEach { iterable, body, .. } => {
                each_inside(iterable, visit);
                each_expression(body, visit);
            }
            Statement::Print { values } => values.iter().for_each(|v| each_inside(v, visit)),
            Statement::Assert { condition } => each_inside(condition, visit),
            Statement::Raise { value } => value.iter().for_each(|v| each_inside(v, visit)),
            Statement::Spread { from, .. } => each_inside(from, visit),
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                each_expression(body, visit);
                for h in handlers {
                    if let Some(matches) = &h.matches {
                        each_inside(matches, visit);
                    }
                    each_expression(&h.body, visit);
                }
                each_expression(else_body, visit);
                each_expression(finally_body, visit);
            }
            Statement::Match { scrutinee, arms } => {
                each_inside(scrutinee, visit);
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        each_inside(g, visit);
                    }
                    each_expression(&arm.body, visit);
                }
            }
            Statement::Defer { body } => each_expression(body, visit),
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => {
                each_expression(body, visit);
                for h in handlers {
                    each_expression(&h.body, visit);
                }
                each_expression(finally_body, visit);
            }
            Statement::TypedRaise { value } => each_inside(value, visit),
            Statement::VolatileStore { address, value, .. }
            | Statement::SetInsert {
                set: address,
                value,
            }
            | Statement::ContainerRemove {
                container: address,
                key: value,
            } => {
                each_inside(address, visit);
                each_inside(value, visit);
            }
            Statement::MapInsert { map, key, value } => {
                each_inside(map, visit);
                each_inside(key, visit);
                each_inside(value, visit);
            }
            Statement::Select { arms, default_body } => {
                for arm in arms {
                    each_inside(&arm.channel, visit);
                    if let Some(v) = &arm.send_value {
                        each_inside(v, visit);
                    }
                    each_expression(&arm.body, visit);
                }
                if let Some(d) = default_body {
                    each_expression(d, visit);
                }
            }
            Statement::Fence { .. }
            | Statement::Break { .. }
            | Statement::Continue { .. }
            | Statement::Goto { .. }
            | Statement::Label { .. }
            | Statement::Unbind { .. } => {}
        }
    }
}
