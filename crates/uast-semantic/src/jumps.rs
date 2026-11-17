//! Gotos made structured: a body's `Goto`s and `Label`s become loops,
//! conditionals and one integer variable, for a host that has no jumps.
//!
//! A goto sets the variable to its label's number. Everything after it is
//! guarded by the variable being zero, so control falls through the body
//! in order, skipping what it passes, until it reaches the label, which
//! clears the variable. A conditional or loop with the label inside is
//! entered when the variable names a label in it. A goto out of a loop
//! breaks out of it; one to a label earlier in the body runs the whole
//! body again from the top, as far as the label.
//!
//! A binding made where a goto may skip it is bound at the top of the
//! body, to the zero of its type, and assigned where it stood.

use std::collections::{HashMap, HashSet};

use uast_core::Span;

use crate::names::{bodies_mut, each_statement};
use crate::{
    BinaryOp, Expression, ExpressionKind as K, Literal, Signedness, Statement, UnaryOp, ValueType,
};

/// The type of the variable that holds the label a goto jumps to.
const LABEL_NUMBER: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

/// Leaves no `Goto` or `Label` in `body`, which does what it did.
/// `fresh` gives a binding or loop label of the stem it is passed, unique
/// in the body. A body with neither is left as it is.
///
/// The bindings a goto may skip move to the top of the body, so each
/// must be the only binding of its name in the body, and no parameter or
/// global the body reads may share it.
///
/// A body with a jump into a `ForEach` or a `Try`, a goto out of a `Try`
/// with a `finally` body, a goto to a label it does not have, or a
/// binding a goto may skip with no type stated or bound more than once,
/// is an error.
pub fn structure_jumps(
    body: &mut Vec<Statement>,
    fresh: &mut dyn FnMut(&str) -> String,
) -> Result<(), String> {
    let mut defined = HashSet::new();
    let mut targets = HashSet::new();
    let mut bound: HashMap<String, usize> = HashMap::new();
    each_statement(body, &mut |statement| match statement {
        Statement::Let { name, .. } => *bound.entry(name.clone()).or_default() += 1,
        Statement::Label { name } => {
            defined.insert(name.clone());
        }
        Statement::Goto { label } => {
            targets.insert(label.clone());
        }
        _ => {}
    });
    if let Some(missing) = targets.iter().find(|t| !defined.contains(*t)) {
        return Err(format!(
            "a goto to `{missing}`, a label the body does not have"
        ));
    }
    if targets.is_empty() {
        if !defined.is_empty() {
            *body = strip_labels(std::mem::take(body));
        }
        return Ok(());
    }
    let mut sorted: Vec<_> = targets.into_iter().collect();
    sorted.sort();
    let numbers = sorted
        .into_iter()
        .enumerate()
        .map(|(i, label)| (label, i as i128 + 1))
        .collect();
    let jump = fresh("jump");
    let mut jumps = Jumps {
        numbers,
        jump: jump.clone(),
        hoisted: vec![Statement::Let {
            name: jump.clone(),
            value_type: Some(LABEL_NUMBER),
            value: number(0),
            span: Span::EMPTY,
        }],
        bound,
        fresh,
    };
    let wrap = (jumps.fresh)("jumps");
    let mut inner = jumps.list(std::mem::take(body), None)?;
    inner.push(Statement::If {
        condition: jumps.idle(),
        then_body: vec![Statement::Break {
            label: Some(wrap.clone()),
        }],
        else_body: vec![],
    });
    let mut out = jumps.hoisted;
    out.push(Statement::While {
        condition: boolean(true),
        body: inner,
        label: Some(wrap),
    });
    *body = strip_labels(out);
    Ok(())
}

/// The state of one body's structuring.
struct Jumps<'f> {
    /// Each label a goto jumps to, and its number.
    numbers: HashMap<String, i128>,
    /// The variable holding the number of the label being jumped to, or
    /// zero.
    jump: String,
    /// The bindings made at the top of the body.
    hoisted: Vec<Statement>,
    /// How many times the body binds each name.
    bound: HashMap<String, usize>,
    fresh: &'f mut dyn FnMut(&str) -> String,
}

/// The loop whose body is being structured: its label and the labels a
/// goto jumps to inside it.
type Loop<'a> = Option<(&'a str, &'a HashSet<String>)>;

