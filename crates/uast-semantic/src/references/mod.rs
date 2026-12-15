//! Finds the pointers a program uses as references to one value, and makes
//! them references ([`Program::infer_references`]).
//!
//! A pointer says only where a byte is. Most pointers in a program written
//! in C, C++, Pascal or Go, or lifted from machine code, are used far more
//! narrowly: to read and write one value another variable holds, for the
//! length of a call. That narrower intent is an
//! [`Access`](crate::TypeDefinition::Access), and it is what a `ref`
//! parameter, an `inout` argument or a Rust `&mut` says outright.
//!
//! Nothing here guesses. A pointer becomes a reference only when every use
//! of it in the program is one a reference allows, and every pointer left
//! as it was is reported with the evidence that was missing
//! ([`Fallback`]).
mod accesses;
#[cfg(test)]
mod accesses_tests;
mod addressed;
mod argument_source;
mod call_site;
mod candidate;
mod candidate_kind;
mod constant;
mod declined;
mod dispatch;
mod dispatched;
mod enclosed;
mod fields;
mod flow;
mod function_facts;
mod global_names;
mod indexed;
mod lending;
mod made;
mod numbered;
mod numbered_body;
#[cfg(test)]
mod numbered_tests;
mod offsets;
#[cfg(test)]
mod offsets_tests;
mod origin;
mod pointer_use;
mod reached;
#[cfg(test)]
mod reached_tests;
mod return_source;
mod rewriter;
mod scanner;
mod slots;
mod unused_returns;

use accesses::Accesses;
use addressed::Addressed;
use argument_source::ArgumentSource;
use call_site::CallSite;
use candidate::Candidate;
use candidate_kind::CandidateKind;
use constant::Constant;
use declined::Declined;
use dispatch::Dispatch;
use dispatched::Dispatched;
use enclosed::Enclosed;
use flow::Flow;
use function_facts::FunctionFacts;
use global_names::GlobalNames;
use indexed::Indexed;
pub(crate) use lending::Lending;
use made::Made;
use numbered::Numbered;
use numbered_body::NumberedBody;
pub(crate) use offsets::Offsets;
use origin::Origin;
use pointer_use::PointerUse;
use reached::Reached;
use return_source::ReturnSource;
use rewriter::Rewriter;
use scanner::Scanner;
use slots::{Owning, stored};

