//! Finalizers made of destructors: a method the program itself calls on
//! each value of a record where the value ends
//! ([`Destructor`](crate::MemberRole::Destructor)) is the record's
//! [`Finalizer`](crate::MemberRole::Finalizer) when every call of it is
//! one a finalizer runs, and the calls are then no longer written.
use crate::called::{Called, bound};
use crate::names::{each, each_statement, expressions};
use crate::promoted::Promoted;
use crate::{
    Expression, ExpressionKind as K, Hold, MemberRole, Program, Statement, TypeDefinition, TypeId,
    ValueType,
};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Takes out of a function the calls of one record's destructor that
/// stand where the record's finalizer would run.
struct Ended<'a> {
    /// The record.
    of: ValueType,
    /// Its destructor.
    destructor: &'a str,
    /// The records that have a finalizer already.
    finalized: &'a HashSet<TypeId>,
    /// What a call of each name gives ([`Program::returns`]).
    returns: &'a HashMap<String, ValueType>,
    /// The variables that hold the record or one with a finalizer, by
    /// scope, innermost last: each by its name, and whether it holds
    /// the record.
    scopes: Vec<Vec<(String, bool)>>,
    /// The variables of the function whose values nothing but the
    /// function's own assignments changes: its parameters and what it
    /// binds, but for those it takes the address of, borrows or moves.
    stable: HashSet<String>,
    /// The parameters, and the variables of the scopes open at the
    /// statement: a name that is none of them is a global's.
    open: HashSet<String>,
    /// The variables each open scope binds, innermost last.
    binds: Vec<Vec<String>>,
    /// The variables of the function whose address it takes.
    addressed: HashSet<String>,
    /// The loops around the statement, innermost last: each one's label
    /// and how many scopes are open outside its body.
    loops: Vec<(Option<String>, usize)>,
}