impl Jumps<'_> {
    /// The labels a goto jumps to that `body` holds.
    fn labels(&self, body: &[Statement]) -> HashSet<String> {
        let mut found = HashSet::new();
        each_statement(body, &mut |s| {
            if let Statement::Label { name } = s
                && self.numbers.contains_key(name)
            {
                found.insert(name.clone());
            }
        });
        found
    }

    /// The labels the gotos in `body` jump to.
    fn targets(body: &[Statement]) -> HashSet<String> {
        let mut found = HashSet::new();
        each_statement(body, &mut |s| {
            if let Statement::Goto { label } = s {
                found.insert(label.clone());
            }
        });
        found
    }

    /// No jump under way: `jump == 0`.
    fn idle(&self) -> Expression {
        binary(BinaryOp::Equal, name(&self.jump), number(0))
    }

    /// The jump under way is to one of `labels`.
    fn jumping_to(&self, labels: &HashSet<String>) -> Expression {
        let mut sorted: Vec<_> = labels.iter().map(|l| self.numbers[l]).collect();
        sorted.sort();
        sorted
            .into_iter()
            .map(|n| binary(BinaryOp::Equal, name(&self.jump), number(n)))
            .reduce(|a, b| binary(BinaryOp::Or, a, b))
            .unwrap_or_else(|| boolean(false))
    }

    /// A fresh boolean bound at the top of the body.
    fn flag(&mut self) -> String {
        let flag = (self.fresh)("entered");
        self.hoisted.push(Statement::Let {
            name: flag.clone(),
            value_type: Some(ValueType::Boolean),
            value: boolean(false),
            span: Span::EMPTY,
        });
        flag
    }

    /// `list` structured, as (part of) the body of `in_loop` when it is one.
    fn list(&mut self, list: Vec<Statement>, in_loop: Loop) -> Result<Vec<Statement>, String> {
        let mut out = vec![];
        let mut group = vec![];
        for statement in list {
            let labelled = !self.labels(std::slice::from_ref(&statement)).is_empty();
            let targets = Self::targets(std::slice::from_ref(&statement));
            if labelled {
                self.guard(&mut group, &mut out);
                self.labelled(statement, &mut out)?;
            } else if !targets.is_empty() {
                let s = self.jumping(statement)?;
                group.push(s);
                self.guard(&mut group, &mut out);
            } else {
                match statement {
                    Statement::Label { .. } => {}
                    Statement::Let {
                        name,
                        value_type,
                        value,
                        span,
                    } => {
                        let Some(vt) = value_type else {
                            return Err(format!(
                                "`{name}`, a binding a goto may skip, has no type stated"
                            ));
                        };
                        if self.bound[&name] > 1 {
                            return Err(format!(
                                "`{name}`, a binding a goto may skip, is bound more than once"
                            ));
                        }
                        self.hoisted.push(Statement::Let {
                            name: name.clone(),
                            value: Expression::new(K::Zero(vt), Span::EMPTY),
                            value_type: Some(vt),
                            span,
                        });
                        group.push(Statement::Assign { name, value, span });
                    }
                    other => group.push(other),
                }
                continue;
            }
            // A jump out of the loop leaves it.
            if let Some((label, inside)) = in_loop {
                let out_of: HashSet<String> = targets.difference(inside).cloned().collect();
                if !out_of.is_empty() {
                    out.push(Statement::If {
                        condition: self.jumping_to(&out_of),
                        then_body: vec![Statement::Break {
                            label: Some(label.into()),
                        }],
                        else_body: vec![],
                    });
                }
            }
        }
        self.guard(&mut group, &mut out);
        Ok(out)
    }

    /// `group`, run when no jump is under way, to `out`.
    fn guard(&self, group: &mut Vec<Statement>, out: &mut Vec<Statement>) {
        if !group.is_empty() {
            out.push(Statement::If {
                condition: self.idle(),
                then_body: std::mem::take(group),
                else_body: vec![],
            });
        }
    }

    /// A statement holding gotos and no label they jump to, structured.
    fn jumping(&mut self, statement: Statement) -> Result<Statement, String> {
        Ok(match statement {
            Statement::Goto { label } => Statement::Assign {
                name: self.jump.clone(),
                value: number(self.numbers[&label]),
                span: Span::EMPTY,
            },
            Statement::If {
                condition,
                then_body,
                else_body,
            } => Statement::If {
                condition,
                then_body: self.list(then_body, None)?,
                else_body: self.list(else_body, None)?,
            },
            Statement::While {
                condition,
                body,
                label,
            } => {
                let label = label.unwrap_or_else(|| (self.fresh)("loop"));
                let none = HashSet::new();
                let body = self.list(body, Some((&label, &none)))?;
                Statement::While {
                    condition,
                    body,
                    label: Some(label),
                }
            }
            Statement::ForEach {
                name,
                iterable,
                body,
                label,
            } => {
                let label = label.unwrap_or_else(|| (self.fresh)("loop"));
                let none = HashSet::new();
                let body = self.list(body, Some((&label, &none)))?;
                Statement::ForEach {
                    name,
                    iterable,
                    body,
                    label: Some(label),
                }
            }
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                // The `finally` body would run with the jump under way,
                // which skips it.
                if !finally_body.is_empty() {
                    return Err("a goto out of a try block with a finally body".into());
                }
                let body = self.list(body, None)?;
                let mut structured = vec![];
                for mut handler in handlers {
                    handler.body = self.list(handler.body, None)?;
                    structured.push(handler);
                }
                Statement::Try {
                    body,
                    handlers: structured,
                    else_body: self.list(else_body, None)?,
                    finally_body: self.list(finally_body, None)?,
                }
            }
            other => other,
        })
    }

    /// A statement holding a label a goto jumps to, structured, to `out`.
    fn labelled(&mut self, statement: Statement, out: &mut Vec<Statement>) -> Result<(), String> {
        match statement {
            Statement::Label { name: label } => {
                let jump = self.jump.clone();
                out.push(Statement::If {
                    condition: binary(BinaryOp::Equal, name(&jump), number(self.numbers[&label])),
                    then_body: vec![Statement::Assign {
                        name: jump,
                        value: number(0),
                        span: Span::EMPTY,
                    }],
                    else_body: vec![],
                });
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                // Entered as it would be, or at the branch holding the label.
                let entered = self.flag();
                let into_then = self.labels(&then_body);
                out.push(Statement::If {
                    condition: self.idle(),
                    then_body: vec![assign(&entered, condition)],
                    else_body: vec![assign(&entered, self.jumping_to(&into_then))],
                });
                out.push(Statement::If {
                    condition: name(&entered),
                    then_body: self.list(then_body, None)?,
                    else_body: self.list(else_body, None)?,
                });
            }
            Statement::While {
                condition,
                body,
                label,
            } => {
                // Each iteration tests the condition, unless it is entered
                // at a label inside.
                let label = label.unwrap_or_else(|| (self.fresh)("loop"));
                let inside = self.labels(&body);
                let entered = self.flag();
                let mut inner = vec![
                    Statement::If {
                        condition: self.idle(),
                        then_body: vec![assign(&entered, condition)],
                        else_body: vec![assign(&entered, self.jumping_to(&inside))],
                    },
                    Statement::If {
                        condition: not(name(&entered)),
                        then_body: vec![Statement::Break {
                            label: Some(label.clone()),
                        }],
                        else_body: vec![],
                    },
                ];
                inner.extend(self.list(body, Some((&label, &inside)))?);
                out.push(Statement::While {
                    condition: boolean(true),
                    body: inner,
                    label: Some(label),
                });
            }
            Statement::ForEach { .. } => {
                return Err("a goto into a loop over a collection".into());
            }
            Statement::Try { .. } => return Err("a goto into a try block".into()),
            _ => unreachable!("only a label or a statement with a body holds a label"),
        }
        Ok(())
    }
}

