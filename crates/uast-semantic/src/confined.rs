//! Parameters that hold what they are given for the call alone: a
//! function reads and writes through such a parameter, and passes it on
//! only to a parameter that holds it so, so that nothing made of it is
//! left once the call returns.
use crate::names::{each_statement, expressions, indices};
use crate::references::children;
use crate::{Expression, ExpressionKind as K, Place, Program, Projection, Statement};
use std::collections::{HashMap, HashSet};

/// A parameter, by where its function is among the program's and where
/// it is among the function's parameters.
pub(crate) type Parameter = (usize, usize);

/// Which of the parameters `asked` hold what they are given for the
/// call alone: each, and every parameter it is passed on to, uses it
/// only to reach through it (to read and write what it reaches, or to
/// measure or resize a run there), and passes it, or a borrow of a part
/// of what it reaches, only to a parameter of a function of the program
/// that holds it so too. A parameter passed on to itself, or round a
/// cycle, holds it so where nothing else keeps it.
pub(crate) fn held_for_the_call(
    program: &Program,
    asked: impl IntoIterator<Item = Parameter>,
) -> HashSet<Parameter> {
    let mut named: HashMap<&str, usize> = HashMap::new();
    for (at, function) in program.functions.iter().enumerate() {
        named.entry(function.name.as_str()).or_insert(at);
    }
    // What each parameter is passed on to, or none where it is kept.
    let mut read: HashMap<Parameter, Option<Vec<Parameter>>> = HashMap::new();
    let mut queue: Vec<Parameter> = asked.into_iter().collect();
    while let Some(parameter) = queue.pop() {
        if read.contains_key(&parameter) {
            continue;
        }
        let on = passed_on(program, &named, parameter);
        if let Some(on) = &on {
            queue.extend(on.iter().copied());
        }
        read.insert(parameter, on);
    }
    // A parameter that keeps it, and each passed on to one that does.
    let mut by: HashMap<Parameter, Vec<Parameter>> = HashMap::new();
    for (parameter, on) in &read {
        for to in on.iter().flatten() {
            by.entry(*to).or_default().push(*parameter);
        }
    }
    let mut keep: Vec<Parameter> = read
        .iter()
        .filter(|(_, on)| on.is_none())
        .map(|(parameter, _)| *parameter)
        .collect();
    let mut kept: HashSet<Parameter> = keep.iter().copied().collect();
    while let Some(parameter) = keep.pop() {
        for from in by.get(&parameter).into_iter().flatten() {
            if kept.insert(*from) {
                keep.push(*from);
            }
        }
    }
    read.into_keys()
        .filter(|parameter| !kept.contains(parameter))
        .collect()
}

/// The parameters `parameter` is passed on to, where its function uses
/// it in no other way than to reach through it; none where it does.
fn passed_on(
    program: &Program,
    named: &HashMap<&str, usize>,
    (function, at): Parameter,
) -> Option<Vec<Parameter>> {
    let function = &program.functions[function];
    let name = function.parameters.get(at)?.name.as_str();
    let mut on = vec![];
    let mut held = true;
    each_statement(&function.body, &mut |statement| {
        match statement {
            Statement::Let { name: bound, .. } | Statement::Assign { name: bound, .. } => {
                held &= bound != name;
            }
            Statement::Set { place, .. } => held &= !place.root.eq(name) || through(place),
            _ => {}
        }
        for expression in expressions(statement) {
            held &= reached_through(program, named, name, expression, &mut on);
        }
    });
    held.then_some(on)
}

/// Whether `place` reaches through its variable, a reference.
fn through(place: &Place) -> bool {
    place.path.first() == Some(&Projection::Target)
}

/// Whether `e` uses the variable `name` only to reach through it, or to
/// pass it on, adding to `on` the parameters it is passed to.
fn reached_through(
    program: &Program,
    named: &HashMap<&str, usize>,
    name: &str,
    e: &Expression,
    on: &mut Vec<Parameter>,
) -> bool {
    let each =
        |e: &Expression, on: &mut Vec<Parameter>| reached_through(program, named, name, e, on);
    match &e.kind {
        K::Name(other) => other != name,
        K::Target { reference } if matches!(&reference.kind, K::Name(other) if other == name) => {
            true
        }
        K::Call {
            function,
            arguments,
        } => {
            let mut held = true;
            for (at, argument) in arguments.iter().enumerate() {
                let lent = match &argument.kind {
                    K::Name(other) => other == name,
                    K::Borrow { place, .. } => place.root == name && through(place),
                    _ => false,
                };
                if !lent {
                    held &= each(argument, on);
                    continue;
                }
                match named.get(function.as_str()) {
                    Some(&callee) if at < program.functions[callee].parameters.len() => {
                        on.push((callee, at));
                    }
                    // What the program does not define may keep it.
                    _ => held = false,
                }
                if let K::Borrow { place, .. } = &argument.kind {
                    for index in indices(place) {
                        held &= each(index, on);
                    }
                }
            }
            held
        }
        K::Address(place) | K::Move { place } | K::Borrow { place, .. } if place.root == name => {
            false
        }
        K::Measure { place, .. } if place.root == name && !through(place) => false,
        K::Resize {
            place,
            count,
            value,
        } => {
            (place.root != name || through(place))
                && indices(place).all(|index| each(index, on))
                && each(count, on)
                && each(value, on)
        }
        _ => children(e).into_iter().all(|part| each(part, on)),
    }
}
