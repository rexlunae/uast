//! Functions whose address no caller keeps (spec 0005 §2.3g): a function
//! that gives back an address that no call reads gives nothing, so the
//! address it gave (a C++ `*this` from `operator+=`, `append`) is never
//! taken for one that escapes.

use crate::{Claims, Expression, ExpressionKind as K, Literal, Program, Statement, ValueType};
use std::collections::{BTreeSet, HashMap};

/// Makes each function that returns an address, which every call of it
/// drops (a call made as a statement, or given back by a function that
/// itself becomes one of these), and that it calls at least once, give
/// nothing instead: each of its
/// `Return`s gives what it gave only where that is a call of another
/// such function, which is then made as a statement. A function that is
/// exported, whose address is taken, or that gives back anything that
/// may do something when read is left as it is.
///
/// The program is changed only where it still checks after: a rewrite
/// the checker refuses leaves it as it was.
pub(crate) fn drop_unused_returns(program: &mut Program, claims: &Claims) {
    let dropping = unread_returns(program, claims);
    if dropping.is_empty() {
        return;
    }
    let mut trial = program.clone();
    give_nothing(&mut trial, &dropping);
    if trial.check().is_ok() {
        *program = trial;
    }
}

/// The functions [`drop_unused_returns`] makes give nothing.
fn unread_returns(program: &Program, claims: &Claims) -> BTreeSet<String> {
    let mut addressed = BTreeSet::new();
    let mut calls: HashMap<String, usize> = HashMap::new();
    let mut count = |e: &Expression| {
        crate::names::each(e, &mut |part| match &part.kind {
            K::FunctionAddress { name } => {
                addressed.insert(name.clone());
            }
            K::Call { function, .. } => *calls.entry(function.clone()).or_default() += 1,
            _ => {}
        });
    };
    for global in &program.globals {
        count(&global.value);
    }
    let mut every = |body: &[Statement]| {
        crate::names::each_statement(body, &mut |statement| {
            crate::names::expressions(statement)
                .into_iter()
                .for_each(&mut count);
        });
    };
    every(&program.body);
    for function in &program.functions {
        every(&function.body);
    }
    let mut dropping: BTreeSet<String> = program
        .functions
        .iter()
        .filter(|f| {
            f.return_type == ValueType::Pointer
                && !claims.exported.contains(&f.name)
                && !addressed.contains(&f.name)
        })
        .map(|f| f.name.clone())
        .collect();
    loop {
        // The calls of each function that are dropped: made as a
        // statement, or given back by a function being dropped.
        let mut dropped: HashMap<String, usize> = HashMap::new();
        let mut keeps = BTreeSet::new();
        let mut walk = |body: &[Statement], giving: bool, name: Option<&str>, given: &[&str]| {
            let reads = reads_of(body);
            let returned = returned_names(body, &reads);
            let passed = passed_on(body, given);
            let calls_given = calls_given_back(body, &returned, &dropping);
            crate::names::each_statement(body, &mut |statement| match statement {
                Statement::Evaluate { value } => {
                    if let K::Call { function, .. } = &value.kind {
                        *dropped.entry(function.clone()).or_default() += 1;
                    }
                }
                // A call whose value is bound and never read, or read
                // only to be given back by a function being dropped.
                Statement::Let {
                    name: bound, value, ..
                } => {
                    if let K::Call { function, .. } = &value.kind {
                        let read = reads.get(bound).copied().unwrap_or(0);
                        if read == 0 || (giving && returned.contains(bound)) {
                            *dropped.entry(function.clone()).or_default() += 1;
                        }
                    }
                }
                Statement::Return { value } if giving => match &value.kind {
                    K::Call { function, .. } if dropping.contains(function) => {
                        *dropped.entry(function.clone()).or_default() += 1;
                    }
                    _ if pure(value, &passed) => {}
                    K::Name(name) if calls_given.contains(name) => {}
                    _ => {
                        keeps.extend(name.map(str::to_string));
                    }
                },
                _ => {}
            });
        };
        walk(&program.body, false, None, &[]);
        for function in &program.functions {
            let giving = dropping.contains(&function.name);
            let given: Vec<&str> = function
                .parameters
                .iter()
                .map(|p| p.name.as_str())
                .collect();
            walk(&function.body, giving, Some(&function.name), &given);
        }
        let before = dropping.len();
        // A function the program never calls is called from outside it,
        // if at all, by what may read what it gives.
        dropping.retain(|name| {
            let made = calls.get(name).copied().unwrap_or(0);
            !keeps.contains(name) && made > 0 && made == dropped.get(name).copied().unwrap_or(0)
        });
        if dropping.len() == before {
            return dropping;
        }
    }
}

/// `program` with each function of `dropping` giving nothing, and each
/// call of one made as a statement.
fn give_nothing(program: &mut Program, dropping: &BTreeSet<String>) {
    for function in &mut program.functions {
        if dropping.contains(&function.name) {
            function.return_type = ValueType::Unit;
            let returned = returned_names(&function.body, &reads_of(&function.body));
            unbound(&mut function.body, &returned);
            nothing_given(&mut function.body, dropping);
        }
        calls_made(&mut function.body, dropping);
    }
    calls_made(&mut program.body, dropping);
}

/// How many times each name is read in `body`.
fn reads_of(body: &[Statement]) -> HashMap<String, usize> {
    let mut reads = HashMap::new();
    crate::names::each_statement(body, &mut |statement| {
        for e in crate::names::expressions(statement) {
            crate::names::each(e, &mut |part| {
                if let K::Name(name) = &part.kind {
                    *reads.entry(name.clone()).or_default() += 1;
                }
            });
        }
    });
    reads
}