/// `body` without its labels.
fn strip_labels(body: Vec<Statement>) -> Vec<Statement> {
    body.into_iter()
        .filter(|s| !matches!(s, Statement::Label { .. }))
        .map(|mut s| {
            for inner in bodies_mut(&mut s) {
                *inner = strip_labels(std::mem::take(inner));
            }
            s
        })
        .collect()
}

fn number(n: i128) -> Expression {
    Expression::new(
        K::Literal(Literal::Fixed {
            value: n.to_string(),
            bits: 32,
            signedness: Signedness::Signed,
        }),
        Span::EMPTY,
    )
}

fn boolean(b: bool) -> Expression {
    Expression::new(K::Literal(Literal::Boolean(b)), Span::EMPTY)
}

fn name(binding: &str) -> Expression {
    Expression::new(K::Name(binding.into()), Span::EMPTY)
}

fn not(e: Expression) -> Expression {
    Expression::new(
        K::Unary {
            op: UnaryOp::Not,
            operand: Box::new(e),
        },
        Span::EMPTY,
    )
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    Expression::new(
        K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        Span::EMPTY,
    )
}

fn assign(binding: &str, value: Expression) -> Statement {
    Statement::Assign {
        name: binding.into(),
        value,
        span: Span::EMPTY,
    }
}
