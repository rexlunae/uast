//! Finalizers made of destructors: a method the program itself calls on
//! each value of a record where the value ends
//! ([`Destructor`](crate::MemberRole::Destructor)) is the record's
//! [`Finalizer`](crate::MemberRole::Finalizer) when every call of it is
//! one a finalizer runs, and the calls are then no longer written.
use crate::names::{each, each_statement, expressions};
use crate::{
    Expression, ExpressionKind as K, Hold, MemberRole, Program, Statement, TypeDefinition, TypeId,
    ValueType,
};
use std::collections::{HashMap, HashSet};

/// Takes out of a function the calls of one record's destructor that
/// stand where the record's finalizer would run.
struct Ended<'a> {
    /// The record.
    of: ValueType,
    /// Its destructor.
    destructor: &'a str,
    /// The program, for the records that have a finalizer already.
    program: &'a Program,
    /// What each function, defined or declared, returns.
    returns: &'a HashMap<String, ValueType>,
    /// The variables that hold the record or one with a finalizer, by
    /// scope, innermost last: each by its name, and whether it holds
    /// the record.
    scopes: Vec<Vec<(String, bool)>>,
    /// The variables of the function whose values nothing but the
    /// function's own assignments changes: its parameters and what it
    /// binds, but for those it takes the address of, borrows or moves.
    stable: HashSet<String>,
    /// The loops around the statement, innermost last: each one's label
    /// and how many scopes are open outside its body.
    loops: Vec<(Option<String>, usize)>,
}

impl Ended<'_> {
    /// Whether a `Let` of `value` as `stated` binds the record, or
    /// (`false`) another that has a finalizer; neither is `None`.
    fn held(&self, stated: Option<ValueType>, value: &Expression) -> Option<bool> {
        let ty = stated.or(match &value.kind {
            K::Call { function, .. } => self.returns.get(function).copied(),
            K::CallAddress { return_type, .. } => Some(*return_type),
            K::Record { value_type, .. } | K::Load { value_type, .. } => Some(*value_type),
            K::Zero(ty) => Some(*ty),
            _ => None,
        })?;
        if ty == self.of {
            Some(true)
        } else {
            self.program.finalized(ty).then_some(false)
        }
    }

    /// Whether `statement` is the destructor called on the variable
    /// `name`, whole.
    fn ends(&self, statement: &Statement, name: &str) -> bool {
        let Statement::Evaluate { value } = statement else {
            return false;
        };
        let K::Call {
            function,
            arguments,
        } = &value.kind
        else {
            return false;
        };
        function == self.destructor
            && matches!(
                arguments.as_slice(),
                [Expression { kind: K::Borrow { place, .. }, .. }]
                    if place.root == name && place.path.is_empty()
            )
    }

    /// Takes from the end of `out` the destructor's calls on the
    /// variables of the scopes from `from` on, the last bound first:
    /// what a finalizer runs there. Whether they were all there, and
    /// run before every finalizer the program has already: those run
    /// after what is written, so a variable with one that was bound
    /// later than a variable of the record would then end before it
    /// where it ended after.
    fn take(&self, out: &mut Vec<Statement>, from: usize) -> bool {
        let ending: Vec<&(String, bool)> = self.scopes[from..]
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev())
            .collect();
        let last = ending.iter().rposition(|(_, record)| *record);
        if last.is_some_and(|last| ending[..last].iter().any(|(_, record)| !record)) {
            return false;
        }
        let expected: Vec<&String> = ending
            .iter()
            .filter(|(_, record)| *record)
            .map(|(name, _)| name)
            .collect();
        let Some(start) = out.len().checked_sub(expected.len()) else {
            return false;
        };
        let all = out[start..]
            .iter()
            .zip(&expected)
            .all(|(statement, name)| self.ends(statement, name));
        if all {
            out.truncate(start);
        }
        all
    }

    /// `body` without the calls a finalizer runs, when every variable
    /// of it that holds the record is ended by them and nowhere else.
    fn block(&mut self, body: Vec<Statement>) -> Option<Vec<Statement>> {
        use Statement as S;
        self.scopes.push(vec![]);
        let depth = self.scopes.len() - 1;
        let mut out = vec![];
        let mut left = false;
        for statement in body {
            left = matches!(
                statement,
                S::Return { .. } | S::Break { .. } | S::Continue { .. }
            );
            match statement {
                S::Let {
                    name,
                    value_type,
                    value,
                    span,
                } => {
                    if let Some(record) = self.held(value_type, &value) {
                        self.scopes[depth].push((name.clone(), record));
                    }
                    out.push(S::Let {
                        name,
                        value_type,
                        value,
                        span,
                    });
                }
                S::If {
                    condition,
                    then_body,
                    else_body,
                } => out.push(S::If {
                    condition,
                    then_body: self.block(then_body)?,
                    else_body: self.block(else_body)?,
                }),
                S::While {
                    condition,
                    body,
                    label,
                } => {
                    self.loops.push((label.clone(), self.scopes.len()));
                    let body = self.block(body)?;
                    self.loops.pop();
                    out.push(S::While {
                        condition,
                        body,
                        label,
                    });
                }
                S::Return { value } => {
                    // A finalizer runs once the value given is computed,
                    // where the calls written ran before: the same thing
                    // when the value is one no call changes, a constant
                    // or a variable of the function that only the
                    // function reaches.
                    let computed = match &value.kind {
                        K::Literal(_) | K::Zero(_) => true,
                        K::Name(name) => self.stable.contains(name),
                        _ => false,
                    };
                    let any = self
                        .scopes
                        .iter()
                        .any(|scope| scope.iter().any(|(_, record)| *record));
                    if any && !computed || !self.take(&mut out, 0) {
                        return None;
                    }
                    out.push(S::Return { value });
                }
                S::Break { ref label } | S::Continue { ref label } => {
                    let from = self
                        .loops
                        .iter()
                        .rev()
                        .find(|(of, _)| label.is_none() || of == label)
                        .map_or(depth, |(_, from)| *from);
                    if !self.take(&mut out, from) {
                        return None;
                    }
                    out.push(statement);
                }
                // Anything else that holds statements is not followed.
                other if !crate::names::bodies(&other).is_empty() => return None,
                other => out.push(other),
            }
        }
        if !left && !self.take(&mut out, depth) {
            return None;
        }
        self.scopes.pop();
        Some(out)
    }
}

