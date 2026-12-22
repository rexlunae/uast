//! How much of the function it is rendered in a statement or an expression
//! takes: about one for each thing it does. What a function holds on the
//! stack grows with what is rendered in it, so bodies are split by this.

use super::deeper;
use uast_semantic::{Argument, Expression, ExpressionKind as K, Projection, Statement};

/// The most an expression takes of the function it is in: one that would
/// take more is given a function of its own, and takes a call.
pub(super) const HEAVY: usize = 24;

/// What `s` takes where it stands: itself, its expressions, and the bodies
/// in it that are rendered in place.
pub(super) fn of_statement(s: &Statement) -> usize {
    let bodies: [&[Statement]; 2] = match s {
        Statement::If {
            then_body,
            else_body,
            ..
        } => [then_body, else_body],
        Statement::While { body, .. } | Statement::ForEach { body, .. } => [body, &[]],
        // The other parts of a try are functions of their own.
        Statement::Try { finally_body, .. } => [finally_body, &[]],
        _ => [&[], &[]],
    };
    deeper(|| alone(s) + bodies.iter().map(|body| of_statements(body)).sum::<usize>())
}

/// What `body` takes rendered in place.
pub(super) fn of_statements(body: &[Statement]) -> usize {
    body.iter().map(of_statement).sum()
}

/// What `s` takes apart from the bodies in it: itself and its expressions.
pub(super) fn alone(s: &Statement) -> usize {
    1 + match s {
        Statement::Let { value, .. }
        | Statement::Assign { value, .. }
        | Statement::Return { value }
        | Statement::Evaluate { value }
        | Statement::Spread { from: value, .. }
        | Statement::If {
            condition: value, ..
        }
        | Statement::While {
            condition: value, ..
        }
        | Statement::Assert { condition: value }
        | Statement::ForEach {
            iterable: value, ..
        } => of_expression(value),
        Statement::Set { place, value, .. } => {
            let path = place.path.iter().map(|step| match step {
                Projection::Field(_) | Projection::Target | Projection::TupleIndex(_) => 1,
                Projection::Index(index) => of_expression(index),
            });
            of_expression(value) + path.sum::<usize>()
        }
        Statement::Push {
            list: one,
            value: other,
        }
        | Statement::Remove {
            container: one,
            key: other,
        } => of_expression(one) + of_expression(other),
        Statement::Print { values } => values.iter().map(of_expression).sum(),
        Statement::Raise { value } => value.iter().map(of_expression).sum(),
        Statement::Store { .. }
        | Statement::VolatileStore { .. }
        | Statement::Fence { .. }
        | Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. }
        | Statement::Try { .. }
        | Statement::TypedTry { .. }
        | Statement::Defer { .. }
        | Statement::Unbind { .. } => 0,
        Statement::Match { scrutinee, .. } => of_expression(scrutinee),
        Statement::TypedRaise { value } => of_expression(value),
        Statement::MapInsert { map, key, value } => {
            of_expression(map) + of_expression(key) + of_expression(value)
        }
        Statement::SetInsert { set: a, value: b }
        | Statement::ContainerRemove {
            container: a,
            key: b,
        } => of_expression(a) + of_expression(b),
        Statement::Select { arms, .. } => arms
            .iter()
            .map(|a| of_expression(&a.channel) + a.send_value.as_ref().map_or(0, of_expression))
            .sum(),
    }
}

/// What `e` takes of the function it is rendered in: its nodes, and no
/// more than [`HEAVY`].
pub(super) fn of_expression(e: &Expression) -> usize {
    let mut left = HEAVY;
    count(e, &mut left);
    HEAVY - left
}

/// Takes the nodes of `e` from `left`, as far as it goes.
fn count(e: &Expression, left: &mut usize) {
    if *left == 0 {
        return;
    }
    *left -= 1;
    deeper(|| each_part(e, &mut |part| count(part, left)));
}

