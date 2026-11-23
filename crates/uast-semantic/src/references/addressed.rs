use super::{Enclosed, Numbered, NumberedBody, Origin};
use crate::{Expression, ExpressionKind as K, Hold, Statement, TypeDefinition, TypeId, ValueType};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What the next inference makes an address of where interfaces are not
/// made, read from a program whose pointers are references already: the
/// interfaces of the records that address reaches are not made then
/// either ([`closed`](Self::closed)).
///
/// Where an interface is not made, its methods take an address, at which
/// the methods written out read the number of a record. So a value lent
/// as the interface is passed as an address, and each function that is
/// a method of it for one of its records, as its implementations list
/// them, is given one first; a method written out for one record alone,
/// dropped for the function it called, is none, as the next inference
/// keeps it a function of a reference to its record. A
/// parameter given an address takes one at each call of its function,
/// and gives one wherever its function passes it, or a part of what it
/// reaches, on, or returns it; a function whose result is a reference
/// or an address gives one in each value it returns, and wherever its
/// result is passed on, and one whose result is anything else, such as
/// a number made of null tests of addresses, gives none ([`Origin`]).
/// A function that is a method of an interface for a record may be
/// what a call of the method calls: where one takes an address at a
/// parameter, every other that is the method does too, and a call of
/// the method gives one where one of them does. Where an address is of
/// a variable, of a parameter given a value whole or of a global, its
/// bytes are reached at it, and the number of each record it holds or
/// reaches among them, so that their interfaces are not made either;
/// where it is lent as an interface, or given where a method of one
/// is, that interface is not made. A reference a function binds is
/// what it is bound to: what one variable is lent as reaches no other
/// variable, though a part of each be lent by a reference of the same
/// type. An owner is bound to what it allocates, which no variable
/// reaches, and is an address wherever it goes where it is one: each
/// function it is passed to takes one, and the bytes it owns are what
/// its target holds, and not the values of its target that a reference
/// is borrowed from elsewhere.
#[derive(Debug)]
pub(crate) struct Addressed<'e> {
    numbered: &'e Numbered<'e>,
    enclosed: &'e Enclosed<'e, 'e>,
    /// Each function read but the top-level body, by its name, at its
    /// place among those [`Enclosed`] reads.
    at: HashMap<&'e str, usize>,
    /// For each function read, each of its parameters' places by its
    /// name.
    parameters: Vec<HashMap<&'e str, usize>>,
    /// For each function read, what each name it binds is bound to.
    bound: Vec<HashMap<&'e str, Vec<&'e Expression>>>,
    /// For each function read, what it returns.
    returns: Vec<Vec<&'e Expression>>,
    /// For each function read, by what each argument of a call it makes
    /// is made from ([`Origin`]), the name called and the argument's place.
    passed: Vec<HashMap<Origin<'e>, Vec<(&'e str, usize)>>>,
    /// For each function read, what the values it returns are made from.
    returned: Vec<HashSet<Origin<'e>>>,
    /// For each function read, by what each reference it binds is bound
    /// to is made from, that reference.
    binds: Vec<HashMap<Origin<'e>, Vec<&'e str>>>,
    /// For each name called, the arguments of each call of it, with the
    /// place of the function it is in.
    callers: HashMap<&'e str, Vec<(usize, &'e [Expression])>>,
    /// Each global's value, which the top-level body is taken to
    /// evaluate.
    globals: HashMap<&'e str, &'e Expression>,
    /// For each interface, each value lent as it, with the place of the
    /// function it is lent in.
    lent: HashMap<TypeId, Vec<(usize, &'e Expression)>>,
    /// For each interface, the functions that are its methods for its
    /// records.
    methods: HashMap<TypeId, Vec<&'e str>>,
    /// For each function that is a method of an interface for a record,
    /// that interface, and the name the method is called by.
    implements: HashMap<&'e str, Vec<(TypeId, &'e str)>>,
    /// For each name a method of an interface is called by, its
    /// interface and the functions that are it for a record.
    implemented: HashMap<&'e str, (TypeId, Vec<&'e str>)>,
    /// What the functions, by their places, pass on, return or bind a
    /// reference to an address made from.
    passing: HashSet<(usize, Origin<'e>)>,
    /// The interfaces not made, so far.
    closed: BTreeSet<TypeId>,
    /// Those of [`closed`](Self::closed) not yet read.
    waiting: Vec<TypeId>,
    /// The names, by the place of their function, of which an address
    /// is made, or which take one.
    reached: HashSet<(usize, &'e str)>,
    /// The parameters, by the place of their function and their own,
    /// that take an address.
    fallen: HashSet<(usize, usize)>,
    /// Those of [`fallen`](Self::fallen) not yet read.
    falling: Vec<(usize, usize)>,
    /// The functions, by their places, whose results are addresses.
    giving: HashSet<usize>,
    /// Those of [`giving`](Self::giving) not yet read.
    gives: Vec<usize>,
    /// The names called, with the place of an argument, whose calls
    /// give an address there.
    asked: HashSet<(&'e str, usize)>,
    /// The names called, with the place of an argument, whose calls are
    /// given an address there.
    given: HashSet<(&'e str, usize)>,
    /// The names called whose results are made an address of, so that
    /// each function the name calls gives one.
    yielding: HashSet<&'e str>,
    /// The names called whose calls give an address as their result,
    /// followed wherever each call's result goes.
    yielded: HashSet<&'e str>,
}

impl<'e> Addressed<'e> {
    /// Reads the program of `numbered` as `enclosed` reads it.
    pub(crate) fn new(numbered: &'e Numbered<'e>, enclosed: &'e Enclosed<'e, 'e>) -> Self {
        let program = numbered.program;
        let read = enclosed.read();
        let count = read.len();
        let mut addressed = Self {
            numbered,
            enclosed,
            at: read
                .iter()
                .take(count.saturating_sub(1))
                .enumerate()
                .map(|(at, (function, _))| (function.name.as_str(), at))
                .collect(),
            parameters: read
                .iter()
                .map(|(function, _)| {
                    function
                        .parameters
                        .iter()
                        .enumerate()
                        .map(|(at, parameter)| (parameter.name.as_str(), at))
                        .collect()
                })
                .collect(),
            bound: vec![HashMap::new(); count],
            returns: vec![vec![]; count],
            passed: vec![HashMap::new(); count],
            returned: vec![HashSet::new(); count],
            binds: vec![HashMap::new(); count],
            callers: HashMap::new(),
            globals: program
                .globals
                .iter()
                .map(|global| (global.name.as_str(), &global.value))
                .collect(),
            lent: HashMap::new(),
            methods: HashMap::new(),
            implements: HashMap::new(),
            implemented: HashMap::new(),
            passing: HashSet::new(),
            closed: BTreeSet::new(),
            waiting: vec![],
            reached: HashSet::new(),
            fallen: HashSet::new(),
            falling: vec![],
            giving: HashSet::new(),
            gives: vec![],
            asked: HashSet::new(),
            given: HashSet::new(),
            yielding: HashSet::new(),
            yielded: HashSet::new(),
        };
        for (at, (function, _)) in read.iter().enumerate() {
            let mut expressions: Vec<&'e Expression> = function
                .parameters
                .iter()
                .filter_map(|p| p.default.as_ref())
                .collect();
            crate::names::each_statement(&function.body, &mut |statement| {
                match statement {
                    Statement::Let { name, value, .. } | Statement::Assign { name, value, .. } => {
                        addressed.bound[at]
                            .entry(name.as_str())
                            .or_default()
                            .push(value);
                    }
                    Statement::Return { value } => addressed.returns[at].push(value),
                    _ => {}
                }
                expressions.extend(crate::names::expressions(statement));
            });
            // What globals are bound to, which the top-level body is
            // taken to evaluate.
            if at + 1 == count {
                expressions.extend(program.globals.iter().map(|global| &global.value));
            }
            for expression in expressions {
                NumberedBody::each(expression, &mut |part| match &part.kind {
                    K::Call {
                        function,
                        arguments,
                    } => {
                        for (index, argument) in arguments.iter().enumerate() {
                            for origin in Origin::of(argument) {
                                addressed.passed[at]
                                    .entry(origin)
                                    .or_default()
                                    .push((function.as_str(), index));
                            }
                        }
                        addressed
                            .callers
                            .entry(function.as_str())
                            .or_default()
                            .push((at, arguments.as_slice()));
                    }
                    K::Borrow { value_type, .. } => {
                        if let Some(interface) = addressed.interface(*value_type) {
                            addressed
                                .lent
                                .entry(interface)
                                .or_default()
                                .push((at, part));
                        }
                    }
                    K::Convert { value, to, .. } => {
                        if let Some(interface) = addressed.interface(*to) {
                            addressed
                                .lent
                                .entry(interface)
                                .or_default()
                                .push((at, value));
                        }
                    }
                    _ => {}
                });
            }
            let returned: HashSet<Origin<'e>> = addressed.returns[at]
                .iter()
                .flat_map(|value| Origin::of(value))
                .collect();
            addressed.returned[at] = returned;
            let mut binds: HashMap<Origin<'e>, Vec<&'e str>> = HashMap::new();
            for (name, values) in &addressed.bound[at] {
                if addressed.binds_reference(at, name) {
                    for origin in values.iter().flat_map(|value| Origin::of(value)) {
                        binds.entry(origin).or_default().push(name);
                    }
                }
            }
            addressed.binds[at] = binds;
        }
        for (at, definition) in program.types.iter().enumerate() {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for method in methods {
                    addressed
                        .implemented
                        .entry(method.function.as_str())
                        .or_insert_with(|| (TypeId(at as u32), vec![]));
                }
            }
        }
        for implementation in &program.implementations {
            let Some(of) = program.interface(ValueType::Aggregate(implementation.interface)) else {
                continue;
            };
            for (method, function) in of.iter().zip(&implementation.functions) {
                addressed
                    .methods
                    .entry(implementation.interface)
                    .or_default()
                    .push(function);
                addressed
                    .implements
                    .entry(function)
                    .or_default()
                    .push((implementation.interface, &method.function));
                if let Some((_, functions)) =
                    addressed.implemented.get_mut(method.function.as_str())
                {
                    functions.push(function);
                }
            }
        }
        // A method written out for one record, dropped for the function
        // it called, is none of its interface's methods here: where the
        // interface is not made, the next inference no longer takes it
        // for a method, and keeps it, and what it calls, a function of a
        // reference to its record. Where the interface's own method
        // calls that function for the record, it is that method's
        // function for the record, an implementation's, and takes an
        // address as such.
        addressed
    }

    /// The interface a reference of type `ty` reaches, where it reaches
    /// one.
    fn interface(&self, ty: ValueType) -> Option<TypeId> {
        match self.numbered.reached(ty)? {
            ValueType::Aggregate(id) => match self.numbered.program.definition(id)? {
                TypeDefinition::Interface { .. } => Some(id),
                _ => None,
            },
            _ => None,
        }
    }

    /// The interfaces `declined`, with each that the next inference,
    /// where they are not made, makes an address that reaches a record
    /// of. Each interface, name, parameter and function is read once,
    /// each of what a function passes on, returns or binds a reference
    /// to is made from once, the calls of each name once for each place
    /// of an argument that gives or is given an address, and once where
    /// they give one as their result, and the functions a name calls
    /// once where a call of it gives what an address is made of.
    pub(crate) fn closed(mut self, declined: &BTreeSet<TypeId>) -> BTreeSet<TypeId> {
        self.add(declined);
        loop {
            if let Some(interface) = self.waiting.pop() {
                for (at, value) in self.lent.remove(&interface).unwrap_or_default() {
                    self.reach(at, value);
                }
                for function in self.methods.remove(&interface).unwrap_or_default() {
                    if let Some(&at) = self.at.get(function) {
                        self.fall(at, 0);
                    }
                }
            } else if let Some((at, index)) = self.falling.pop() {
                self.parameter(at, index);
            } else if let Some(at) = self.gives.pop() {
                self.result(at);
            } else {
                return self.closed;
            }
        }
    }

    /// Holds each of `interfaces` not made.
    fn add(&mut self, interfaces: &BTreeSet<TypeId>) {
        for interface in interfaces {
            if self.closed.insert(*interface) {
                self.waiting.push(*interface);
            }
        }
    }

    /// Whether `name` is a reference or an address that the function at
    /// `at` binds, and not one of its parameters.
    fn binds_reference(&self, at: usize, name: &str) -> bool {
        !self.parameters[at].contains_key(name)
            && matches!(
                self.enclosed.read()[at].1.get(name),
                Some(Some(ValueType::Reference(_) | ValueType::Pointer))
            )
    }

    /// What `ty` reaches, where it is a reference that owns it.
    fn owned(&self, ty: ValueType) -> Option<ValueType> {
        let ValueType::Reference(id) = ty else {
            return None;
        };
        match self.numbered.program.definition(id) {
            Some(TypeDefinition::Access {
                target,
                hold: Hold::Owned,
                ..
            }) => Some(*target),
            _ => None,
        }
    }

    /// Makes an address of what `e`, in the function at `at`, is made
    /// from: a parameter given a reference or an address then takes one,
    /// a variable, a parameter given a value or a global has its bytes
    /// reached, and a call gives one.
    fn reach(&mut self, at: usize, e: &'e Expression) {
        let numbered = self.numbered;
        let enclosed = self.enclosed;
        let mut reaching = vec![(at, e)];
        while let Some((at, e)) = reaching.pop() {
            for origin in Origin::of(e) {
                let name = match origin {
                    Origin::Variable(name) => name,
                    Origin::Result(function) => {
                        // Once for each name, however many calls of it
                        // give what is reached.
                        if !self.yielding.insert(function) {
                            continue;
                        }
                        if let Some(&called) = self.at.get(function) {
                            Self::read();
                            self.give(called);
                        }
                        // What a method of an interface gives is what
                        // each function that is it for a record gives.
                        for at_function in
                            0..self.implemented.get(function).map_or(0, |(_, f)| f.len())
                        {
                            if let Some(&called) =
                                self.at.get(self.implemented[function].1[at_function])
                            {
                                Self::read();
                                self.give(called);
                            }
                        }
                        continue;
                    }
                };
                if !self.reached.insert((at, name)) {
                    continue;
                }
                // A parameter given a reference or an address takes one;
                // one given a value by value holds it as a variable of
                // the function's own does.
                if let Some(&index) = self.parameters[at].get(name)
                    && self.fall(at, index)
                {
                    continue;
                }
                // A reference the function binds is what it is bound to.
                // An owner is bound to what it allocates, which no other
                // variable reaches, and is no borrow the next inference
                // keeps of one: there it is an address wherever it goes,
                // so each function it is passed to takes one, what it is
                // returned or bound as is one, and the bytes it owns are
                // reached: what its target holds, the records in it
                // among them. The values of its target that a reference
                // of its type is borrowed from elsewhere, which its
                // type's guards hold too, are none of what it allocates.
                if self.binds_reference(at, name) {
                    if let Some(Some(ty)) = enclosed.read()[at].1.get(name).copied()
                        && let Some(target) = self.owned(ty)
                    {
                        self.add(enclosed.guards(target));
                        self.passes(at, Origin::Variable(name));
                    }
                    let values = self.bound[at].get(name).into_iter().flatten();
                    reaching.extend(values.map(|value| (at, *value)));
                    continue;
                }
                let held = match enclosed.read()[at].1.get(name) {
                    Some(ty) => *ty,
                    None => {
                        let Some(ty) = numbered.globals.get(name).copied() else {
                            continue;
                        };
                        // A global reference is what it is bound to, in
                        // the top-level body.
                        if matches!(ty, ValueType::Reference(_) | ValueType::Pointer)
                            && let Some(value) = self.globals.get(name).copied()
                        {
                            reaching.push((self.parameters.len() - 1, value));
                            continue;
                        }
                        Some(ty)
                    }
                };
                // What is held here is no reference, each of which is
                // followed above, but a value whose bytes are reached:
                // with them what a reference it has in it may reach,
                // which is not known, and so any part of a guarded value
                // of the reference's target that one is borrowed from.
                self.add(match held {
                    Some(ty) => enclosed.guards(ty),
                    None => &numbered.interfaces,
                });
            }
        }
    }

    /// Holds the parameter at `index` of the function at `at` to take
    /// an address, where it is a reference or one already: whether it
    /// is.
    fn fall(&mut self, at: usize, index: usize) -> bool {
        let Some(parameter) = self.enclosed.read()[at].0.parameters.get(index) else {
            return false;
        };
        let taken = matches!(
            parameter.value_type,
            ValueType::Reference(_) | ValueType::Pointer
        );
        if taken && self.fallen.insert((at, index)) {
            self.falling.push((at, index));
        }
        taken
    }

    /// Holds the result of the function at `at` to be an address, where
    /// it is a reference or one already: a function that gives anything
    /// else gives no address.
    fn give(&mut self, at: usize) {
        if matches!(
            self.enclosed.read()[at].0.return_type,
            ValueType::Reference(_) | ValueType::Pointer
        ) && self.giving.insert(at)
        {
            self.gives.push(at);
        }
    }

    /// Gives an address as the argument at `index` of a call of `name`:
    /// to a function's parameter, or to each function's that is the
    /// method of an interface called by it, the value it is called on
    /// among them, for which that interface is not made. Once for each
    /// name and place, however many calls give one there.
    fn pass(&mut self, name: &'e str, index: usize) {
        if !self.given.insert((name, index)) {
            return;
        }
        if let Some(&at) = self.at.get(name) {
            Self::read();
            self.fall(at, index);
            return;
        }
        let Some((interface, functions)) = self.implemented.get(name) else {
            return;
        };
        let interface = *interface;
        for at_function in 0..functions.len() {
            if let Some(&at) = self.at.get(self.implemented[name].1[at_function]) {
                Self::read();
                self.fall(at, index);
            }
        }
        if index == 0 {
            self.add(&BTreeSet::from([interface]));
        }
    }

    /// What follows from the function at `at` passing on, returning, or
    /// binding a reference to, an address made from `origin`: each
    /// function it is passed to takes one there, the function gives
    /// one, and so does that reference. Each once.
    fn passes(&mut self, at: usize, origin: Origin<'e>) {
        let mut passing = vec![origin];
        while let Some(origin) = passing.pop() {
            if !self.passing.insert((at, origin)) {
                continue;
            }
            for at_pass in 0..self.passed[at].get(&origin).map_or(0, Vec::len) {
                let (name, index) = self.passed[at][&origin][at_pass];
                self.pass(name, index);
            }
            if self.returned[at].contains(&origin) {
                self.give(at);
            }
            let bound = self.binds[at].get(&origin).into_iter().flatten();
            passing.extend(bound.map(|name| Origin::Variable(name)));
        }
    }

    /// What follows from the parameter at `index` of the function at
    /// `at` taking an address: each call of the function gives one
    /// there, and the function gives one wherever it passes the
    /// parameter on, or returns it. Where it is a reference to an
    /// interface, or the value a method of one is called on, that
    /// interface is not made. Where the function is a method of an
    /// interface for a record, a call of the method may be a call of
    /// it: so each call of the method gives one there, and each other
    /// function that is the method takes one there too, as what calls
    /// the method for a record passes each what it is given.
    fn parameter(&mut self, at: usize, index: usize) {
        let function = self.enclosed.read()[at].0;
        let parameter = &function.parameters[index];
        if let Some(interface) = self.interface(parameter.value_type) {
            self.add(&BTreeSet::from([interface]));
        }
        let name = function.name.as_str();
        for (_, method) in self.implements.get(name).cloned().unwrap_or_default() {
            self.pass(method, index);
            self.called(method, index);
        }
        self.called(name, index);
        self.passes(at, Origin::Variable(&parameter.name));
    }

    /// Makes an address of the argument at `index` of each call of
    /// `name`. Once for each name and place, however many functions
    /// that are the method it names take one there.
    fn called(&mut self, name: &'e str, index: usize) {
        if !self.asked.insert((name, index)) {
            return;
        }
        for at_call in 0..self.callers.get(name).map_or(0, Vec::len) {
            let (caller, arguments) = self.callers[name][at_call];
            if let Some(argument) = arguments.get(index) {
                Self::read();
                self.reach(caller, argument);
            }
        }
    }

    /// Counts, in a test, one function held to take an address at an
    /// argument's place or to give one, or one call whose argument there
    /// is read or whose result is followed ([`reads`](Self::reads)).
    fn read() {
        #[cfg(test)]
        READ.with(|read| read.set(read.get() + 1));
    }

    /// How many functions have been held, on this thread, to take an
    /// address at an argument's place for the calls that give one there,
    /// or to give one for the calls whose results one is made of, and
    /// how many calls read for the functions that take one, or followed
    /// for those that give one: each function and each call once for
    /// each place, and once for its result.
    #[cfg(test)]
    pub(crate) fn reads() -> usize {
        READ.with(std::cell::Cell::get)
    }

    /// What follows from the result of the function at `at` being an
    /// address: each value it returns is one, and each call of it gives
    /// one wherever its result is passed on, or returned, and so does
    /// each call of a method of an interface it is for a record. Where
    /// it is a reference to an interface, that interface is not made.
    /// The calls of each name are followed once, however many functions
    /// that are the method it names give an address.
    fn result(&mut self, at: usize) {
        let function = self.enclosed.read()[at].0;
        if let Some(interface) = self.interface(function.return_type) {
            self.add(&BTreeSet::from([interface]));
        }
        for at_value in 0..self.returns[at].len() {
            let value = self.returns[at][at_value];
            self.reach(at, value);
        }
        let name = function.name.as_str();
        let methods = self.implements.get(name).cloned().unwrap_or_default();
        for called in std::iter::once(name).chain(methods.into_iter().map(|(_, method)| method)) {
            if !self.yielded.insert(called) {
                continue;
            }
            let mut callers: Vec<usize> = self
                .callers
                .get(called)
                .into_iter()
                .flatten()
                .map(|(caller, _)| {
                    Self::read();
                    *caller
                })
                .collect();
            callers.sort_unstable();
            callers.dedup();
            for caller in callers {
                self.passes(caller, Origin::Result(called));
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    /// [`Addressed::reads`].
    static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
