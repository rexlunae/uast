use super::{Candidate, FunctionFacts, Parameters, PointerUse, may_overlap, parameter};
use crate::{BinaryOp, Claims, Expression, ExpressionKind as K, Program, Statement, ValueType};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a call reads and writes by addresses its caller may also have
/// handed it as a reference: by one of its parameters that stays an
/// address, or, for a call of a function, by an address it did not get
/// from its parameters or its own variables (one a global or any memory
/// holds, or a call gives back), by the name of a global whose address
/// is given out, and by what the functions it calls do so. A caller the
/// program does not show may have pointed any of these at the value it
/// passes as a reference; where either writes, the two may not stand
/// together, as Rust holds a reference to be the one way to that value
/// for the whole call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Reached {
    /// A value of any type is read so, and `Some(true)` where one may be
    /// written.
    any: Option<bool>,
    /// The types read so, each with whether one is written.
    types: HashMap<ValueType, bool>,
}

impl Reached {
    /// Notes a value of `value_type` (any type, when `None`) read, or
    /// written where `writes`; whether that is new.
    fn add(&mut self, value_type: Option<ValueType>, writes: bool) -> bool {
        let Some(value_type) = value_type else {
            let before = self.any;
            self.any = Some(writes || self.any == Some(true));
            return self.any != before;
        };
        match self.types.get_mut(&value_type) {
            Some(written) if *written || !writes => false,
            Some(written) => {
                *written = true;
                true
            }
            None => {
                self.types.insert(value_type, writes);
                true
            }
        }
    }

    /// Notes what `other` reaches; whether any of it is new.
    fn join(&mut self, other: &Reached) -> bool {
        let mut changed = false;
        if let Some(writes) = other.any {
            changed |= self.add(None, writes);
        }
        for (value_type, writes) in &other.types {
            changed |= self.add(Some(*value_type), *writes);
        }
        changed
    }

    /// Whether what is reached may be a value of `target` (of any type,
    /// when `None`) and either side writes it: `writes` for the reference.
    pub(crate) fn conflicts(
        &self,
        program: &Program,
        target: Option<ValueType>,
        writes: bool,
    ) -> bool {
        self.any.is_some_and(|written| writes || written)
            || self.types.iter().any(|(value_type, written)| {
                (writes || *written)
                    && target.is_none_or(|target| may_overlap(program, target, *value_type))
            })
    }

    /// What `candidate`, a pointer that stays an address, reaches by its
    /// uses: the values it reads and writes, what the parameters it is
    /// passed to do with it, and anything where a use is not followed.
    pub(crate) fn by(
        candidates: &[Candidate],
        parameters: &Parameters,
        candidate: &Candidate,
    ) -> Reached {
        let mut reached = Reached::default();
        for pointer_use in &candidate.uses {
            match pointer_use {
                PointerUse::Read { value_type, .. }
                | PointerUse::ElementRead { value_type, .. } => {
                    reached.add(Some(*value_type), false);
                }
                PointerUse::Write { value_type, .. }
                | PointerUse::ElementWrite { value_type, .. } => {
                    reached.add(*value_type, true);
                }
                PointerUse::Pass { callee, index, .. } => {
                    match parameter(parameters, callee, *index).map(|to| &candidates[to]) {
                        Some(to) if to.live() => reached.add(to.target, to.mutable),
                        _ => reached.add(None, true),
                    };
                }
                PointerUse::Measure => {
                    reached.add(candidate.target, false);
                }
                // Not a use of what it reaches, or one whose reads and
                // writes are noted as its own: what an element's address
                // and the variable assigned anew read and write.
                PointerUse::NullTest
                | PointerUse::Walked { .. }
                | PointerUse::Returned
                | PointerUse::Assigned => {}
                PointerUse::Reordered
                | PointerUse::Release
                | PointerUse::Kept { .. }
                | PointerUse::Lend { .. }
                | PointerUse::Resize
                | PointerUse::Escape => {
                    reached.add(None, true);
                }
            }
        }
        reached
    }

    /// How many times, on this thread, what a call of each function
    /// reaches was found ([`of_functions`](Self::of_functions)).
    #[cfg(test)]
    pub(crate) fn walks() -> usize {
        WALKS.with(std::cell::Cell::get)
    }