/// Whether `body` names the function `function` anywhere.
fn names(body: &[Statement], function: &str) -> bool {
    let mut found = false;
    each_statement(body, &mut |statement| {
        for expression in expressions(statement) {
            found |= mentions(expression, function);
        }
    });
    found
}

/// Whether `e` calls the function `function` or takes its address.
fn mentions(e: &Expression, function: &str) -> bool {
    let mut found = false;
    each(e, &mut |e| {
        found |= matches!(
            &e.kind,
            K::Call { function: name, .. } | K::FunctionAddress { name } if name == function
        );
    });
    found
}

/// Whether a name is bound more than once in `body`, or is a parameter's.
fn rebinds(body: &[Statement], parameters: &[crate::Parameter]) -> bool {
    let mut seen: std::collections::HashSet<String> =
        parameters.iter().map(|p| p.name.clone()).collect();
    let mut twice = false;
    each_statement(body, &mut |statement| {
        if let Statement::Let { name, .. } = statement {
            twice |= !seen.insert(name.clone());
        }
    });
    twice
}

/// `program` with the destructor `destructor` of the record `of` its
/// finalizer, when that is what the program's calls of it are.
fn finalized(program: &Program, of: TypeId, destructor: &str) -> Option<Program> {
    let function = program.functions.iter().find(|f| f.name == destructor)?;
    let [object] = function.parameters.as_slice() else {
        return None;
    };
    let ValueType::Reference(id) = object.value_type else {
        return None;
    };
    let ends = matches!(
        program.definition(id),
        Some(TypeDefinition::Access {
            target,
            hold: Hold::Borrowed { .. },
            nullable: false,
        }) if *target == ValueType::Aggregate(of)
    );
    if !ends || function.return_type != ValueType::Unit || program.finalizer(of).is_some() {
        return None;
    }
    let returns: HashMap<String, ValueType> = program
        .functions
        .iter()
        .map(|f| (f.name.clone(), f.return_type))
        .chain(
            program
                .declarations
                .iter()
                .map(|d| (d.name.clone(), d.return_type)),
        )
        .collect();
    let mut made = program.clone();
    if names(&made.body, destructor) || made.globals.iter().any(|g| mentions(&g.value, destructor))
    {
        return None;
    }
    for f in &mut made.functions {
        let mut stable: HashSet<String> = f.parameters.iter().map(|p| p.name.clone()).collect();
        let mut reached = HashSet::new();
        each_statement(&f.body, &mut |statement| {
            if let Statement::Let { name, .. } = statement {
                stable.insert(name.clone());
            }
            for expression in expressions(statement) {
                each(expression, &mut |e| {
                    if let K::Address(place)
                    | K::Borrow { place, .. }
                    | K::Move { place }
                    | K::Measure { place, .. }
                    | K::Resize { place, .. } = &e.kind
                    {
                        reached.insert(place.root.clone());
                    }
                });
            }
        });
        stable.retain(|name| !reached.contains(name));
        let mut ended = Ended {
            of: ValueType::Aggregate(of),
            destructor,
            program,
            returns: &returns,
            scopes: vec![],
            loops: vec![],
            stable,
        };
        let mut holds = false;
        each_statement(&f.body, &mut |statement| {
            if let Statement::Let {
                value_type, value, ..
            } = statement
            {
                holds |= ended.held(*value_type, value) == Some(true);
            }
        });
        if !holds && !names(&f.body, destructor) {
            continue;
        }
        // Each call names the variable it ends, which no other variable
        // of the function is named as.
        if rebinds(&f.body, &f.parameters) {
            return None;
        }
        f.body = ended.block(std::mem::take(&mut f.body))?;
        // What is left of the destructor's calls is no finalizer's.
        if names(&f.body, destructor) {
            return None;
        }
    }
    let member = made.members.iter_mut().find(|m| m.function == destructor)?;
    member.role = MemberRole::Finalizer;
    made.check().is_ok().then_some(made)
}

/// See [`Program::finalize`].
pub(crate) fn run(program: &mut Program) {
    // A destructor that is not a finalizer's while another is still
    // called after it may be one once that other is a finalizer: each
    // is tried again, in the order of the members, until a round
    // changes nothing. A round only makes finalizers of destructors, so
    // there are no more rounds than destructors.
    loop {
        let destructors: Vec<(TypeId, String)> = program
            .members
            .iter()
            .filter(|m| m.role == MemberRole::Destructor)
            .map(|m| (m.of, m.function.clone()))
            .collect();
        let mut changed = false;
        for (of, destructor) in destructors {
            if let Some(made) = finalized(program, of, &destructor) {
                *program = made;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}
