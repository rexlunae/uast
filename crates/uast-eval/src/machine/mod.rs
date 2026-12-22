//! Programs with machine types: `Fixed` integers that wrap, `Pointer`s,
//! records and arrays copied as values, globals, and memory read and
//! written through addresses ([`Load`](uast_semantic::ExpressionKind::Load),
//! [`Store`](uast_semantic::Statement::Store),
//! [`Address`](uast_semantic::ExpressionKind::Address)), as C, C++ and
//! other compiled languages lower to them.
//!
//! The evaluator's own values have no width and no memory, so such a
//! program is rewritten before it runs: every record, array and global, and
//! every scalar whose address is taken, lives in a block of memory the
//! interpreter keeps, reached by its address; loads, stores and copies go
//! through the machine operations ([`Operation`], run by [`intrinsics`]), and `Fixed`
//! arithmetic is kept to its width. A program with none of these runs as
//! it is.
mod entry;
mod finalizers;
mod format;
mod format_argument;
mod format_error;
mod format_spec;
mod holder;
mod interfaces;
mod intrinsics;
mod lowering;
mod memory;
mod operation;
mod owner_parts;
mod owner_walk;
mod piece;
mod scalar;
mod system;
mod variable;

pub(crate) use memory::Memory;
pub(crate) use operation::Operation;

use lowering::{Lowering, visit_expression};
use uast_semantic::{ExpressionKind as K, Program, Statement, TypeDefinition, ValueType};

/// `program` rewritten to run on the evaluator's values and its memory,
/// when it has machine constructs; otherwise as it is.
pub(crate) fn lower(program: Program) -> Program {
    if !needs(&program) {
        return program;
    }
    let mut program = program;
    finalizers::run(&mut program);
    interfaces::run(&mut program);
    let shape = Lowering::shape(&program);
    Lowering::new(&program, &shape).program(program)
}

/// Whether `program` has globals, records or arrays, or an expression or
/// statement that reads or writes memory, borrows a variable or reaches a
/// value through a reference to one, or computes with `Fixed` integers or
/// binary32 floats, which only the lowering rounds after each operation.
fn needs(program: &Program) -> bool {
    if !program.globals.is_empty()
        || program.types.iter().any(|t| {
            matches!(
                t,
                TypeDefinition::Record { .. } | TypeDefinition::Array { .. }
            )
        })
    {
        return true;
    }
    let mut found = false;
    let mut statements: Vec<&Statement> = program.body.iter().collect();
    for f in &program.functions {
        found |= f.parameters.iter().any(|p| {
            matches!(
                p.value_type,
                ValueType::Fixed { .. } | ValueType::Pointer | ValueType::Float32
            )
        }) || matches!(
            f.return_type,
            ValueType::Fixed { .. } | ValueType::Pointer | ValueType::Float32
        );
        statements.extend(&f.body);
    }
    let mut machine = |e: &uast_semantic::Expression| {
        visit_expression(e, &mut |e| {
            found |= matches!(
                &e.kind,
                K::Load { .. }
                    | K::Address(_)
                    | K::Borrow { .. }
                    | K::Target { .. }
                    | K::Own { .. }
                    | K::Repeat { .. }
                    | K::Resize { .. }
                    | K::Text { .. }
                    | K::Measure { .. }
                    | K::Move { .. }
                    | K::FunctionAddress { .. }
                    | K::CallAddress { .. }
                    | K::Literal(uast_semantic::Literal::Fixed { .. })
                    | K::Convert {
                        to: ValueType::Fixed { .. } | ValueType::Pointer | ValueType::Float32,
                        ..
                    }
                    | K::Zero(ValueType::Float32)
                    | K::CheckedBinary { .. }
                    | K::CheckedUnary { .. }
                    | K::VolatileLoad { .. }
                    | K::Atomic { .. }
            );
        })
    };
    for d in program
        .functions
        .iter()
        .flat_map(|f| &f.parameters)
        .filter_map(|p| p.default.as_ref())
    {
        machine(d);
    }
    for s in statements {
        each_expression(s, &mut machine);
    }
    found
        || writes_memory(&program.body)
        || program.functions.iter().any(|f| writes_memory(&f.body))
}

/// Whether a statement of `body`, or one nested in it, stores to memory or
/// writes the value a reference reaches. Iterative so deeply nested programs
/// never overflow the stack.
fn writes_memory(body: &[Statement]) -> bool {
    let mut stack: Vec<&[Statement]> = vec![body];
    while let Some(stmts) = stack.pop() {
        for s in stmts {
            match s {
                Statement::Store { .. }
                | Statement::VolatileStore { .. }
                | Statement::TypedTry { .. }
                | Statement::TypedRaise { .. } => return true,
                Statement::Set { place, .. } => {
                    if place
                        .path
                        .iter()
                        .any(|step| matches!(step, uast_semantic::Projection::Target))
                    {
                        return true;
                    }
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    stack.push(then_body);
                    stack.push(else_body);
                }
                Statement::While { body, .. }
                | Statement::ForEach { body, .. }
                | Statement::Defer { body } => stack.push(body),
                Statement::Match { arms, .. } => {
                    for a in arms {
                        stack.push(&a.body);
                    }
                }
                Statement::Select { arms, default_body } => {
                    for a in arms {
                        stack.push(&a.body);
                    }
                    if let Some(d) = default_body {
                        stack.push(d);
                    }
                }
                Statement::Try {
                    body,
                    handlers,
                    else_body,
                    finally_body,
                } => {
                    stack.push(body);
                    for h in handlers {
                        stack.push(&h.body);
                    }
                    stack.push(else_body);
                    stack.push(finally_body);
                }
                _ => {}
            }
        }
    }
    false
}

fn each_expression(s: &Statement, f: &mut dyn FnMut(&uast_semantic::Expression)) {
    lowering::visit_statements(std::slice::from_ref(s), f);
}

#[cfg(test)]
mod tests;