/// How many times each name of `body` is bound or given a new value:
/// by `Let`, `Assign`, or a `Set` of the variable itself.
fn bindings_of(body: &[Statement]) -> HashMap<String, usize> {
    let mut bound = HashMap::new();
    crate::names::each_statement(body, &mut |statement| match statement {
        Statement::Let { name, .. } | Statement::Assign { name, .. } => {
            *bound.entry(name.clone()).or_default() += 1;
        }
        Statement::Set { place, .. } if place.path.is_empty() => {
            *bound.entry(place.root.clone()).or_default() += 1;
        }
        _ => {}
    });
    bound
}

/// The names of `body` read only to be given back: by a `Return`, or
/// by binding another such name (`let t3 = t2; return t3;`). Each is
/// bound once and given no other value, so what it gives back is what
/// it was bound to.
fn returned_names(body: &[Statement], reads: &HashMap<String, usize>) -> BTreeSet<String> {
    let bound = bindings_of(body);
    let once = |name: &String| {
        reads.get(name).copied() == Some(1) && bound.get(name).copied().unwrap_or(0) <= 1
    };
    let mut names = BTreeSet::new();
    crate::names::each_statement(body, &mut |statement| {
        if let Statement::Return { value } = statement
            && let K::Name(name) = &value.kind
            && once(name)
        {
            names.insert(name.clone());
        }
    });
    loop {
        let before = names.len();
        crate::names::each_statement(body, &mut |statement| {
            if let Statement::Let { name, value, .. } = statement
                && names.contains(name)
                && let K::Name(from) = &value.kind
                && once(from)
            {
                names.insert(from.clone());
            }
        });
        if names.len() == before {
            return names;
        }
    }
}

/// `body` without the bindings of `names` to other names: each was read
/// only to be given back, and nothing is given back now.
fn unbound(body: &mut Vec<Statement>, names: &BTreeSet<String>) {
    body.retain(|statement| {
        !matches!(statement, Statement::Let { name, value, .. }
            if names.contains(name) && matches!(value.kind, K::Name(_)))
    });
    for statement in body.iter_mut() {
        for inner in crate::names::bodies_mut(statement) {
            unbound(inner, names);
        }
    }
}

/// `body`, each binding of a call of a dropped function, which gives
/// nothing now, made a call alone: what read it read it only to give it
/// back, which now gives nothing.
fn calls_made(body: &mut [Statement], dropping: &BTreeSet<String>) {
    for statement in body.iter_mut() {
        for inner in crate::names::bodies_mut(statement) {
            calls_made(inner, dropping);
        }
        if let Statement::Let { value, .. } = statement
            && matches!(&value.kind, K::Call { function, .. } if dropping.contains(function))
        {
            let value = std::mem::replace(
                value,
                Expression::new(K::Literal(Literal::Unit), value.span),
            );
            *statement = Statement::Evaluate { value };
        }
    }
}

/// Whether `e` is what a `Return` of a dropped function may leave
/// unread: a literal, a zero, or what the function was given (a
/// parameter, or a name bound to one), never what it made, which may
/// own what it reaches.
fn pure(e: &Expression, passed: &BTreeSet<String>) -> bool {
    match &e.kind {
        K::Name(name) => passed.contains(name),
        K::Literal(_) | K::Zero(_) => true,
        K::Convert { value, .. } => pure(value, passed),
        _ => false,
    }
}

/// The names among `returned` (read only to be given back) that hold
/// what a call of a function being dropped gave: `let t = f(); let u =
/// t; return u;`.
fn calls_given_back(
    body: &[Statement],
    returned: &BTreeSet<String>,
    dropping: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    crate::names::each_statement(body, &mut |statement| {
        if let Statement::Let { name, value, .. } = statement
            && returned.contains(name)
            && matches!(&value.kind, K::Call { function, .. } if dropping.contains(function))
        {
            names.insert(name.clone());
        }
    });
    loop {
        let before = names.len();
        crate::names::each_statement(body, &mut |statement| {
            if let Statement::Let { name, value, .. } = statement
                && returned.contains(name)
                && let K::Name(from) = &value.kind
                && names.contains(from)
            {
                names.insert(name.clone());
            }
        });
        if names.len() == before {
            return names;
        }
    }
}

/// The parameters `given`, and the names of `body` bound to one of them
/// (`let t = this;`).
fn passed_on(body: &[Statement], given: &[&str]) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = given.iter().map(|g| g.to_string()).collect();
    let bound = bindings_of(body);
    names.retain(|name| !bound.contains_key(name));
    loop {
        let before = names.len();
        crate::names::each_statement(body, &mut |statement| {
            if let Statement::Let { name, value, .. } = statement
                && bound.get(name) == Some(&1)
                && let K::Name(from) = &value.kind
                && names.contains(from)
            {
                names.insert(name.clone());
            }
        });
        if names.len() == before {
            return names;
        }
    }
}

/// `body`, its `Return`s giving nothing: one that gave a call of a
/// dropped function makes the call first.
fn nothing_given(body: &mut Vec<Statement>, dropping: &BTreeSet<String>) {
    let mut at = 0;
    while at < body.len() {
        for inner in crate::names::bodies_mut(&mut body[at]) {
            nothing_given(inner, dropping);
        }
        if let Statement::Return { value } = &mut body[at] {
            let span = value.span;
            let given = std::mem::replace(value, Expression::new(K::Literal(Literal::Unit), span));
            if matches!(&given.kind, K::Call { function, .. } if dropping.contains(function)) {
                body.insert(at, Statement::Evaluate { value: given });
                at += 1;
            }
        }
        at += 1;
    }
}