    /// What a call of each function of `program` reaches by addresses it
    /// did not get from its parameters or its own variables, with what
    /// the functions it calls reach so. Its cost is that of a look at
    /// each function, and of each call once for each type read or written
    /// so that reaches its caller.
    pub(crate) fn of_functions(
        program: &Program,
        claims: &Claims,
        candidates: &[Candidate],
        parameters: &Parameters,
        facts: &[FunctionFacts],
    ) -> Vec<Reached> {
        #[cfg(test)]
        WALKS.with(|walks| walks.set(walks.get() + 1));
        // The globals a caller may hold the address of: those whose
        // address the program takes, and those outside it. What is never
        // written reaches nothing a reference that writes may.
        let mut addressed: HashSet<String> = HashSet::new();
        let mut note = |e: &Expression| {
            crate::names::each(e, &mut |part| {
                if let K::Address(place) | K::Borrow { place, .. } = &part.kind {
                    addressed.insert(place.root.clone());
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
        let globals: HashMap<&str, ValueType> = program
            .globals
            .iter()
            .filter(|g| addressed.contains(&g.name) && !claims.constants.contains(&g.name))
            .map(|g| (g.name.as_str(), g.value_type))
            .chain(
                program
                    .declarations
                    .iter()
                    .filter(|d| !d.kind.is_function())
                    .map(|d| (d.name.as_str(), d.return_type)),
            )
            .collect();
        let mut index: HashMap<&str, usize> = HashMap::new();
        for (number, function) in program.functions.iter().enumerate() {
            index.entry(function.name.as_str()).or_insert(number);
        }
        let declared: HashMap<&str, &crate::Declaration> = program
            .declarations
            .iter()
            .filter(|d| d.kind.is_function())
            .map(|d| (d.name.as_str(), d))
            .collect();
        let mut by: HashMap<usize, Reached> = HashMap::new();
        let mut reached = vec![Reached::default(); program.functions.len()];
        let mut callers: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); program.functions.len()];
        for (number, function) in program.functions.iter().enumerate() {
            let facts = &facts[number];
            let raw = |address: &Expression| {
                facts.indexed(program, address).is_none()
                    && !derived(facts, &claims.constants, address)
            };
            let mut own = Reached::default();
            if facts.dynamic {
                own.add(None, true);
            }
            crate::names::each_statement(&function.body, &mut |statement| {
                match statement {
                    Statement::Store { address, value, .. } if raw(address) => {
                        own.add(facts.type_of(program, value), true);
                    }
                    Statement::Assign { name, .. } => {
                        if let Some(global) = globals.get(name.as_str()) {
                            own.add(Some(*global), true);
                        }
                    }
                    Statement::Set { place, .. } => {
                        if let Some(global) = globals.get(place.root.as_str()) {
                            own.add(Some(*global), true);
                        }
                    }
                    _ => {}
                }
                for expression in crate::names::expressions(statement) {
                    crate::names::each(expression, &mut |e| match &e.kind {
                        K::Load {
                            value_type,
                            address,
                            ..
                        } if raw(address) => {
                            own.add(Some(*value_type), false);
                        }
                        K::Name(name)
                        | K::Measure {
                            place: crate::Place { root: name, .. },
                            ..
                        } => {
                            if let Some(global) = globals.get(name.as_str()) {
                                own.add(Some(*global), false);
                            }
                        }
                        K::Assign { name, .. }
                        | K::Resize {
                            place: crate::Place { root: name, .. },
                            ..
                        }
                        | K::Move {
                            place: crate::Place { root: name, .. },
                        }
                        | K::Borrow {
                            place: crate::Place { root: name, .. },
                            ..
                        } => {
                            if let Some(global) = globals.get(name.as_str()) {
                                own.add(Some(*global), true);
                            }
                        }
                        K::Call {
                            function: callee,
                            arguments,
                        } => match index.get(callee.as_str()) {
                            // Its own reach, and what it does with an
                            // address handed to it.
                            Some(&to) => {
                                callers[to].insert(number);
                                for (at, argument) in arguments.iter().enumerate() {
                                    if let Some(given) = parameter(parameters, callee, at)
                                        && raw(argument)
                                    {
                                        let given = by.entry(given).or_insert_with(|| {
                                            Reached::by(candidates, parameters, &candidates[given])
                                        });
                                        own.join(given);
                                    }
                                }
                            }
                            // What the program does not define may do
                            // anything with an address it is handed.
                            None => {
                                let stated = declared.get(callee.as_str());
                                for (at, argument) in arguments.iter().enumerate() {
                                    let address = match stated.and_then(|d| d.parameters.get(at)) {
                                        Some(p) => p.value_type == ValueType::Pointer,
                                        None => facts
                                            .type_of(program, argument)
                                            .is_none_or(|ty| ty == ValueType::Pointer),
                                    };
                                    if address && raw(argument) {
                                        own.add(None, true);
                                    }
                                }
                            }
                        },
                        K::CallAddress { .. } | K::Invoke { .. } => {
                            own.add(None, true);
                        }
                        _ => {}
                    });
                }
            });
            reached[number] = own;
        }
        // A pointer of the function's own, assigned anew, reaches what it
        // was assigned: its reads and writes are of that.
        for candidate in candidates {
            if candidate.uses.contains(&PointerUse::Assigned) {
                let more = Reached::by(candidates, parameters, candidate);
                reached[candidate.function].join(&more);
            }
        }
        // And a call reaches what the functions it calls do.
        let mut work: Vec<usize> = (0..program.functions.len()).collect();
        while let Some(callee) = work.pop() {
            let more = reached[callee].clone();
            for &caller in &callers[callee] {
                if caller != callee && reached[caller].join(&more) {
                    work.push(caller);
                }
            }
        }
        reached
    }
}

/// Whether `address` comes from a pointer of the function the scan
/// follows, or is of a variable of its own, or of a global never written:
/// what a caller cannot have handed it another way.
fn derived(facts: &FunctionFacts, constants: &BTreeSet<String>, address: &Expression) -> bool {
    match &address.kind {
        K::Name(name) => facts.origins.contains_key(name) || facts.walked.contains_key(name),
        K::Address(place) => {
            facts.bound.contains_key(&place.root) || constants.contains(&place.root)
        }
        K::Text { .. } => true,
        K::Binary {
            op: BinaryOp::Add | BinaryOp::Subtract,
            left,
            right,
        } => derived(facts, constants, left) || derived(facts, constants, right),
        K::Convert { value, .. } => derived(facts, constants, value),
        _ => false,
    }
}

#[cfg(test)]
thread_local! {
    /// [`Reached::walks`].
    static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