impl Ended<'_> {
    /// Whether a `Let` of `value` as `stated` binds the record, or
    /// (`false`) another that has a finalizer; neither is `None`.
    fn held(&self, stated: Option<ValueType>, value: &Expression) -> Option<bool> {
        let ty = bound(stated, value, self.returns)?;
        if ty == self.of {
            Some(true)
        } else {
            matches!(ty, ValueType::Aggregate(id) if self.finalized.contains(&id)).then_some(false)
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
        self.binds.push(vec![]);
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
                    // A variable bound after one of the record, which
                    // the destructor may reach by its address, ends
                    // before a finalizer would run, where it ended after
                    // the call.
                    let later = self.addressed.contains(&name)
                        && self
                            .scopes
                            .iter()
                            .any(|scope| scope.iter().any(|(_, record)| *record));
                    if later {
                        return None;
                    }
                    if let Some(record) = self.held(value_type, &value) {
                        self.scopes[depth].push((name.clone(), record));
                    }
                    self.open.insert(name.clone());
                    self.binds[depth].push(name.clone());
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
                    // function reaches. A name no variable in scope has
                    // is a global's, whatever the function binds it to
                    // elsewhere.
                    let computed = match &value.kind {
                        K::Literal(_) | K::Zero(_) => true,
                        K::Name(name) => self.open.contains(name) && self.stable.contains(name),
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
        for name in self.binds.pop().into_iter().flatten() {
            self.open.remove(&name);
        }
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

/// The functions of `program` that change, each with its body without
/// the calls, when the destructor `destructor` of the record `of` is its
/// finalizer: that is what the program's calls of it are. Nothing of the
/// program is changed, and only the bodies that call it are copied.
fn finalized(
    program: &Program,
    index: &Called,
    of: TypeId,
    destructor: &str,
) -> Option<Vec<(usize, Vec<Statement>)>> {
    let function = &program.functions[*index.functions.get(destructor)?];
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
    if !ends
        || function.return_type != ValueType::Unit
        || index.finalized.contains(&of)
        || index.outside.contains(destructor)
        || index.refused.contains(&of)
    {
        return None;
    }
    let holding = index.holds.get(&of);
    if holding.is_some_and(|holding| holding.iter().any(|at| index.labelled.contains(at))) {
        return None;
    }
    let mut made = vec![];
    for at in index.tried(of, destructor) {
        let f = &program.functions[at];
        if !holding.is_some_and(|holding| holding.contains(&at)) && !names(&f.body, destructor) {
            continue;
        }
        // Each call names the variable it ends, which no other variable
        // of the function is named as.
        if rebinds(&f.body, &f.parameters) {
            return None;
        }
        let mut stable: HashSet<String> = f.parameters.iter().map(|p| p.name.clone()).collect();
        let mut reached = HashSet::new();
        let mut addressed = HashSet::new();
        each_statement(&f.body, &mut |statement| {
            if let Statement::Let { name, .. } = statement {
                stable.insert(name.clone());
            }
            for expression in expressions(statement) {
                each(expression, &mut |e| {
                    if let K::Address(place) = &e.kind {
                        addressed.insert(place.root.clone());
                    }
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
            finalized: &index.finalized,
            returns: &index.returns,
            scopes: vec![],
            loops: vec![],
            stable,
            open: f.parameters.iter().map(|p| p.name.clone()).collect(),
            binds: vec![],
            addressed,
        };
        let body = ended.block(f.body.clone())?;
        // What is left of the destructor's calls is no finalizer's.
        if names(&body, destructor) {
            return None;
        }
        made.push((at, body));
    }
    Some(made)
}

/// Makes finalizers of the destructors of `program` that are called as
/// one, in place, and gives what it changed.
///
/// A destructor that is not a finalizer's while another is still called
/// after it may be one once that other is a finalizer, so each is tried
/// in the order of the members, round after round, until a round
/// changes nothing. Each is tried alone: two whose records' variables
/// are bound in both orders, in two functions, each find the other's
/// call after theirs, and both stay called, though they would be
/// finalizers made together. Past the first round only those are tried whose
/// answer may have changed: the destructors called in, or of a record
/// held in, a function the last ones made finalizers were tried against.
/// Whether a destructor is a finalizer's is read from those functions
/// alone, so this gives what trying every one each round gives.
///
/// With `checked`, each is kept only if the program then checks, and
/// every other is tried again once one is kept: what checks is read
/// from the whole program. Nothing is then given to put back.
fn promote(
    program: &mut Program,
    destructors: &[(usize, TypeId, String)],
    checked: bool,
) -> Promoted {
    let mut index = Called::new(program, destructors);
    let mut changed = Promoted::default();
    let mut left: BTreeSet<usize> = (0..destructors.len()).collect();
    let mut done = vec![false; destructors.len()];
    let mut from = 0;
    // The next of the round, or the first of the next round.
    while let Some(&at) = left.range(from..).next().or_else(|| left.iter().next()) {
        left.remove(&at);
        from = at + 1;
        let (member, of, destructor) = &destructors[at];
        let member = *member;
        let Some(made) = finalized(program, &index, *of, destructor) else {
            continue;
        };
        let mut one = Promoted::default();
        for (function, body) in made {
            let old = std::mem::replace(&mut program.functions[function].body, body);
            one.bodies.insert(function, old);
        }
        program.members[member].role = MemberRole::Finalizer;
        one.members.push(member);
        if checked && program.check().is_err() {
            one.undo(program);
            continue;
        }
        index.finalized.insert(program.members[member].of);
        done[at] = true;
        if checked {
            left.extend((0..destructors.len()).filter(|other| !done[*other]));
        } else {
            let mut read = index.tried(*of, destructor);
            if let Some(holding) = index.holds.get(&program.members[member].of) {
                read.extend(holding);
            }
            for function in read {
                left.extend(index.within[function].iter().filter(|other| !done[**other]));
            }
        }
        // What is kept with a check of its own is never put back: the
        // bodies it replaced are dropped here.
        if !checked {
            changed.then(one);
        }
    }
    changed
}

/// See [`Program::finalize`].
pub(crate) fn run(program: &mut Program) {
    let destructors: Vec<(usize, TypeId, String)> = program
        .members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role == MemberRole::Destructor)
        .map(|(at, m)| (at, m.of, m.function.clone()))
        .collect();
    // What does not check is left as it is: what the check holds a
    // finalizer to cannot be read from it.
    if destructors.is_empty() || program.check().is_err() {
        return;
    }
    // Making a finalizer of a destructor holds the program to more and
    // takes out calls that broke nothing, so a program that checked
    // before and checks with every finalizer made checks with each of
    // them made in turn: it is then checked once, not once for each.
    // What the check would refuse of a record's finalizer is declined
    // before (Called::refused), so this is the path a program takes.
    let changed = promote(program, &destructors, false);
    if changed.members.is_empty() || program.check().is_ok() {
        return;
    }
    changed.undo(program);
    // Otherwise each is kept only if the program checks with it.
    promote(program, &destructors, true);
}