/// Each expression `e` is made of directly. A namespace's body is a
/// function of its own, so nothing of it is counted.
pub(crate) fn each_part(e: &Expression, visit: &mut dyn FnMut(&Expression)) {
    match &e.kind {
        K::Literal(_)
        | K::Name(_)
        | K::Zero(_)
        | K::Address(_)
        | K::Text { .. }
        | K::Measure { .. }
        | K::Count { .. }
        | K::Duplicate { .. }
        | K::Move { .. }
        | K::Borrow { .. }
        | K::Function { .. }
        | K::FunctionAddress { .. }
        | K::Import { .. }
        | K::Namespace { .. }
        | K::Bound { .. } => {}
        K::CallAddress {
            address, arguments, ..
        } => {
            visit(address);
            arguments.iter().for_each(visit);
        }
        K::Binary { left, right, .. } => {
            visit(left);
            visit(right);
        }
        K::Unary { operand: value, .. }
        | K::Convert { value, .. }
        | K::Load { address: value, .. }
        | K::Target { reference: value }
        | K::Own { value, .. }
        | K::Field { value, .. }
        | K::Length { value, .. }
        | K::Assign { value, .. } => visit(value),
        K::Repeat { value, count, .. } | K::Resize { value, count, .. } => {
            visit(value);
            visit(count);
        }
        K::Index { value, index } => {
            visit(value);
            visit(index);
        }
        K::Call { arguments, .. } => arguments.iter().for_each(visit),
        K::Record { fields, .. } | K::New { fields, .. } => {
            fields.iter().for_each(|(_, value)| visit(value));
        }
        K::Array { elements, .. } => elements.iter().for_each(|(_, value)| visit(value)),
        K::Sequence { elements, .. } | K::Tuple { elements } => elements.iter().for_each(visit),
        K::Map { entries } => {
            for (key, value) in entries {
                visit(key);
                visit(value);
            }
        }
        K::Invoke { callee, arguments } => {
            visit(callee);
            for argument in arguments {
                match argument {
                    Argument::Positional(e)
                    | Argument::Keyword(_, e)
                    | Argument::Spread(e)
                    | Argument::SpreadKeywords(e) => visit(e),
                }
            }
        }
        K::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            visit(condition);
            visit(then_value);
            visit(else_value);
        }
        K::Slice {
            value,
            start,
            stop,
            step,
        } => {
            visit(value);
            for bound in [start, stop, step].into_iter().flatten() {
                visit(bound);
            }
        }
        K::Class { bases, members, .. } => {
            bases.iter().for_each(&mut *visit);
            visit(members);
        }
        K::None { .. } | K::Closure { .. } | K::ChannelNew { .. } => {}
        K::CheckedBinary { left, right, .. } => {
            visit(left);
            visit(right);
        }
        K::CheckedUnary { operand: value, .. }
        | K::Some { value, .. }
        | K::Share { value, .. }
        | K::CloneRef { reference: value }
        | K::Downgrade {
            reference: value, ..
        }
        | K::Upgrade {
            reference: value, ..
        }
        | K::CellNew { value, .. }
        | K::CellGet { cell: value }
        | K::IsInstance { value, .. }
        | K::Downcast { value, .. }
        | K::Await { future: value }
        | K::Yield { value }
        | K::VolatileLoad { address: value, .. }
        | K::Join { handle: value }
        | K::Receive { channel: value, .. }
        | K::ContainerLen {
            container: value, ..
        } => visit(value),
        K::Variant { fields, .. } => fields.iter().for_each(|(_, v)| visit(v)),
        K::CallValue { callee, arguments }
        | K::Spawn {
            callee, arguments, ..
        } => {
            visit(callee);
            arguments.iter().for_each(visit);
        }
        K::CellSet { cell: a, value: b }
        | K::Send {
            channel: a,
            value: b,
        }
        | K::MapGet { map: a, key: b, .. }
        | K::MapContains {
            container: a,
            key: b,
        } => {
            visit(a);
            visit(b);
        }
        K::Atomic {
            address,
            value,
            expected,
            ..
        } => {
            visit(address);
            if let Some(v) = value {
                visit(v);
            }
            if let Some(exp) = expected {
                visit(exp);
            }
        }
        K::TypedTuple { elements, .. } | K::SetLiteral { elements, .. } => {
            elements.iter().for_each(visit)
        }
        K::TypedMap { entries, .. } => {
            for (k, v) in entries {
                visit(k);
                visit(v);
            }
        }
    }
}
