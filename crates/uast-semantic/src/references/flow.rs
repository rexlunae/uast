use super::FunctionFacts;
use crate::{BinaryOp, Expression, ExpressionKind as K, Statement};
use std::collections::HashSet;

/// What running a statement, a block of them or an expression from its
/// start says of a pointer: whether the program has by then read or
/// written through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// It has, whatever path was taken, and before anything that might
    /// have ended or left the function.
    Derefs,
    /// It has not, and control goes on to what comes next.
    Passes,
    /// It has not, and control may have left: by a jump, a return, a loop
    /// that may not end or a call that may not come back.
    Stops,
}

impl Flow {
    /// Whether every run of `body` from its start reads or writes through
    /// the candidate numbered `candidate` before it can do anything else a
    /// caller could observe. `entered` says whether a function reads or
    /// writes through its parameter at an index in that way, and
    /// `returning` holds the functions that always return.
    pub(crate) fn block(
        body: &[Statement],
        facts: &FunctionFacts,
        candidate: usize,
        entered: &dyn Fn(&str, usize) -> bool,
        returning: &HashSet<String>,
    ) -> Flow {
        for statement in body {
            match Self::statement(statement, facts, candidate, entered, returning) {
                Flow::Passes => {}
                other => return other,
            }
        }
        Flow::Passes
    }

    fn statement(
        statement: &Statement,
        facts: &FunctionFacts,
        candidate: usize,
        entered: &dyn Fn(&str, usize) -> bool,
        returning: &HashSet<String>,
    ) -> Flow {
        let through =
            |address: &Expression| facts.origin(address).is_some_and(|(c, _)| c == candidate);
        let event = |e: &Expression| event(e, facts, candidate, entered, returning);
        match statement {
            // The value is computed, then the store is made.
            Statement::Store { address, value, .. } => match event(value) {
                Flow::Passes if through(address) => Flow::Derefs,
                Flow::Passes => event(address),
                other => other,
            },
            Statement::Let { .. }
            | Statement::Assign { .. }
            | Statement::Set { .. }
            | Statement::Evaluate { .. } => first(crate::names::expressions(statement), &event),
            Statement::If {
                condition,
                then_body,
                else_body,
            } => match event(condition) {
                Flow::Passes => match (
                    Self::block(then_body, facts, candidate, entered, returning),
                    Self::block(else_body, facts, candidate, entered, returning),
                ) {
                    (Flow::Derefs, Flow::Derefs) => Flow::Derefs,
                    (Flow::Stops, _) | (_, Flow::Stops) => Flow::Stops,
                    _ => Flow::Passes,
                },
                other => other,
            },
            // What ends the function, may not end, or is a place a jump
            // may come to.
            other => match first(crate::names::expressions(other), &event) {
                Flow::Derefs => Flow::Derefs,
                _ => Flow::Stops,
            },
        }
    }
}

/// The first of `expressions`, in order, that does not pass.
fn first(expressions: Vec<&Expression>, event: &dyn Fn(&Expression) -> Flow) -> Flow {
    for expression in expressions {
        match event(expression) {
            Flow::Passes => {}
            other => return other,
        }
    }
    Flow::Passes
}

/// What evaluating `e` says of the candidate, its parts taken in the order
/// they are evaluated.
fn event(
    e: &Expression,
    facts: &FunctionFacts,
    candidate: usize,
    entered: &dyn Fn(&str, usize) -> bool,
    returning: &HashSet<String>,
) -> Flow {
    let through = |address: &Expression| facts.origin(address).is_some_and(|(c, _)| c == candidate);
    let event = |e: &Expression| event(e, facts, candidate, entered, returning);
    match &e.kind {
        K::Load { address, .. } if through(address) => Flow::Derefs,
        // What is evaluated only on some paths proves nothing, and a call
        // there may not come back.
        K::Binary {
            op: BinaryOp::And | BinaryOp::Or,
            left,
            right,
        } => match event(left) {
            Flow::Passes if crate::names::calls(right) => Flow::Stops,
            other => other,
        },
        K::Conditional {
            condition,
            then_value,
            else_value,
        } => match event(condition) {
            Flow::Passes if crate::names::calls(then_value) || crate::names::calls(else_value) => {
                Flow::Stops
            }
            other => other,
        },
        // A call of a function that itself reads or writes through the
        // parameter it is given the pointer for does so before it can do
        // anything else; a call of a function that always returns goes
        // on; any other call may not come back.
        K::Call {
            function,
            arguments,
        } => {
            let mut enters = false;
            for (index, argument) in arguments.iter().enumerate() {
                if through(argument) {
                    enters |= entered(function, index);
                    continue;
                }
                match event(argument) {
                    Flow::Passes => {}
                    other => return other,
                }
            }
            if enters {
                Flow::Derefs
            } else if returning.contains(function) {
                Flow::Passes
            } else {
                Flow::Stops
            }
        }
        K::CallAddress { .. } => match first(super::children(e), &event) {
            Flow::Passes => Flow::Stops,
            other => other,
        },
        _ => first(super::children(e), &event),
    }
}