use crate::checked_in::CheckedIn;
use crate::{
    Claims, Expression, ExpressionKind as K, Fallback, FallbackReason, Hold, Literal, Program,
    Projection, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use uast_core::Span;

/// The functions taken to lend, by name ([`Lending`]).
pub(crate) type Lendings = std::collections::BTreeMap<String, Lending>;

/// Makes the references the uses allow, taking the fields in `owning` to
/// own what they hold and the functions in `lending` to lend. The result
/// is not checked.
fn infer_with(
    program: &mut Program,
    claims: &Claims,
    owning: &Owning,
    lending: &Lendings,
) -> Vec<Fallback> {
    // Where the fields of each record reached lie: no record is changed
    // here, though types are added.
    let offsets = Offsets::default();
    let mut addressed = HashSet::new();
    let mut note = |e: &Expression| {
        crate::names::each(e, &mut |part| {
            if let K::FunctionAddress { name } = &part.kind {
                addressed.insert(name.clone());
            }
        });
    };
    for global in &program.globals {
        note(&global.value);
    }
    for function in &program.functions {
        crate::names::each_statement(&function.body, &mut |statement| {
            crate::names::expressions(statement)
                .into_iter()
                .for_each(&mut note);
        });
    }
    crate::names::each_statement(&program.body, &mut |statement| {
        crate::names::expressions(statement)
            .into_iter()
            .for_each(&mut note);
    });

    let dispatch = Dispatch::read(program, claims);
    let defined: HashSet<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
    // How many parameters each function takes, the first of a name.
    let mut arities: HashMap<&str, usize> = HashMap::new();
    for f in &program.functions {
        arities.entry(f.name.as_str()).or_insert(f.parameters.len());
    }
    let constants = Constant::all(program, claims);
    let global = std::rc::Rc::new(GlobalNames::new(program));
    let owners = crate::Owners::new(program);
    let mut candidates: Vec<Candidate> = vec![];
    let mut facts: Vec<FunctionFacts> = vec![];
    let mut calls: Vec<CallSite> = vec![];
    let mut shared: Vec<BTreeSet<String>> = vec![];
    // Functions called from where the arguments are not looked into.
    let mut outside: Vec<String> = vec![];
    for (index, function) in program.functions.iter().enumerate() {
        let mut scanner = Scanner {
            program,
            offsets: &offsets,
            index,
            function,
            defined: &defined,
            facts: FunctionFacts::new(global.clone()),
            candidates: &mut candidates,
            calls: vec![],
            shared: BTreeSet::new(),
            unknown_calls: vec![],
            checked: vec![],
            claims,
            labels: false,
            owning,
            constants: &constants,
            owners: &owners,
            lending,
        };
        scanner.run(claims, &addressed);
        calls.extend(scanner.calls);
        outside.extend(scanner.unknown_calls);
        shared.push(scanner.shared);
        facts.push(scanner.facts);
    }
    // The top-level body calls functions too, with addresses that are not
    // looked into.
    crate::names::each_statement(&program.body, &mut |statement| {
        for expression in crate::names::expressions(statement) {
            crate::names::each(expression, &mut |part| {
                if let K::Call { function, .. } = &part.kind {
                    outside.push(function.clone());
                }
            });
        }
    });

    // The functions with calls that are not seen, or reached through
    // their address.
    let unseen: HashSet<&str> = outside
        .iter()
        .map(String::as_str)
        .chain(addressed.iter().map(String::as_str))
        .collect();

    // The candidate each pointer parameter is, by function name and index.
    let mut parameters: Parameters = HashMap::new();
    for (number, candidate) in candidates.iter().enumerate() {
        if let CandidateKind::Parameter { index } = candidate.kind {
            parameters
                .entry(program.functions[candidate.function].name.clone())
                .or_default()
                .insert(index, number);
        }
    }
    for callee in &outside {
        for number in parameters
            .get(callee)
            .into_iter()
            .flat_map(|of| of.values())
        {
            candidates[*number].kill(FallbackReason::CallerAddress);
        }
    }
    // The parameters that take an owner: those whose function releases
    // what they are passed, and those that pass it on to one that takes.
    // A function called from outside the program takes none, since such
    // a caller may pass null.
    loop {
        let mut changed = false;
        for number in 0..candidates.len() {
            let candidate = &candidates[number];
            let name = &program.functions[candidate.function].name;
            if candidate.takes
                || !matches!(candidate.kind, CandidateKind::Parameter { .. })
                || claims.exported.contains(name)
            {
                continue;
            }
            let takes = candidate.uses.iter().any(|u| match u {
                PointerUse::Release | PointerUse::Kept { .. } => true,
                PointerUse::Pass {
                    callee,
                    index,
                    offset: 0,
                    ..
                } => parameter(&parameters, callee, *index).is_some_and(|to| candidates[to].takes),
                _ => false,
            });
            if takes {
                candidates[number].takes = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // The pointers that reach a run of values: those indexed, or read or
    // written past their first value, and the parameters that pass what
    // they are given on to one of those.
    for candidate in &mut candidates {
        let size = candidate
            .target
            .and_then(|target| offsets.size(program, target))
            .unwrap_or(0);
        let parameter = matches!(candidate.kind, CandidateKind::Parameter { .. });
        // An owner reaches what it was made with: a run where the
        // allocation was of a count of values, whatever its uses.
        if candidate.kind.is_owner() {
            continue;
        }
        candidate.several = candidate.uses.iter().any(|u| match u {
            PointerUse::ElementRead { .. }
            | PointerUse::ElementWrite { .. }
            | PointerUse::Walked { .. } => true,
            PointerUse::Read { offset, .. } | PointerUse::Write { offset, .. } => {
                parameter && size > 0 && *offset >= size
            }
            // What is measured to its first zero has elements to it.
            PointerUse::Measure => parameter,
            _ => false,
        });
    }
    // What is given constant text is given all its elements.
    for call in &calls {
        for (index, source) in call.sources.iter().enumerate() {
            if let ArgumentSource::Constant { constant } = source
                && let Some(number) = parameter(&parameters, &call.callee, index)
                && candidates[number].target == Some(constants[*constant].element)
            {
                candidates[number].several = true;
            }
        }
    }
    loop {
        let mut changed = false;
        for number in 0..candidates.len() {
            let candidate = &candidates[number];
            // What a function of the program gave is a run where every
            // owner that function returns is one.
            if let CandidateKind::Owner { giver: Some(giver) } = &candidate.kind
                && !candidate.several
                && gives_run(&global, &candidates, &facts, giver)
            {
                candidates[number].several = true;
                changed = true;
                continue;
            }
            if candidate.several || !matches!(candidate.kind, CandidateKind::Parameter { .. }) {
                continue;
            }
            let several = candidate.uses.iter().any(|u| match u {
                PointerUse::Pass {
                    callee,
                    index,
                    offset: 0,
                    ..
                } => parameter(&parameters, callee, *index).is_some_and(|to| {
                    candidates[to].several && candidates[to].target == candidate.target
                }),
                _ => false,
            });
            if several {
                candidates[number].several = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for candidate in &mut candidates {
        let name = &program.functions[candidate.function].name;
        if candidate.several
            && matches!(candidate.kind, CandidateKind::Parameter { .. })
            && claims.exported.contains(name)
        {
            candidate.kill(FallbackReason::Uncounted);
        }
    }
    // What an owner holds is moved out of it by its release, or by a pass
    // to a parameter that takes it: once at most on any path, with no use
    // of the owner after. A parameter that takes is moved out of on every
    // path, since its caller no longer holds what it passed.
    for number in 0..candidates.len() {
        if !candidates[number].owns() {
            continue;
        }
        let function = candidates[number].function;
        let names = names_of(&candidates, &facts, number);
        let origin = |e: &Expression| facts[function].origin(e);
        let moves = |e: &Expression| match &e.kind {
            K::Call {
                function,
                arguments,
            } if defined.contains(function.as_str()) => {
                arguments.iter().enumerate().any(|(index, argument)| {
                    origin(argument) == Some((number, 0))
                        && parameter(&parameters, function, index)
                            .is_some_and(|to| candidates[to].takes)
                })
            }
            K::Call {
                function,
                arguments,
            } => {
                // The role names which argument is the owner; the rest
                // are not it.
                matches!(
                    claims.roles.get(function),
                    Some(crate::MemoryRole::Releases { pointer })
                        if arguments.get(*pointer).and_then(origin) == Some((number, 0))
                )
            }
            _ => false,
        };
        let uses = |e: &Expression| match &e.kind {
            K::Name(name) => names.contains(name),
            K::Address(place) | K::Borrow { place, .. } => names.contains(&place.root),
            _ => false,
        };
        let named = |name: &str| names.contains(name);
        let body = &program.functions[function].body;
        let rest = if candidates[number].takes {
            Some(&body[..])
        } else {
            following(body, &candidates[number].name)
        };
        let stores = |s: &crate::Statement| {
            stored(program, &offsets, &candidates, &facts[function], owning, s)
                .is_some_and(|(kept, _, _)| kept == number)
        };
        let followed =
            rest.and_then(|rest| crate::life::Life::after(rest, &moves, &uses, &named, &stores));
        let absent = |e: &Expression| {
            facts[function]
                .null_test(e)
                .filter(|(tested, _)| *tested == number)
                .map(|(_, null)| null)
        };
        let taken =
            !candidates[number].takes || crate::life::Life::always(body, &moves, &absent, &stores);
        if followed.is_none() || !taken {
            candidates[number].kill(FallbackReason::Released);
        }
    }
    // A variable is passed once to a call and named nowhere else in it:
    // two references to one value, or a reference and a use of the value,
    // are what a reference rules out.
    for call in &calls {
        for (index, source) in call.sources.iter().enumerate() {
            let ArgumentSource::Candidate { candidate, .. } = *source else {
                continue;
            };
            let names = names_of(&candidates, &facts, candidate);
            let clash =
                call.mentions.iter().enumerate().any(|(other, named)| {
                    other != index && named.iter().any(|n| names.contains(n))
                });
            if clash && let Some(number) = parameter(&parameters, &call.callee, index) {
                candidates[number].kill(FallbackReason::Aliased);
            }
        }
    }
    // What a lender gives borrows what its argument reaches for as long
    // as it is used: the argument is not named again until its last use,
    // as a Rust borrow returned holds its lender.
    for number in 0..candidates.len() {
        let CandidateKind::Lent { index, .. } = candidates[number].kind else {
            continue;
        };
        let function = candidates[number].function;
        let body = &program.functions[function].body;
        let name = candidates[number].name.clone();
        let lender = lent_argument(body, &name, index)
            .and_then(|argument| facts[function].origin(argument))
            .map(|(candidate, _)| names_of(&candidates, &facts, candidate));
        let clear = lender.is_some_and(|lender| {
            following(body, &name).is_some_and(|rest| {
                let mentions = |s: &crate::Statement, of: &dyn Fn(&str) -> bool| {
                    let mut found = false;
                    crate::names::each_statement(std::slice::from_ref(s), &mut |inner| {
                        for e in crate::names::expressions(inner) {
                            crate::names::each(e, &mut |part| match &part.kind {
                                K::Name(n) => found |= of(n),
                                K::Address(place) | K::Borrow { place, .. } => {
                                    found |= of(&place.root)
                                }
                                _ => {}
                            });
                        }
                    });
                    found
                };
                let last = rest
                    .iter()
                    .rposition(|s| mentions(s, &|n| n == name))
                    .map_or(0, |at| at + 1);
                !rest[..last]
                    .iter()
                    .any(|s| mentions(s, &|n| lender.contains(n)))
            })
        });
        if !clear {
            candidates[number].kill(FallbackReason::Aliased);
        }
    }

    // The parameters whose address is used for the length of the call and
    // no longer: the greatest set whose every use loads, stores, tests for
    // null or passes the address on to another of the set.
    for candidate in &mut candidates {
        candidate.leaks |= candidate.uses.iter().any(|u| {
            matches!(
                u,
                PointerUse::Escape | PointerUse::Assigned | PointerUse::Kept { .. }
            )
        });
    }
    loop {
        let mut changed = false;
        for number in 0..candidates.len() {
            if candidates[number].leaks {
                continue;
            }
            let leaks = candidates[number].uses.iter().any(|u| match u {
                PointerUse::Pass { callee, index, .. } => {
                    parameter(&parameters, callee, *index).is_none_or(|to| candidates[to].leaks)
                }
                _ => false,
            });
            if leaks {
                candidates[number].leaks = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // How many calls of each function taken to lend there are.
    let mut lent_calls: HashMap<&str, usize> = HashMap::new();
    let mut count_lent = |e: &Expression| {
        crate::names::each(e, &mut |part| {
            if let K::Call { function, .. } = &part.kind
                && let Some((name, _)) = lending.get_key_value(function)
            {
                *lent_calls.entry(name.as_str()).or_default() += 1;
            }
        });
    };
    for function in &program.functions {
        crate::names::each_statement(&function.body, &mut |statement| {
            crate::names::expressions(statement)
                .into_iter()
                .for_each(&mut count_lent);
        });
    }
    crate::names::each_statement(&program.body, &mut |statement| {
        crate::names::expressions(statement)
            .into_iter()
            .for_each(&mut count_lent);
    });
    // Where a function's callers are not known, two of its references may
    // be given one value, which only a look at how each is used can rule
    // out; what that finds wanting falls, and the rest is found again.
    let mut nullable_givers: HashSet<String>;
    loop {
        for candidate in &mut candidates {
            candidate.mutable = false;
            candidate.nullable = false;
        }
        // What is left standing when nothing more falls: the greatest set of
        // candidates whose every use is a reference's.
        loop {
            let mut changed = false;
            let giving = givers(program, &global, &candidates, &facts, &unseen, claims);
            // The variables of each function an address of which fell, as
            // each falls.
            let mut fell: HashMap<usize, HashSet<String>> = HashMap::new();
            for candidate in candidates.iter().filter(|c| !c.live()) {
                if let Some(root) = candidate.root() {
                    fell.entry(candidate.function)
                        .or_default()
                        .insert(root.to_string());
                }
            }
            for number in 0..candidates.len() {
                if !candidates[number].live() {
                    continue;
                }
                if let Some(reason) = refuted(
                    program,
                    &offsets,
                    &candidates,
                    &parameters,
                    &shared,
                    &fell,
                    &giving,
                    &dispatch,
                    &candidates[number],
                ) {
                    changed |= candidates[number].kill(reason);
                    if let Some(root) = candidates[number].root() {
                        fell.entry(candidates[number].function)
                            .or_default()
                            .insert(root.to_string());
                    }
                }
            }
            for call in &calls {
                let arity = arities.get(call.callee.as_str()).copied().unwrap_or(0);
                for index in 0..arity {
                    let Some(number) = parameter(&parameters, &call.callee, index) else {
                        continue;
                    };
                    let takes = candidates[number].takes;
                    let known = match call.sources.get(index) {
                        // A run is given what starts one, whole.
                        Some(ArgumentSource::Candidate { candidate, offset })
                            if candidates[number].several =>
                        {
                            let from = &candidates[*candidate];
                            let element = candidates[number].target;
                            from.live()
                                && *offset == 0
                                && if takes {
                                    // An owner of a run, moved in whole.
                                    from.owns() && from.several && from.target == element
                                } else {
                                    element.is_some_and(|element| from.starts_run(element))
                                }
                        }
                        Some(ArgumentSource::Kept { .. }) if candidates[number].several => false,
                        // Constant text is lent whole, to what reads a
                        // run of its elements.
                        Some(ArgumentSource::Constant { constant }) => {
                            candidates[number].several
                                && !takes
                                && candidates[number].target == Some(constants[*constant].element)
                        }
                        // What takes an owner is passed a whole one.
                        Some(ArgumentSource::Candidate { candidate, offset }) if takes => {
                            let from = &candidates[*candidate];
                            from.live()
                                && from.owns()
                                && !from.several
                                && *offset == 0
                                && from.target == candidates[number].target
                        }
                        Some(ArgumentSource::Candidate { candidate, offset }) => {
                            let from = &candidates[*candidate];
                            from.live()
                                && from.target.zip(candidates[number].target).is_some_and(
                                    |(have, want)| {
                                        resolve(program, &offsets, have, *offset, want).is_some()
                                            || *offset == 0
                                                && dispatch.converts(
                                                    &program.functions[from.function].name,
                                                    &call.callee,
                                                    index,
                                                    have,
                                                    want,
                                                )
                                    },
                                )
                        }
                        // What a field owns is lent, never given.
                        Some(ArgumentSource::Kept { target }) => {
                            !takes && candidates[number].target == Some(*target)
                        }
                        Some(ArgumentSource::Null) => true,
                        Some(ArgumentSource::Other) | None => false,
                    };
                    if !known {
                        changed |= candidates[number].kill(FallbackReason::CallerAddress);
                    }
                }
            }
            // A function lends where every call of it is bound to what
            // it lends, its parameter there is one value it is lent, and
            // that is the one reference it takes, which the borrow it
            // gives is then of (Rust's rule for a lifetime not written).
            for (lender, lends) in lending {
                let lent: Vec<usize> = (0..candidates.len())
                    .filter(|n| {
                        matches!(&candidates[*n].kind, CandidateKind::Lent { lender: of, .. } if of == lender)
                    })
                    .collect();
                let from = parameter(&parameters, lender, lends.index);
                let stands = !unseen.contains(lender.as_str())
                    && !claims.exported.contains(lender)
                    && from.is_some_and(|from| {
                        let c = &candidates[from];
                        c.live() && !c.takes && !c.several
                    })
                    && parameters.get(lender).is_some_and(|of| {
                        of.iter()
                            .all(|(at, n)| *at == lends.index || !candidates[*n].live())
                    })
                    && lent.len() == lent_calls.get(lender.as_str()).copied().unwrap_or(0)
                    && lent.iter().all(|n| candidates[*n].live());
                if !stands {
                    for number in lent {
                        changed |= candidates[number].kill(FallbackReason::Escapes);
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // The parameters their functions read or write through on every path,
        // before anything a caller could observe: the least set, grown from
        // the functions that do so themselves by those that first hand the
        // pointer to one that does.
        let returning = returning(program);
        let mut entered: Vec<bool> = vec![false; candidates.len()];
        loop {
            let mut changed = false;
            for number in 0..candidates.len() {
                let candidate = &candidates[number];
                if entered[number] || !matches!(candidate.kind, CandidateKind::Parameter { .. }) {
                    continue;
                }
                let function = candidate.function;
                let known = |callee: &str, index: usize| {
                    parameter(&parameters, callee, index).is_some_and(|to| entered[to])
                };
                let flow = Flow::block(
                    &program.functions[function].body,
                    &facts[function],
                    number,
                    &known,
                    &returning,
                );
                if flow == Flow::Derefs {
                    entered[number] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        // Whether each is written through, and whether each may be null: the
        // least that the uses require.
        for number in 0..candidates.len() {
            if !candidates[number].live() {
                continue;
            }
            let function = candidates[number].function;
            let candidate = &candidates[number];
            let mutable = candidate.uses.iter().any(|u| {
                matches!(
                    u,
                    PointerUse::Write { .. } | PointerUse::ElementWrite { .. }
                )
            });
            let tested = candidate
                .uses
                .iter()
                .any(|u| matches!(u, PointerUse::NullTest));
            let exported = claims.exported.contains(&program.functions[function].name);
            let parameter = matches!(candidate.kind, CandidateKind::Parameter { .. });
            let unproven = parameter && exported && !entered[number];
            // An owner writes what it owns, and what a call that allocates
            // gave it is there: a test of it for null finds it is not. One
            // that may hold nothing is found below, by what it is given.
            let owner = candidate.owns();
            candidates[number].mutable = mutable || owner;
            candidates[number].nullable = !owner && (tested || unproven);
        }
        for call in &calls {
            for (index, source) in call.sources.iter().enumerate() {
                if matches!(source, ArgumentSource::Null | ArgumentSource::Kept { .. })
                    && let Some(number) = parameter(&parameters, &call.callee, index)
                {
                    candidates[number].nullable = true;
                }
            }
        }
        let giving = givers(program, &global, &candidates, &facts, &unseen, claims);
        loop {
            let mut changed = false;
            // A function that gives an owner gives none where it returns
            // null, or an owner that may hold nothing; what a call of it
            // binds may hold nothing then.
            nullable_givers = null_givers(program, &candidates, &facts, &giving);
            for number in 0..candidates.len() {
                if !candidates[number].live() {
                    continue;
                }
                if let CandidateKind::Owner { giver: Some(giver) } = &candidates[number].kind
                    && nullable_givers.contains(giver)
                    && !candidates[number].nullable
                {
                    candidates[number].nullable = true;
                    changed = true;
                }
                // A borrow lent is written through only where its lender
                // is, and the two are one kind of borrow.
                if let CandidateKind::Lent { lender, index } = &candidates[number].kind
                    && let Some(from) = parameter(&parameters, lender, *index)
                {
                    let mutable = candidates[number].mutable || candidates[from].mutable;
                    if candidates[number].mutable != mutable || candidates[from].mutable != mutable
                    {
                        candidates[number].mutable = mutable;
                        candidates[from].mutable = mutable;
                        changed = true;
                    }
                }
                for pointer_use in candidates[number].uses.clone() {
                    // What a field owns is written only through what may
                    // write the record.
                    if let PointerUse::Lend { callee, index } = &pointer_use
                        && let Some(to) = parameter(&parameters, callee, *index)
                        && candidates[to].mutable
                        && !candidates[number].mutable
                    {
                        candidates[number].mutable = true;
                        changed = true;
                    }
                    let PointerUse::Pass {
                        callee,
                        index,
                        offset,
                        checked,
                    } = pointer_use
                    else {
                        continue;
                    };
                    let Some(to) = parameter(&parameters, &callee, index) else {
                        continue;
                    };
                    // What holds an owner that may hold nothing hands that
                    // on: moved, to a parameter that takes it, or lent, as
                    // a reference that may be null, where no test has
                    // found it there.
                    if candidates[number].owns() {
                        let hands_on = candidates[number].nullable
                            && offset == 0
                            && (candidates[to].takes || !checked);
                        if hands_on && !candidates[to].nullable {
                            candidates[to].nullable = true;
                            changed = true;
                        }
                        continue;
                    }
                    // A parameter, or a borrow lent, passed to one that
                    // writes through it is written through.
                    let parameter = matches!(
                        candidates[number].kind,
                        CandidateKind::Parameter { .. } | CandidateKind::Lent { .. }
                    );
                    if !parameter {
                        continue;
                    }
                    if candidates[to].mutable && !candidates[number].mutable {
                        candidates[number].mutable = true;
                        changed = true;
                    }
                    if candidates[number].nullable && offset == 0 && !checked {
                        if !candidates[to].nullable {
                            candidates[to].nullable = true;
                            changed = true;
                        }
                        // A reference that may be null is handed on as it is,
                        // so both sides hold it the same way.
                        if candidates[number].mutable && !candidates[to].mutable {
                            candidates[to].mutable = true;
                            changed = true;
                        }
                    }
                }
            }
            // A method written out and the functions it calls take the
            // same: what one of them writes through or finds null, each
            // is given as one that may be.
            for (name, written) in &dispatch.functions {
                let arity = arities.get(name.as_str()).copied().unwrap_or(0);
                for index in 1..arity {
                    let group: Vec<usize> = std::iter::once(name)
                        .chain(written.cases.iter().map(|(_, function)| function))
                        .filter_map(|function| parameter(&parameters, function, index))
                        .filter(|number| candidates[*number].live())
                        .collect();
                    let mutable = group.iter().any(|number| candidates[*number].mutable);
                    let nullable = group.iter().any(|number| candidates[*number].nullable);
                    for number in group {
                        if candidates[number].mutable != mutable
                            || candidates[number].nullable != nullable
                        {
                            candidates[number].mutable = mutable;
                            candidates[number].nullable = nullable;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // A caller that is not known may pass one value twice, or a value and
        // a part of it. Two references that only read may share it; one that
        // writes may not. Nor may a reference share it with what else the
        // call reaches by an address that caller may have pointed at it: a
        // parameter that stays an address, or what the call does not get
        // from its parameters (Reached).
        let mut fell = false;
        // What the calls reach is asked only of an exported function
        // with a reference left: where there is none, it is not found.
        let asked = parameters.iter().any(|(name, of)| {
            claims.exported.contains(name) && of.values().any(|n| candidates[*n].live())
        });
        let reached = if asked {
            Reached::of_functions(program, claims, &candidates, &parameters, &facts)
        } else {
            vec![]
        };
        let mut falling = vec![];
        for (name, of) in &parameters {
            if !claims.exported.contains(name) {
                continue;
            }
            let live: Vec<usize> = of
                .values()
                .copied()
                .filter(|number| candidates[*number].live())
                .collect();
            let beside: Vec<Reached> = of
                .values()
                .filter(|number| !candidates[**number].live())
                .map(|number| Reached::by(&candidates, &parameters, &candidates[*number]))
                .collect();
            for &one in &live {
                let (target, writes) = (candidates[one].target, candidates[one].mutable);
                let shares = live.iter().any(|&other| {
                    other != one
                        && (writes || candidates[other].mutable)
                        && target
                            .zip(candidates[other].target)
                            .is_some_and(|(a, b)| may_overlap(program, a, b))
                });
                let reaches = beside
                    .iter()
                    .chain([&reached[candidates[one].function]])
                    .any(|other| other.conflicts(program, target, writes));
                if shares || reaches {
                    falling.push(one);
                }
            }
        }
        for one in falling {
            fell |= candidates[one].kill(FallbackReason::CallersMayAlias);
        }
        // Constant text is not written: what writes through what it is
        // given is given none.
        for call in &calls {
            for (index, source) in call.sources.iter().enumerate() {
                if matches!(source, ArgumentSource::Constant { .. })
                    && let Some(number) = parameter(&parameters, &call.callee, index)
                    && candidates[number].live()
                    && candidates[number].mutable
                {
                    fell |= candidates[number].kill(FallbackReason::CallerAddress);
                }
            }
        }
        // A borrow lent is of one value that is there: from a lender that
        // may be given none, or tested for none, it is not one.
        for number in 0..candidates.len() {
            let CandidateKind::Lent { lender, index } = &candidates[number].kind else {
                continue;
            };
            let from = parameter(&parameters, lender, *index);
            if candidates[number].live()
                && (candidates[number].nullable || from.is_none_or(|f| candidates[f].nullable))
            {
                fell |= candidates[number].kill(FallbackReason::Escapes);
            }
        }
        // What is resized always holds a run: one that may hold nothing
        // would be given one by the call, which a resize does not do.
        for candidate in &mut candidates {
            if candidate.live()
                && candidate.nullable
                && candidate.uses.contains(&PointerUse::Resize)
            {
                fell |= candidate.kill(FallbackReason::Assigned);
            }
        }
        // A method written out is a method where what it is given is
        // one value that is there, and so is what each function it calls
        // for a record is given: a value of that record.
        for (name, written) in &dispatch.functions {
            let Some(receiver) = parameter(&parameters, name, 0) else {
                continue;
            };
            if !candidates[receiver].live() {
                continue;
            }
            let one = |c: &Candidate| c.live() && !c.nullable && !c.takes && !c.several;
            let holds = one(&candidates[receiver])
                && written.cases.iter().all(|(record, function)| {
                    parameter(&parameters, function, 0).is_some_and(|to| {
                        one(&candidates[to])
                            && candidates[to].target == Some(ValueType::Aggregate(*record))
                    })
                });
            if !holds {
                fell |= candidates[receiver].kill(FallbackReason::Escapes);
                continue;
            }
            // And each of its other parameters is to it what the same
            // parameter is to each function it calls: a reference of
            // one kind to all of them, or to none.
            let arity = arities.get(name.as_str()).copied().unwrap_or(0);
            for index in 1..arity {
                let group: Vec<Option<usize>> = std::iter::once(name)
                    .chain(written.cases.iter().map(|(_, function)| function))
                    .map(|function| {
                        parameter(&parameters, function, index)
                            .filter(|number| candidates[*number].live())
                    })
                    .collect();
                let kind = |number: usize| {
                    let c = &candidates[number];
                    (c.target, c.several, c.takes, c.mutable, c.nullable)
                };
                let same = group
                    .iter()
                    .all(|number| number.map(kind) == group[0].map(kind));
                if !same {
                    for number in group.into_iter().flatten() {
                        fell |= candidates[number].kill(FallbackReason::CallerAddress);
                    }
                }
            }
        }
        if !fell {
            break;
        }
    }

    let fallbacks = |candidates: &[Candidate], program: &Program| -> Vec<Fallback> {
        candidates
            .iter()
            .filter_map(|c| {
                Some(Fallback {
                    function: program.functions[c.function].name.clone(),
                    name: c.root().unwrap_or(&c.name).to_string(),
                    reason: c.dead?,
                })
            })
            .collect()
    };

    // The functions that change, kept as they were until the result checks.
    let mut touched: BTreeSet<usize> = candidates
        .iter()
        .filter(|c| c.live())
        .map(|c| c.function)
        .collect();
    for (index, function) in program.functions.iter().enumerate() {
        let passes_null = |callee: &str| {
            parameters
                .get(callee)
                .is_some_and(|of| of.values().any(|number| candidates[*number].live()))
        };
        crate::names::each_statement(&function.body, &mut |statement| {
            for expression in crate::names::expressions(statement) {
                crate::names::each(expression, &mut |part| {
                    if let K::Call { function, .. } = &part.kind
                        && passes_null(function)
                    {
                        touched.insert(index);
                    }
                });
            }
        });
    }

    // The functions that measure constant text, which is then a number.
    for (index, function) in program.functions.iter().enumerate() {
        crate::names::each_statement(&function.body, &mut |statement| {
            for expression in crate::names::expressions(statement) {
                crate::names::each(expression, &mut |part| {
                    if let K::Call { function, .. } = &part.kind
                        && matches!(
                            claims.roles.get(function),
                            Some(crate::MemoryRole::Measures { .. })
                        )
                    {
                        touched.insert(index);
                    }
                });
            }
        });
    }

    // The runs that end at their first zero: the greatest set of
    // parameters that only read 8-bit elements, are given nothing but
    // constant text with no zero inside it and one another, and pass
    // what they are given on to one another only.
    let mut terminated: Vec<bool> = candidates
        .iter()
        .map(|c| {
            c.live()
                && matches!(c.kind, CandidateKind::Parameter { .. })
                && c.several
                && !c.takes
                && !c.mutable
                && matches!(c.target, Some(ValueType::Fixed { bits: 8, .. }))
        })
        .collect();
    loop {
        let mut changed = false;
        for call in &calls {
            for (index, source) in call.sources.iter().enumerate() {
                let Some(number) = parameter(&parameters, &call.callee, index) else {
                    continue;
                };
                let ends = match source {
                    ArgumentSource::Constant { constant } => constants[*constant].terminated(),
                    ArgumentSource::Candidate { candidate, offset } => {
                        *offset == 0 && terminated[*candidate]
                    }
                    ArgumentSource::Null => true,
                    ArgumentSource::Kept { .. } | ArgumentSource::Other => false,
                };
                if terminated[number] && !ends {
                    terminated[number] = false;
                    changed = true;
                }
            }
        }
        for number in 0..candidates.len() {
            let passes_on = candidates[number].uses.iter().any(|u| match u {
                PointerUse::Pass { callee, index, .. } => {
                    parameter(&parameters, callee, *index).is_none_or(|to| !terminated[to])
                }
                _ => false,
            });
            if terminated[number] && passes_on {
                terminated[number] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // The text that is UTF-8: the greatest set of those parameters that
    // are asked to be, are given nothing but well-formed UTF-8 and one
    // another, and pass what they are given on to one another only.
    let asked: Vec<bool> = candidates
        .iter()
        .enumerate()
        .map(|(number, c)| {
            terminated[number]
                && claims.text.of(&program.functions[c.function].name, &c.name)
                    == crate::TextEncoding::Utf8
        })
        .collect();
    let mut utf8 = asked.clone();
    loop {
        let mut changed = false;
        for call in &calls {
            for (index, source) in call.sources.iter().enumerate() {
                let Some(number) = parameter(&parameters, &call.callee, index) else {
                    continue;
                };
                let text = match source {
                    ArgumentSource::Constant { constant } => {
                        std::str::from_utf8(&constants[*constant].bytes).is_ok()
                    }
                    ArgumentSource::Candidate { candidate, .. } => utf8[*candidate],
                    ArgumentSource::Null => true,
                    ArgumentSource::Kept { .. } | ArgumentSource::Other => false,
                };
                if utf8[number] && !text {
                    utf8[number] = false;
                    changed = true;
                }
            }
        }
        for number in 0..candidates.len() {
            let passes_on = candidates[number].uses.iter().any(|u| match u {
                PointerUse::Pass { callee, index, .. } => {
                    parameter(&parameters, callee, *index).is_none_or(|to| !utf8[to])
                }
                _ => false,
            });
            if utf8[number] && passes_on {
                utf8[number] = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let bytes: Vec<Fallback> = candidates
        .iter()
        .enumerate()
        .filter(|(number, _)| asked[*number] && !utf8[*number])
        .map(|(_, c)| Fallback {
            function: program.functions[c.function].name.clone(),
            name: c.name.clone(),
            reason: FallbackReason::Encoding,
        })
        .collect();

    let mut types: Vec<Option<ValueType>> = vec![None; candidates.len()];
    // The runs and accesses among the program's types, found by what
    // each is as the types grow.
    let mut made = Accesses::default();
    // What constant text is, given to each parameter that is given some.
    let mut texts: HashMap<(String, usize), ValueType> = HashMap::new();
    for (number, candidate) in candidates.iter().enumerate() {
        let hold = match candidate.kind {
            CandidateKind::Parameter { .. } if candidate.takes => Hold::Owned,
            CandidateKind::Parameter { .. } => Hold::Borrowed {
                mutable: candidate.mutable,
            },
            CandidateKind::Owner { .. } => Hold::Owned,
            CandidateKind::Lent { .. } => Hold::Borrowed {
                mutable: candidate.mutable,
            },
            CandidateKind::Local { .. } => continue,
        };
        let (true, Some(target)) = (candidate.live(), candidate.target) else {
            continue;
        };
        let target = if candidate.several {
            made.run(program, target, terminated[number], utf8[number])
        } else {
            target
        };
        types[number] = Some(made.access(program, target, hold, candidate.nullable));
        if let CandidateKind::Parameter { index } = candidate.kind
            && candidate.several
            && hold == (Hold::Borrowed { mutable: false })
        {
            texts.insert(
                (program.functions[candidate.function].name.clone(), index),
                made.access(program, target, hold, false),
            );
        }
    }
    // What each function that gives an owner returns.
    let given: HashMap<String, ValueType> =
        givers(program, &global, &candidates, &facts, &unseen, claims)
            .into_iter()
            .map(|(name, target)| {
                let nullable = nullable_givers.contains(&name);
                let target = if gives_run(&global, &candidates, &facts, &name) {
                    made.run(program, target, false, false)
                } else {
                    target
                };
                (name, made.access(program, target, Hold::Owned, nullable))
            })
            .collect();
    // What each function that lends returns: a borrow, of the kind its
    // parameter there is, of one value that is there.
    let mut given = given;
    for (lender, lends) in lending {
        let lent_live = candidates.iter().all(|c| {
            !matches!(&c.kind, CandidateKind::Lent { lender: of, .. } if of == lender) || c.live()
        });
        if let Some(from) = parameter(&parameters, lender, lends.index)
            && candidates[from].live()
            && lent_live
        {
            let hold = Hold::Borrowed {
                mutable: candidates[from].mutable,
            };
            given.insert(
                lender.clone(),
                made.access(program, lends.target, hold, false),
            );
        }
    }
    let parameter_types: HashMap<(String, usize), ValueType> = parameters
        .iter()
        .flat_map(|(name, of)| of.iter().map(move |(index, number)| (name, index, number)))
        .filter_map(|(name, index, number)| Some(((name.clone(), *index), types[*number]?)))
        .collect();
    // The methods written out that stand are the methods of their
    // interfaces, called by the names the functions had: the functions
    // are dropped, and each record of the interface implements it by
    // the functions theirs called.
    let standing: Vec<(&String, &Dispatched)> = dispatch
        .functions
        .iter()
        .filter(|(name, _)| {
            parameter(&parameters, name, 0).is_some_and(|receiver| candidates[receiver].live())
        })
        .collect();
    let methods: Vec<(&String, &Dispatched)> = standing
        .iter()
        .copied()
        .filter(|(_, written)| written.method_of_interface)
        .collect();
    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    // Where each function is among the program's, the first of a name:
    // none is added or taken out until the dropped are.
    let mut position: HashMap<String, usize> = HashMap::new();
    for (index, f) in program.functions.iter().enumerate() {
        position.entry(f.name.clone()).or_insert(index);
    }
    for (name, written) in &methods {
        let Some(&index) = position.get(name.as_str()) else {
            continue;
        };
        dropped.insert(index);
        let function = &program.functions[index];
        let method = crate::InterfaceMethod {
            name: written.method.clone(),
            function: function.name.clone(),
            parameters: function
                .parameters
                .iter()
                .enumerate()
                .map(|(at, parameter)| crate::Parameter {
                    value_type: parameter_types
                        .get(&(function.name.clone(), at))
                        .copied()
                        .unwrap_or(parameter.value_type),
                    ..parameter.clone()
                })
                .collect(),
            return_type: function.return_type,
        };
        if let Some(TypeDefinition::Interface { methods, .. }) =
            program.types.get_mut(written.of.0 as usize)
        {
            methods.push(method);
        }
    }
    // One written out for a single record calls that record's function,
    // whatever it is given: so does each call of it, where the two take
    // the same.
    let mut direct: HashMap<String, String> = HashMap::new();
    for (name, written) in &standing {
        let [(_, to)] = written.cases.as_slice() else {
            continue;
        };
        if written.method_of_interface {
            continue;
        }
        let (Some(&index), Some(&callee)) =
            (position.get(name.as_str()), position.get(to.as_str()))
        else {
            continue;
        };
        let function = &program.functions[index];
        let callee = &program.functions[callee];
        let same = (0..function.parameters.len()).all(|at| {
            parameter_types.get(&(function.name.clone(), at))
                == parameter_types.get(&(callee.name.clone(), at))
        });
        if same {
            dropped.insert(index);
            direct.insert((*name).clone(), to.clone());
        }
    }
    // The interfaces stated that no method stands of.
    let mut bare: BTreeSet<TypeId> = BTreeSet::new();
    // The records that implement each interface already, and the
    // methods that stand of each, each with the function it calls for
    // each record: read once for all the records.
    let mut implemented: HashSet<(TypeId, TypeId)> = program
        .implementations
        .iter()
        .map(|i| (i.interface, i.of))
        .collect();
    let mut cases: HashMap<TypeId, Vec<HashMap<TypeId, &String>>> = HashMap::new();
    for (_, written) in &methods {
        cases.entry(written.of).or_default().push(
            written
                .cases
                .iter()
                .rev()
                .map(|(of, function)| (*of, function))
                .collect(),
        );
    }
    for (record, tagged) in &claims.tagged {
        let stated = matches!(
            program.definition(tagged.interface),
            Some(TypeDefinition::Interface { .. })
        ) && matches!(
            program.definition(*record),
            Some(TypeDefinition::Record { .. })
        );
        if !stated || implemented.contains(&(tagged.interface, *record)) {
            continue;
        }
        let functions: Option<Vec<String>> = cases
            .get(&tagged.interface)
            .into_iter()
            .flatten()
            .map(|of| of.get(record).map(|function| (*function).clone()))
            .collect();
        // A record with no function for a method implements nothing;
        // every method that stands has one for each. Where no method
        // stands there is nothing to implement, unless a value is lent
        // as the interface all the same, which is seen below.
        if let Some(functions) = functions {
            if functions.is_empty() {
                bare.insert(tagged.interface);
            } else {
                implemented.insert((tagged.interface, *record));
                program.implementations.push(crate::Implementation {
                    interface: tagged.interface,
                    of: *record,
                    functions,
                });
            }
        }
    }
    for index in &touched {
        if dropped.contains(index) {
            continue;
        }
        let mut function = std::mem::replace(
            &mut program.functions[*index],
            crate::Function {
                name: String::new(),
                parameters: vec![],
                return_type: ValueType::Unit,
                body: vec![],
                span: Span::EMPTY,
            },
        );
        let rewriter = Rewriter {
            program,
            offsets: &offsets,
            dispatch: &dispatch,
            candidates: &candidates,
            facts: &facts[*index],
            types: &types,
            parameters: &parameter_types,
            roles: &claims.roles,
            returns: given.get(&function.name).copied(),
            owning,
            constants: &constants,
            texts: &texts,
        };
        function.body = rewriter.block(std::mem::take(&mut function.body));
        if let Some(ty) = given.get(&function.name) {
            function.return_type = *ty;
        }
        for (at, parameter) in function.parameters.iter_mut().enumerate() {
            if let Some(ty) = parameter_types.get(&(function.name.clone(), at)) {
                parameter.value_type = *ty;
            }
        }
        program.functions[*index] = function;
    }
    // A record lent as an interface implements it, though no method
    // stands of the interface: a function may take a reference to the
    // interface and call nothing on it. Its records then implement it
    // with no functions.
    if !bare.is_empty() {
        let mut lent: BTreeSet<TypeId> = BTreeSet::new();
        let mut note = |e: &Expression| {
            crate::names::each(e, &mut |part| {
                if let K::Borrow {
                    value_type: ValueType::Reference(id),
                    ..
                } = &part.kind
                    && let Some(TypeDefinition::Access {
                        target: ValueType::Aggregate(interface),
                        ..
                    }) = program.definition(*id)
                    && bare.contains(interface)
                {
                    lent.insert(*interface);
                }
            });
        };
        for global in &program.globals {
            note(&global.value);
        }
        let bodies = program
            .functions
            .iter()
            .map(|f| &f.body)
            .chain([&program.body]);
        for body in bodies {
            crate::names::each_statement(body, &mut |statement| {
                crate::names::expressions(statement)
                    .into_iter()
                    .for_each(&mut note);
            });
        }
        for (record, tagged) in &claims.tagged {
            if lent.contains(&tagged.interface)
                && matches!(
                    program.definition(*record),
                    Some(TypeDefinition::Record { .. })
                )
                && implemented.insert((tagged.interface, *record))
            {
                program.implementations.push(crate::Implementation {
                    interface: tagged.interface,
                    of: *record,
                    functions: vec![],
                });
            }
        }
    }
    if !direct.is_empty() {
        fn renamed(e: &mut Expression, direct: &HashMap<String, String>) {
            if let K::Call { function, .. } = &mut e.kind
                && let Some(to) = direct.get(function)
            {
                *function = to.clone();
            }
            for child in children_mut(e) {
                renamed(child, direct);
            }
        }
        fn block(body: &mut [crate::Statement], direct: &HashMap<String, String>) {
            for statement in body {
                for expression in crate::names::expressions_mut(statement) {
                    renamed(expression, direct);
                }
                for inner in crate::names::bodies_mut(statement) {
                    block(inner, direct);
                }
            }
        }
        for (index, function) in program.functions.iter_mut().enumerate() {
            if !dropped.contains(&index) {
                block(&mut function.body, &direct);
            }
        }
    }
    // Constant text nothing names any more is written where it is used.
    let mut named: HashSet<String> = HashSet::new();
    let mut note = |e: &Expression| {
        crate::names::each(e, &mut |part| match &part.kind {
            K::Name(name) => {
                named.insert(name.clone());
            }
            K::Address(place)
            | K::Borrow { place, .. }
            | K::Measure { place, .. }
            | K::Move { place } => {
                named.insert(place.root.clone());
            }
            _ => {}
        });
    };
    for global in &program.globals {
        note(&global.value);
    }
    let bodies = program
        .functions
        .iter()
        .map(|f| &f.body)
        .chain([&program.body]);
    for body in bodies {
        crate::names::each_statement(body, &mut |statement| {
            crate::names::expressions(statement)
                .into_iter()
                .for_each(&mut note);
        });
    }
    program
        .globals
        .retain(|g| named.contains(&g.name) || !constants.iter().any(|c| c.name == g.name));
    let mut fallbacks = fallbacks(&candidates, program);
    fallbacks.extend(bytes);
    // What only the functions dropped called is declared for nothing now.
    let calls = |bodies: &mut dyn Iterator<Item = &Vec<crate::Statement>>| {
        let mut calls: BTreeSet<String> = BTreeSet::new();
        for body in bodies {
            crate::names::each_statement(body, &mut |statement| {
                for expression in crate::names::expressions(statement) {
                    crate::names::each(expression, &mut |part| match &part.kind {
                        K::Call { function: name, .. } | K::FunctionAddress { name } => {
                            calls.insert(name.clone());
                        }
                        _ => {}
                    });
                }
            });
        }
        calls
    };
    let gone = calls(
        &mut program
            .functions
            .iter()
            .enumerate()
            .filter(|(index, _)| dropped.contains(index))
            .map(|(_, f)| &f.body),
    );
    let mut index = 0;
    program.functions.retain(|_| {
        index += 1;
        !dropped.contains(&(index - 1))
    });
    if program.declarations.iter().any(|d| gone.contains(&d.name)) {
        let mut kept = calls(
            &mut program
                .functions
                .iter()
                .map(|f| &f.body)
                .chain([&program.body]),
        );
        for global in &program.globals {
            crate::names::each(&global.value, &mut |part| {
                if let K::FunctionAddress { name } = &part.kind {
                    kept.insert(name.clone());
                }
            });
        }
        program
            .declarations
            .retain(|d| !gone.contains(&d.name) || kept.contains(&d.name));
    }
    fallbacks
}

thread_local! {
    /// How many times, on this thread, a program's references have been
    /// made and checked.
    static INFERRED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// See [`Program::inferences`].
pub(crate) fn inferences() -> usize {
    INFERRED.with(std::cell::Cell::get)
}

/// See [`Program::infer_references`].
pub(crate) fn infer(program: &mut Program, claims: &Claims) -> Vec<Fallback> {
    unused_returns::drop_unused_returns(program, claims);
    let fallbacks = inferred(program, claims, true);
    // Each report names what it is of, but the one that says nothing is
    // changed.
    debug_assert!(
        fallbacks
            .iter()
            .all(|f| f.reason == FallbackReason::Unchecked || !f.name.is_empty()),
        "a report with no name: {fallbacks:?}"
    );
    fallbacks
}

/// What [`infer`] gives, where a program with interfaces stated that
/// does not check is inferred again without the interfaces its faults
/// are found in only while `attributing`: once in all.
fn inferred(program: &mut Program, claims: &Claims, attributing: bool) -> Vec<Fallback> {
    // The fields that may own what they hold, as far as their records go;
    // each try takes those left to own, and drops the ones the program's
    // uses then refute.
    let (mut parts, mut refuted) = fields::candidates(program, claims);
    // The fields among them whose uses show they hold several values:
    // each owns a run, which is never null.
    let mut runs: BTreeSet<slots::Part> = BTreeSet::new();
    // The functions that return a part of what a field reached through a
    // parameter owns, taken to lend it.
    let mut lending = Lendings::new();
    // Each method written out for one record, with the function it
    // calls: a call of the one may become a call of the other.
    let direct: Vec<(String, String)> = Dispatch::read(program, claims)
        .functions
        .iter()
        .filter(|(_, written)| !written.method_of_interface)
        .filter_map(|(name, written)| Some((name.clone(), written.cases.first()?.1.clone())))
        .collect();
    loop {
        INFERRED.with(|count| count.set(count.get() + 1));
        let mut tried = program.clone();
        let mut made = Accesses::default();
        let owning: Owning = parts
            .iter()
            .filter_map(|part| {
                let target = *claims.fields.get(&part.0)?.get(&part.1)?;
                if runs.contains(part) {
                    let run = made.run(&mut tried, target, false, false);
                    return Some((
                        part.clone(),
                        made.access(&mut tried, run, Hold::Owned, false),
                    ));
                }
                Some((
                    part.clone(),
                    made.access(&mut tried, target, Hold::Owned, true),
                ))
            })
            .collect();
        let mut fallbacks = infer_with(&mut tried, claims, &owning, &lending);
        let mut several = BTreeSet::new();
        let mut lends = Lendings::new();
        let fell = fields::rewrite(
            &mut tried,
            claims,
            &owning,
            &lending,
            &mut several,
            &mut lends,
        );
        // Tried again with the fields that hold several values owning
        // runs.
        several.retain(|part| parts.contains(part));
        if !several.is_empty() {
            runs.extend(several);
            continue;
        }
        // Tried again with the functions that return what such a field
        // owns lending it, each once.
        lends.retain(|name, _| !lending.contains_key(name));
        if !lends.is_empty() {
            lending.extend(lends);
            continue;
        }
        if !fell.is_empty() {
            // What a function lent from a field that falls it lends no
            // more: what is lent is found again.
            lending.clear();
            for (part, reason) in fell {
                parts.remove(&part);
                refuted.push((part, reason));
            }
            continue;
        }
        // What checks.
        if let Some(faults) = crate::checker::faults(&tried) {
            if !owning.is_empty() {
                // Tried again with no field an owner, and so nothing
                // lent from one.
                lending.clear();
                for part in std::mem::take(&mut parts) {
                    refuted.push((part, FallbackReason::OwnerUnchecked));
                }
                continue;
            }
            let faulted = if attributing {
                faulted(&tried, &faults)
            } else {
                None
            };
            return unchecked(program, claims, faulted);
        }
        // A reference to an interface finds a value's record by what
        // the value was borrowed as, and a method written out by the
        // number the value holds: where a record is not held to its
        // number, or a value lent is not shown to hold it, the methods
        // of that record's interface stay written out, and the rest is
        // inferred as if nothing were stated of them.
        let made = Dispatch::made(&tried, claims, &direct);
        let unheld = Dispatch::unheld(&tried, &made.records);
        let declined = Numbered::shown(&tried, claims, made, &direct, unheld);
        if !declined.is_empty() {
            return without(program, claims, declined, attributing);
        }
        fallbacks.extend(refuted.into_iter().map(|((record, field), reason)| {
            let record = match program.definition(record) {
                Some(TypeDefinition::Record { name, .. }) => name.clone(),
                _ => String::new(),
            };
            Fallback {
                function: record,
                name: field,
                reason,
            }
        }));
        *program = tried;
        return fallbacks;
    }
}

/// What [`infer`] gives where `program` with its references in place did
/// not check. With interfaces stated, those the faults are found in,
/// where they are `faulted`, are left written out and the rest is
/// inferred without them; where that does not check, or the faults are
/// not found in interfaces alone, every interface is left so. Each
/// interface left is reported by its name
/// ([`FallbackReason::InterfaceUnchecked`]). Where the program does not
/// check without any, or none is stated, nothing is changed and the one
/// report names nothing.
fn unchecked(
    program: &mut Program,
    claims: &Claims,
    faulted: Option<BTreeSet<TypeId>>,
) -> Vec<Fallback> {
    let whole = Fallback {
        function: String::new(),
        name: String::new(),
        reason: FallbackReason::Unchecked,
    };
    if claims.dispatchers.is_empty() && claims.tagged.is_empty() {
        return vec![whole];
    }
    let interfaces: BTreeSet<TypeId> = claims
        .tagged
        .values()
        .map(|stated| stated.interface)
        .chain(claims.dispatchers.values().map(|stated| stated.of))
        .collect();
    let reported = |program: &Program, fallbacks: &mut Vec<Fallback>, left: &BTreeSet<TypeId>| {
        for interface in left {
            if let Some(TypeDefinition::Interface { name, .. }) = program.definition(*interface) {
                fallbacks.push(Fallback {
                    function: String::new(),
                    name: name.clone(),
                    reason: FallbackReason::InterfaceUnchecked,
                });
            }
        }
    };
    if let Some(faulted) = faulted {
        let left = leaving(claims, &faulted);
        let stated = |claims: &Claims| claims.tagged.len() + claims.dispatchers.len();
        if 0 < stated(&left) && stated(&left) < stated(claims) {
            let mut again = program.clone();
            let mut fallbacks = inferred(&mut again, &left, false);
            // Where the rest does not check either, it was inferred
            // with nothing stated, and that did not check.
            if fallbacks.contains(&whole) {
                return fallbacks;
            }
            *program = again;
            reported(program, &mut fallbacks, &faulted);
            return fallbacks;
        }
    }
    let mut plain = claims.clone();
    plain.dispatchers.clear();
    plain.tagged.clear();
    let mut fallbacks = inferred(program, &plain, false);
    if fallbacks.contains(&whole) {
        return fallbacks;
    }
    reported(program, &mut fallbacks, &interfaces);
    fallbacks
}

/// The interfaces the faults `faults` of `tried` are found in: an
/// interface whose definition, or the definition of a reference to it,
/// fails, one an implementation of which fails, and those a function
/// that fails, or the top-level body, takes, gives, binds, lends or
/// calls a method of, or is a method of. None where a fault is found in
/// what no interface is.
fn faulted(tried: &Program, faults: &BTreeSet<CheckedIn>) -> Option<BTreeSet<TypeId>> {
    let interface = |ty: ValueType| {
        let ty = match ty {
            ValueType::Reference(id) => match tried.definition(id) {
                Some(TypeDefinition::Access { target, .. }) => *target,
                _ => return None,
            },
            ty => ty,
        };
        match ty {
            ValueType::Aggregate(id)
                if matches!(tried.definition(id), Some(TypeDefinition::Interface { .. })) =>
            {
                Some(id)
            }
            _ => None,
        }
    };
    // The interface each function is a method of, called or
    // implementing.
    let mut methods: HashMap<&str, TypeId> = HashMap::new();
    for (at, definition) in tried.types.iter().enumerate() {
        if let TypeDefinition::Interface { methods: of, .. } = definition {
            for method in of {
                methods.insert(&method.function, TypeId(at as u32));
            }
        }
    }
    for implementation in &tried.implementations {
        for function in &implementation.functions {
            methods.insert(function, implementation.interface);
        }
    }
    let used = |name: &str, parameters: &[crate::Parameter], returns: ValueType, body| {
        let mut of: BTreeSet<TypeId> = BTreeSet::new();
        of.extend(methods.get(name));
        of.extend(parameters.iter().filter_map(|p| interface(p.value_type)));
        of.extend(interface(returns));
        crate::names::each_statement(body, &mut |statement| {
            if let crate::Statement::Let {
                value_type: Some(ty),
                ..
            } = statement
            {
                of.extend(interface(*ty));
            }
            for expression in crate::names::expressions(statement) {
                crate::names::each(expression, &mut |part| match &part.kind {
                    K::Borrow { value_type, .. } => of.extend(interface(*value_type)),
                    K::Call { function, .. } => of.extend(methods.get(function.as_str())),
                    _ => {}
                });
            }
        });
        of
    };
    let mut found: BTreeSet<TypeId> = BTreeSet::new();
    for fault in faults {
        let of = match *fault {
            CheckedIn::Type(id) => interface(ValueType::Aggregate(id))
                .or_else(|| interface(ValueType::Reference(id)))
                .into_iter()
                .collect(),
            CheckedIn::Implementation(of) => BTreeSet::from([of]),
            CheckedIn::Function(at) => {
                let f = &tried.functions[at];
                used(&f.name, &f.parameters, f.return_type, &f.body)
            }
            CheckedIn::Body => used("", &[], ValueType::Unit, &tried.body),
            CheckedIn::Elsewhere => BTreeSet::new(),
        };
        if of.is_empty() {
            return None;
        }
        found.extend(of);
    }
    Some(found)
}

/// `claims` with nothing stated of the interfaces `interfaces`, of the
/// records that implement them, or of the methods written out for
/// either.
fn leaving(claims: &Claims, interfaces: &BTreeSet<TypeId>) -> Claims {
    let mut left = claims.clone();
    left.tagged
        .retain(|_, stated| !interfaces.contains(&stated.interface));
    left.dispatchers.retain(|_, stated| {
        !interfaces.contains(&stated.of)
            && claims
                .tagged
                .get(&stated.of)
                .is_none_or(|record| !interfaces.contains(&record.interface))
    });
    left
}

/// What [`infer`] gives where interfaces are not made for the values
/// `declined`: `program` inferred with nothing stated of the interfaces
/// those name, their records and the methods written out for them, and
/// each value reported with its reason. Where they name no interface
/// that anything is stated of, none is made.
fn without(
    program: &mut Program,
    claims: &Claims,
    declined: Vec<Declined>,
    attributing: bool,
) -> Vec<Fallback> {
    let declined = Declined::merged(declined);
    let interfaces: BTreeSet<TypeId> = declined
        .iter()
        .flat_map(|one| one.interfaces.iter().copied())
        .collect();
    let mut left = leaving(claims, &interfaces);
    if left.tagged.len() == claims.tagged.len()
        && left.dispatchers.len() == claims.dispatchers.len()
    {
        left.tagged.clear();
        left.dispatchers.clear();
    }
    let mut fallbacks = inferred(program, &left, attributing);
    fallbacks.extend(declined.into_iter().map(|one| one.fallback));
    fallbacks
}

/// The functions that return whenever they are called: those with no
/// loop and no jump that call only such functions. A function that calls
/// itself, directly or not, is not known to be one.
fn returning(program: &Program) -> HashSet<String> {
    let mut found: HashSet<String> = HashSet::new();
    loop {
        let before = found.len();
        for function in &program.functions {
            if found.contains(&function.name) {
                continue;
            }
            let mut returns = true;
            crate::names::each_statement(&function.body, &mut |statement| {
                returns &= matches!(
                    statement,
                    crate::Statement::Let { .. }
                        | crate::Statement::Assign { .. }
                        | crate::Statement::Set { .. }
                        | crate::Statement::Store { .. }
                        | crate::Statement::Evaluate { .. }
                        | crate::Statement::If { .. }
                        | crate::Statement::Return { .. }
                );
                for expression in crate::names::expressions(statement) {
                    crate::names::each(expression, &mut |part| match &part.kind {
                        K::Call { function, .. } => returns &= found.contains(function),
                        K::CallAddress { .. } | K::Invoke { .. } => returns = false,
                        _ => {}
                    });
                }
            });
            if returns {
                found.insert(function.name.clone());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// The candidate each pointer parameter is, by function name and index.
type Parameters = HashMap<String, HashMap<usize, usize>>;

fn parameter(parameters: &Parameters, function: &str, index: usize) -> Option<usize> {
    parameters.get(function)?.get(&index).copied()
}

/// The names in its function that stand for what a candidate reaches: its
/// own, those of pointers a constant number of bytes on from it, and, for
/// the address of a variable, the variable's and every other pointer's to it.
fn names_of(candidates: &[Candidate], facts: &[FunctionFacts], number: usize) -> BTreeSet<String> {
    let candidate = &candidates[number];
    let mut family = vec![number];
    let mut names = BTreeSet::new();
    if let Some(root) = candidate.root() {
        names.insert(root.to_string());
        family = (0..candidates.len())
            .filter(|n| {
                candidates[*n].function == candidate.function && candidates[*n].root() == Some(root)
            })
            .collect();
    }
    for (name, (origin, _)) in &facts[candidate.function].origins {
        if family.contains(origin) {
            names.insert(name.clone());
        }
    }
    for (name, (origin, _, _)) in &facts[candidate.function].walked {
        if family.contains(origin) {
            names.insert(name.clone());
        }
    }
    names
}

/// The functions that give an owner, with what it owns: those that return
/// an address, whose every `Return` names an owner of theirs that stands,
/// all of one target, or is of null where another names one, and whose
/// every call, all of them seen, binds an owner that stands. A function
/// that callers outside the program may call gives none: what such a
/// caller does with the address is not known.
fn givers(
    program: &Program,
    global: &GlobalNames,
    candidates: &[Candidate],
    facts: &[FunctionFacts],
    unseen: &HashSet<&str>,
    claims: &Claims,
) -> HashMap<String, ValueType> {
    let mut giving = HashMap::new();
    // How many times each function is called, and the owners each binds
    // what a call of it gives to, each found in one reading.
    let mut calls: HashMap<&str, usize> = HashMap::new();
    for of in facts {
        for (called, count) in &of.called {
            *calls.entry(called.as_str()).or_default() += count;
        }
    }
    let mut bound: HashMap<&str, Vec<&Candidate>> = HashMap::new();
    for candidate in candidates {
        if let CandidateKind::Owner { giver: Some(giver) } = &candidate.kind {
            bound.entry(giver.as_str()).or_default().push(candidate);
        }
    }
    for (index, function) in program.functions.iter().enumerate() {
        if function.return_type != ValueType::Pointer
            || unseen.contains(function.name.as_str())
            || claims.exported.contains(&function.name)
            || facts[index].returns.is_empty()
        {
            continue;
        }
        let returned: Option<Vec<ValueType>> = facts[index]
            .returns
            .iter()
            .filter(|source| **source != ReturnSource::Null)
            .map(|source| {
                let ReturnSource::Owner(owner) = source else {
                    return None;
                };
                let owner = &candidates[*owner];
                owner.target.filter(|_| owner.live())
            })
            .collect();
        let Some(target) = returned.and_then(|targets| {
            let first = *targets.first()?;
            targets.iter().all(|t| *t == first).then_some(first)
        }) else {
            continue;
        };
        // One value or a run of them: the same from every `Return`.
        let several = gives_run(global, candidates, facts, &function.name);
        let agreed = facts[index].returns.iter().all(|source| match source {
            ReturnSource::Owner(owner) => candidates[*owner].several == several,
            _ => true,
        });
        if !agreed {
            continue;
        }
        let calls = calls.get(function.name.as_str()).copied().unwrap_or(0);
        let bound = bound
            .get(function.name.as_str())
            .map_or(&[][..], Vec::as_slice);
        if bound.len() == calls
            && bound
                .iter()
                .all(|c| c.live() && c.target == Some(target) && c.several == several)
        {
            giving.insert(function.name.clone(), target);
        }
    }
    giving
}

/// Whether the function `name`, found by its place among the program's
/// in the names read once (`global`), returns an owner of a run: one of
/// its `Return`s names an owner of its own that holds one.
fn gives_run(
    global: &GlobalNames,
    candidates: &[Candidate],
    facts: &[FunctionFacts],
    name: &str,
) -> bool {
    global.function(name).is_some_and(|index| {
        facts[index].returns.iter().any(
            |source| matches!(source, ReturnSource::Owner(owner) if candidates[*owner].several),
        )
    })
}

/// Those of the functions that give an owner (`giving`) which may give
/// none: one of their `Return`s is of null, or of an owner that may hold
/// nothing.
fn null_givers(
    program: &Program,
    candidates: &[Candidate],
    facts: &[FunctionFacts],
    giving: &HashMap<String, ValueType>,
) -> HashSet<String> {
    program
        .functions
        .iter()
        .enumerate()
        .filter(|(index, function)| {
            giving.contains_key(&function.name)
                && facts[*index].returns.iter().any(|source| match source {
                    ReturnSource::Null => true,
                    ReturnSource::Owner(owner) => candidates[*owner].nullable,
                    ReturnSource::Other => false,
                })
        })
        .map(|(_, function)| function.name.clone())
        .collect()
}

/// The argument at `index` of the call `name` is bound to, wherever in
/// `body` that is.
fn lent_argument<'a>(
    body: &'a [crate::Statement],
    name: &str,
    index: usize,
) -> Option<&'a Expression> {
    let mut found = None;
    crate::names::each_statement(body, &mut |statement| {
        if let crate::Statement::Let {
            name: bound, value, ..
        } = statement
            && bound == name
            && let K::Call { arguments, .. } = &value.kind
        {
            found = arguments.get(index);
        }
    });
    found
}

/// The statements that follow the binding of `name` in its block, wherever
/// in `body` that block is.
fn following<'a>(body: &'a [crate::Statement], name: &str) -> Option<&'a [crate::Statement]> {
    for (at, statement) in body.iter().enumerate() {
        if matches!(statement, crate::Statement::Let { name: bound, .. } if bound == name) {
            return Some(&body[at + 1..]);
        }
        for inner in crate::names::bodies(statement) {
            if let Some(rest) = following(inner, name) {
                return Some(rest);
            }
        }
    }
    None
}

/// The evidence against `candidate` being a reference, when there is some.
#[allow(clippy::too_many_arguments)]
fn refuted(
    program: &Program,
    offsets: &Offsets,
    candidates: &[Candidate],
    parameters: &Parameters,
    shared: &[BTreeSet<String>],
    fell: &HashMap<usize, HashSet<String>>,
    giving: &HashMap<String, ValueType>,
    dispatch: &Dispatch,
    candidate: &Candidate,
) -> Option<FallbackReason> {
    let claims = dispatch.claims;
    let target = candidate.target?;
    let within = &program.functions[candidate.function].name;
    if let CandidateKind::Owner { giver: Some(giver) } = &candidate.kind
        && giving.get(giver) != Some(&target)
    {
        return Some(FallbackReason::Giver);
    }
    let local = candidate.root();
    if let Some(root) = local {
        if shared[candidate.function].contains(root) {
            return Some(FallbackReason::SharedVariable);
        }
        // Another address of the variable fell.
        if fell
            .get(&candidate.function)
            .is_some_and(|roots| roots.contains(root))
        {
            return Some(FallbackReason::SharedVariable);
        }
    }
    // What it reaches the elements of, when it reaches a run: its target
    // for a parameter, and for the address of an array the elements.
    let parameter_of_run =
        candidate.several && !matches!(candidate.kind, CandidateKind::Local { .. });
    let element = match (&candidate.kind, &candidate.spans) {
        (CandidateKind::Local { .. }, Some((_, element))) => Some(*element),
        (CandidateKind::Local { .. }, None) => None,
        _ if candidate.several => Some(target),
        _ => None,
    };
    let size = offsets.size(program, target).unwrap_or(0);
    for pointer_use in &candidate.uses {
        match pointer_use {
            // Of a run, a constant number of bytes on is in the element
            // that many sizes on.
            PointerUse::Read { offset, value_type } if parameter_of_run => {
                if size == 0
                    || resolve(program, offsets, target, *offset % size, *value_type).is_none()
                {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            PointerUse::Write { offset, value_type } if parameter_of_run => {
                let found = value_type
                    .filter(|_| size > 0)
                    .and_then(|ty| resolve(program, offsets, target, *offset % size, ty));
                if found.is_none() {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            // A method written out reads which record it was given.
            PointerUse::Read { offset, value_type }
                if dispatch.reads_tag(within, target, *offset, *value_type) => {}
            PointerUse::Read { offset, value_type } => {
                if resolve(program, offsets, target, *offset, *value_type).is_none() {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            PointerUse::Write { offset, value_type } => {
                let found =
                    value_type.and_then(|ty| resolve(program, offsets, target, *offset, ty));
                if found.is_none() {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            PointerUse::ElementRead {
                scale,
                offset,
                value_type,
            } => {
                let found = element.and_then(|of| {
                    element_part(program, offsets, of, *scale, *offset, *value_type)
                });
                if found.is_none() {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            PointerUse::ElementWrite {
                scale,
                offset,
                value_type,
            } => {
                let found = element.zip(*value_type).and_then(|(of, value_type)| {
                    element_part(program, offsets, of, *scale, *offset, value_type)
                });
                if found.is_none() {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            PointerUse::Walked { scale, offset } => {
                let size = element.and_then(|of| offsets.size(program, of));
                if size != Some(*scale) || *offset >= *scale {
                    return Some(FallbackReason::OutsideTarget);
                }
            }
            // A run is passed on whole, to what takes a run.
            PointerUse::Pass {
                callee,
                index,
                offset,
                ..
            } if parameter_of_run => {
                // Lent, or moved by what owns it into what takes it.
                let whole = parameter(parameters, callee, *index).is_some_and(|to| {
                    let to = &candidates[to];
                    to.live()
                        && to.several
                        && to.target == Some(target)
                        && (!to.takes || candidate.owns())
                });
                if !whole || *offset != 0 {
                    return Some(FallbackReason::Escapes);
                }
            }
            PointerUse::Pass {
                callee,
                index,
                offset,
                ..
            } => {
                let Some(to) = parameter(parameters, callee, *index) else {
                    return Some(FallbackReason::Escapes);
                };
                // What takes a run is given what starts one.
                if candidates[to].several && candidates[to].live() && !candidates[to].takes {
                    let starts = *offset == 0
                        && candidates[to]
                            .target
                            .is_some_and(|element| candidate.starts_run(element));
                    let lent = local.is_some() && !candidates[to].leaks;
                    if starts || lent {
                        continue;
                    }
                    return Some(FallbackReason::Escapes);
                }
                // A parameter that takes an owner is passed a whole one,
                // by what holds it.
                if candidates[to].takes {
                    let whole = candidates[to].live()
                        && !candidates[to].several
                        && candidate.owns()
                        && *offset == 0
                        && candidates[to].target == Some(target);
                    if whole {
                        continue;
                    }
                    return Some(FallbackReason::Escapes);
                }
                let part = candidates[to]
                    .target
                    .filter(|_| candidates[to].live())
                    .filter(|ty| {
                        resolve(program, offsets, target, *offset, *ty).is_some()
                            || *offset == 0
                                && dispatch.converts(within, callee, *index, target, *ty)
                    });
                // The address of a variable may be lent, as an address, to
                // a parameter that does not keep it.
                let lent = local.is_some() && !candidates[to].leaks;
                if part.is_none() && !lent {
                    return Some(FallbackReason::Escapes);
                }
            }
            // Moved into a field that owns the same.
            PointerUse::Kept {
                record,
                field,
                through,
            } if candidate.owns()
                && !candidate.several
                && through.is_none_or(|through| candidates[through].live())
                && claims
                    .fields
                    .get(record)
                    .and_then(|of| of.get(field))
                    .is_some_and(|kept| *kept == target) => {}
            PointerUse::Kept { .. } => return Some(FallbackReason::Escapes),
            PointerUse::Lend { .. } => {}
            // What is measured is a run, or an array, of 8-bit elements.
            PointerUse::Measure
                if matches!(element, Some(ValueType::Fixed { bits: 8, .. }))
                    && (candidate.several || local.is_some()) => {}
            PointerUse::Measure => return Some(FallbackReason::Escapes),
            PointerUse::NullTest if local.is_some() => return Some(FallbackReason::Escapes),
            PointerUse::NullTest => {}
            PointerUse::Reordered => return Some(FallbackReason::ByteOrder),
            PointerUse::Release if candidate.owns() => {}
            PointerUse::Returned
                if giving.contains_key(&program.functions[candidate.function].name) => {}
            PointerUse::Returned => return Some(FallbackReason::Escapes),
            PointerUse::Release => return Some(FallbackReason::Escapes),
            // The owner of a run holds the run still, with another count
            // of elements.
            PointerUse::Resize if candidate.owns() && candidate.several => {}
            PointerUse::Resize | PointerUse::Assigned => return Some(FallbackReason::Assigned),
            PointerUse::Escape => return Some(FallbackReason::Escapes),
        }
    }
    None
}

/// The part of an element of a run of `element`s that starts `offset`
/// bytes into it and is exactly a `wanted`, when each step of the index
/// moves by `scale` bytes: the size of an element.
fn element_part(
    program: &Program,
    offsets: &Offsets,
    element: ValueType,
    scale: u64,
    offset: u64,
    wanted: ValueType,
) -> Option<Vec<Projection>> {
    let size = offsets.size(program, element)?;
    (size == scale && offset < size)
        .then(|| resolve(program, offsets, element, offset, wanted))
        .flatten()
}

/// The path from a value of type `from` to the part of it that starts
/// `offset` bytes in and is exactly a `wanted`: fields of records whose
/// fields do not overlap, and elements of arrays. None when those bytes are
/// not one such part.
pub(crate) fn resolve(
    program: &Program,
    offsets: &Offsets,
    from: ValueType,
    offset: u64,
    wanted: ValueType,
) -> Option<Vec<Projection>> {
    let mut path = vec![];
    let mut ty = from;
    let mut offset = offset;
    loop {
        if ty == wanted && offset == 0 {
            return Some(path);
        }
        let ValueType::Aggregate(id) = ty else {
            return None;
        };
        match program.definition(id)? {
            TypeDefinition::Record {
                fields,
                overlapping: false,
                ..
            } => {
                let (at, start) = offsets.field_at(program, id, offset)?;
                let field = &fields[at];
                path.push(Projection::Field(field.name.clone()));
                offset -= start;
                ty = field.value_type;
            }
            TypeDefinition::Array { element, length } => {
                let size = offsets.size(program, *element)?;
                if size == 0 {
                    return None;
                }
                let index = offset / size;
                if index >= *length {
                    return None;
                }
                path.push(Projection::Index(Expression::new(
                    K::Literal(Literal::Fixed {
                        value: index.to_string(),
                        bits: 64,
                        signedness: crate::Signedness::Unsigned,
                    }),
                    Span::EMPTY,
                )));
                offset -= index * size;
                ty = *element;
            }
            _ => return None,
        }
    }
}

/// The type of the part of a value of type `root` that `path` reaches,
/// through fields of records and elements of arrays.
pub(crate) fn place_type(
    program: &Program,
    offsets: &Offsets,
    root: ValueType,
    path: &[Projection],
) -> Option<ValueType> {
    let mut ty = root;
    for step in path {
        let ValueType::Aggregate(id) = ty else {
            return None;
        };
        ty = match (program.definition(id)?, step) {
            (TypeDefinition::Record { .. }, Projection::Field(name)) => {
                offsets.field_type(program, id, name)?
            }
            (TypeDefinition::Array { element, .. }, Projection::Index(_)) => *element,
            _ => return None,
        };
    }
    Some(ty)
}

/// Whether a value of type `a` and one of type `b` may share bytes: they
/// are of one type, one is a part of the other, or one of them is a single
/// byte or an integer as wide as the other, which the languages that keep
/// values of different types apart (C's rule on the type an object is
/// accessed as) still let reach the same storage.
pub(crate) fn may_overlap(program: &Program, a: ValueType, b: ValueType) -> bool {
    fn parts(program: &Program, ty: ValueType, out: &mut Vec<ValueType>) {
        if out.contains(&ty) {
            return;
        }
        out.push(ty);
        let ValueType::Aggregate(id) = ty else {
            return;
        };
        match program.definition(id) {
            Some(TypeDefinition::Record { fields, .. }) => {
                for field in fields {
                    parts(program, field.value_type, out);
                }
            }
            Some(TypeDefinition::Array { element, .. }) => parts(program, *element, out),
            _ => {}
        }
    }
    let alike = |a: ValueType, b: ValueType| match (a, b) {
        (ValueType::Fixed { bits: 8, .. }, _) | (_, ValueType::Fixed { bits: 8, .. }) => true,
        (ValueType::Fixed { bits: a, .. }, ValueType::Fixed { bits: b, .. }) => a == b,
        (a, b) => a == b,
    };
    let (mut of_a, mut of_b) = (vec![], vec![]);
    parts(program, a, &mut of_a);
    parts(program, b, &mut of_b);
    of_a.iter().any(|part| alike(*part, b)) || of_b.iter().any(|part| alike(a, *part))
}

/// Whether every constant index of `path`, from a value of type `root`,
/// is of an element its array has.
pub(crate) fn within(
    program: &Program,
    offsets: &Offsets,
    root: ValueType,
    path: &[Projection],
) -> bool {
    let mut ty = root;
    for step in path {
        let ValueType::Aggregate(id) = ty else {
            return false;
        };
        ty = match (program.definition(id), step) {
            (Some(TypeDefinition::Record { .. }), Projection::Field(name)) => {
                match offsets.field_type(program, id, name) {
                    Some(field) => field,
                    None => return false,
                }
            }
            (Some(TypeDefinition::Array { element, length }), Projection::Index(index)) => {
                let K::Literal(Literal::Fixed { value, .. }) = &index.kind else {
                    return false;
                };
                if !value.parse::<u64>().is_ok_and(|index| index < *length) {
                    return false;
                }
                *element
            }
            _ => return false,
        };
    }
    true
}

/// The order a variable holds the bytes of a value wider than one byte in,
/// where an address reaches them: the evaluator's memory and the Rust the
/// program lowers to both keep the least significant byte first. A load or
/// store that states the other order reads or writes a different value
/// from the one the variable holds.
pub(crate) const HELD: uast_core::ByteOrder = uast_core::ByteOrder::Little;

/// Whether a load or store in `order` moves bytes in another order than a
/// variable holds them in.
pub(crate) fn reordered(order: Option<uast_core::ByteOrder>) -> bool {
    order.is_some_and(|order| order != HELD)
}

/// Whether `path`, from a value of type `root`, takes a field of a record
/// whose fields overlap.
pub(crate) fn overlaps(
    program: &Program,
    offsets: &Offsets,
    root: ValueType,
    path: &[Projection],
) -> bool {
    let mut ty = root;
    for step in path {
        let ValueType::Aggregate(id) = ty else {
            return false;
        };
        ty = match (program.definition(id), step) {
            (Some(TypeDefinition::Record { overlapping, .. }), Projection::Field(name)) => {
                if *overlapping {
                    return true;
                }
                match offsets.field_type(program, id, name) {
                    Some(field) => field,
                    None => return false,
                }
            }
            (Some(TypeDefinition::Array { element, .. }), Projection::Index(_)) => *element,
            _ => return false,
        };
    }
    false
}

/// How many bytes into a value of type `root` the part `path` reaches
/// starts, for a path of fields and constant indices.
pub(crate) fn offset_of(
    program: &Program,
    offsets: &Offsets,
    root: ValueType,
    path: &[Projection],
) -> Option<u64> {
    let mut ty = root;
    let mut offset = 0u64;
    for step in path {
        let ValueType::Aggregate(id) = ty else {
            return None;
        };
        match (program.definition(id)?, step) {
            (TypeDefinition::Record { .. }, Projection::Field(name)) => {
                let (at, field_type) = offsets.field_named(program, id, name)?;
                offset = offset.checked_add(at)?;
                ty = field_type;
            }
            (TypeDefinition::Array { element, .. }, Projection::Index(index)) => {
                let K::Literal(Literal::Fixed { value, .. }) = &index.kind else {
                    return None;
                };
                let index: u64 = value.parse().ok()?;
                let size = offsets.size(program, *element)?;
                offset = offset.checked_add(index.checked_mul(size)?)?;
                ty = *element;
            }
            _ => return None,
        }
    }
    Some(offset)
}

/// Whether `e` is the null pointer: zero as a pointer.
pub(crate) fn is_null(e: &Expression) -> bool {
    match &e.kind {
        K::Zero(ValueType::Pointer) => true,
        K::Convert {
            to: ValueType::Pointer,
            value,
        } => matches!(&value.kind, K::Literal(Literal::Fixed { value, .. }) if value == "0"),
        _ => false,
    }
}

/// The expressions `e` is made of directly, for the kinds a checked
/// program holds.
pub(crate) fn children(e: &Expression) -> Vec<&Expression> {
    match &e.kind {
        K::Binary { left, right, .. } => vec![left, right],
        K::Unary { operand: value, .. }
        | K::Convert { value, .. }
        | K::Load { address: value, .. }
        | K::Field { value, .. }
        | K::Target { reference: value }
        | K::Own { value, .. }
        | K::Length { value, .. } => vec![value],
        K::Repeat { value, count, .. } | K::Resize { value, count, .. } => vec![value, count],
        K::Index { value, index } => vec![value, index],
        K::Call { arguments, .. } => arguments.iter().collect(),
        K::CallAddress {
            address, arguments, ..
        } => std::iter::once(&**address).chain(arguments).collect(),
        K::Record { fields, .. } | K::New { fields, .. } => {
            fields.iter().map(|(_, value)| value).collect()
        }
        K::Array { elements, .. } => elements.iter().map(|(_, value)| value).collect(),
        K::Sequence { elements, .. } => elements.iter().collect(),
        K::Address(place)
        | K::Measure { place, .. }
        | K::Move { place }
        | K::Borrow { place, .. } => crate::names::indices(place).collect(),
        _ => vec![],
    }
}

/// [`children`], to change.
pub(crate) fn children_mut(e: &mut Expression) -> Vec<&mut Expression> {
    match &mut e.kind {
        K::Binary { left, right, .. } => vec![left, right],
        K::Unary { operand: value, .. }
        | K::Convert { value, .. }
        | K::Load { address: value, .. }
        | K::Field { value, .. }
        | K::Target { reference: value }
        | K::Own { value, .. }
        | K::Length { value, .. } => vec![value],
        K::Repeat { value, count, .. } | K::Resize { value, count, .. } => vec![value, count],
        K::Index { value, index } => vec![value, index],
        K::Call { arguments, .. } => arguments.iter_mut().collect(),
        K::CallAddress {
            address, arguments, ..
        } => std::iter::once(&mut **address).chain(arguments).collect(),
        K::Record { fields, .. } | K::New { fields, .. } => {
            fields.iter_mut().map(|(_, value)| value).collect()
        }
        K::Array { elements, .. } => elements.iter_mut().map(|(_, value)| value).collect(),
        K::Sequence { elements, .. } => elements.iter_mut().collect(),
        K::Address(place)
        | K::Measure { place, .. }
        | K::Move { place }
        | K::Borrow { place, .. } => place
            .path
            .iter_mut()
            .filter_map(|step| match step {
                Projection::Index(index) => Some(index),
                _ => None,
            })
            .collect(),
        _ => vec![],
    }
}
