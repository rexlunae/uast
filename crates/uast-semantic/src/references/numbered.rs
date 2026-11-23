use super::{Addressed, Declined, Enclosed, NumberedBody};
use crate::{
    Claims, Expression, ExpressionKind as K, Fallback, FallbackReason, Function, Literal, Place,
    Program, Projection, Statement, Tagged, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uast_core::Span;

/// The interfaces of a value that holds no record's number.
static NONE: BTreeSet<TypeId> = BTreeSet::new();

/// Shows that each value lent as an interface holds its record's number
/// where it is lent ([`Claims::tagged`]), on a program whose pointers
/// are references already.
///
/// A method written out found the record of a value by the number the
/// value holds, and did what the lowering wrote for a value with no
/// record's number; a reference to an interface finds it by the record
/// the value was borrowed as. The two agree only where the number has
/// been written by then and is not written over after, which is a
/// matter of the program and not of what a frontend states. It is shown
/// here, for each interface apart, or that interface is not made:
///
/// - A variable of a record that holds a number is bound to the
///   record's zero and, before anything else names it, given its number
///   by a statement of the same list: a write of the number to its
///   field, or a call that passes a borrow of it to a parameter that
///   [fills](Self::fills) what it reaches. From that statement on, to
///   the end of the list, the variable holds its number. So does one
///   bound to the record written out whole, which
///   [`unheld`](super::Dispatch::unheld) holds to its number.
/// - A parameter fills what it reaches when the first statement of its
///   function that names it writes the number through it, or passes it
///   on to a parameter that fills, and nothing comes before but
///   statements that run on to the next (bindings, assignments, writes
///   and calls). From that statement on what it reaches holds its
///   number.
/// - Any other parameter that is lent as an interface, or passed on
///   where one has to hold its number, [needs](Self::needs) every call
///   of its function to give it a value that does: such a variable, or
///   such a parameter of the caller. Every call of it is one the
///   program holds, since nothing else is given such a value
///   ([`Enclosed`]).
/// - Nothing writes whole a value that is such a record or has one in
///   it, and nothing moves what a reference to one reaches: the number,
///   once written, is only written again as itself, by a statement that
///   names it.
/// - Nothing reaches such a value but by its variable or a reference,
///   so that there is no other write to read ([`Enclosed`]): no address
///   is made of it, and nothing the program does not define is given
///   it.
///
/// A value reached any other way (a part of another value, a global,
/// what an owner holds, what a function returned) is not shown to hold
/// its number.
#[derive(Debug)]
pub(crate) struct Numbered<'a> {
    pub(crate) program: &'a Program,
    pub(crate) claims: &'a Claims,
    /// The records whose numbers the program goes by
    /// ([`Dispatch::made`](super::Dispatch::made)), with what is stated
    /// of each.
    pub(crate) tagged: BTreeMap<TypeId, &'a Tagged>,
    /// The interfaces those records implement, and those the program
    /// has methods of because they were stated written out, though no
    /// record is stated to implement them.
    pub(crate) interfaces: BTreeSet<TypeId>,
    /// What each global holds.
    pub(crate) globals: HashMap<&'a str, ValueType>,
    /// For each type, by its place among the program's: the interfaces
    /// of the records that hold a number which a value of the type is,
    /// or has in it.
    inside: Vec<BTreeSet<TypeId>>,
    /// The parameters, by the name of their function and their places
    /// among the function's, through which the function writes the
    /// number of the value it reaches before it does anything else with
    /// it.
    pub(crate) fills: HashMap<&'a str, BTreeSet<usize>>,
    /// The parameters, of a function or of a method by the name it is
    /// called by and their places among its parameters, that have to be
    /// given a value that holds its number: each with the interfaces it
    /// is needed for.
    pub(crate) needs: HashMap<String, BTreeMap<usize, BTreeSet<TypeId>>>,
    /// The names the program's functions and the methods of its
    /// interfaces are called by: a call of any other name is of code
    /// the program does not hold.
    pub(crate) defined: HashSet<&'a str>,
    /// The fields of each record a place names, by name, found once.
    pub(crate) offsets: super::Offsets,
}

/// The number `e` is, when it is a constant that is not negative.
fn number(e: &Expression) -> Option<u64> {
    match &e.kind {
        K::Literal(Literal::Fixed { value, .. } | Literal::Integer(value)) => value.parse().ok(),
        _ => None,
    }
}

impl<'a> Numbered<'a> {
    /// The values `program` lends as an interface that are not shown to
    /// hold their record's number, and those whose bytes are reached
    /// where no statement names the number: each by a name and its
    /// function, with the reason and the interfaces it is not shown
    /// for. Nothing where each is shown. `made` is what of the
    /// interfaces stated the program goes by: the records whose numbers
    /// it goes by, and the interfaces it has methods of because they
    /// were stated written out. `direct` pairs each method written
    /// out for one record with the function it called: where that
    /// method is no longer in the program, a call of the function
    /// stands for a call of it, which found the record by its number.
    /// What is `declined` already comes first, and the interfaces of all
    /// that is found are closed over those of the records that the next
    /// inference, where they are not made, makes an address that
    /// reaches ([`Addressed`]): each interface so added is reported by
    /// its name.
    pub(crate) fn shown(
        program: &'a Program,
        claims: &'a Claims,
        made: super::Made<'a>,
        direct: &[(String, String)],
        mut declined: Vec<Declined>,
    ) -> Vec<Declined> {
        if made.interfaces.is_empty() {
            return declined;
        }
        let tagged = made.records;
        let mut numbered = Self {
            program,
            claims,
            interfaces: made.interfaces,
            globals: program
                .globals
                .iter()
                .map(|global| (global.name.as_str(), global.value_type))
                .collect(),
            inside: Self::inside(program, &tagged),
            tagged,
            fills: HashMap::new(),
            needs: HashMap::new(),
            defined: program
                .functions
                .iter()
                .map(|f| f.name.as_str())
                .chain(program.types.iter().flat_map(|definition| {
                    let methods = match definition {
                        TypeDefinition::Interface { methods, .. } => methods.as_slice(),
                        _ => &[],
                    };
                    methods.iter().map(|m| m.function.as_str())
                }))
                .collect(),
            offsets: super::Offsets::default(),
        };
        // The top-level body is read as a function with no parameters,
        // whose variables are not its own alone.
        let body = Function {
            name: String::new(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body: program.body.clone(),
            span: Span::EMPTY,
        };
        // First that every write of a number is a statement that names
        // it, and then what those statements show: read the other way
        // round, so that what names the program's values is read after.
        let lent = numbered.lent(&body, direct);
        let enclosed = Enclosed::new(&numbered, &body);
        declined.extend(enclosed.held());
        declined.extend(lent);
        // With the interfaces of what is found, those of the records
        // that an address the next inference makes without them reaches
        // the bytes of.
        let found: BTreeSet<TypeId> = declined
            .iter()
            .flat_map(|one| one.interfaces.iter().copied())
            .collect();
        let closed = Addressed::new(&numbered, &enclosed, direct).closed(&found);
        for interface in closed.difference(&found) {
            if let Some(TypeDefinition::Interface { name, .. }) = program.definition(*interface) {
                declined.push(Self::declined(
                    "",
                    name,
                    FallbackReason::InterfaceReached,
                    BTreeSet::from([*interface]),
                ));
            }
        }
        declined
    }

    /// For each type of `program`, the interfaces of the records of
    /// `tagged` that a value of it is or has in it.
    fn inside(program: &Program, tagged: &BTreeMap<TypeId, &Tagged>) -> Vec<BTreeSet<TypeId>> {
        let mut inside: Vec<BTreeSet<TypeId>> = vec![BTreeSet::new(); program.types.len()];
        for (record, stated) in tagged {
            if let Some(of) = inside.get_mut(record.0 as usize) {
                of.insert(stated.interface);
            }
        }
        // A value has in it what its parts have: until nothing is added.
        // A type defined in terms of itself adds nothing to itself.
        loop {
            let mut grown = false;
            for (at, definition) in program.types.iter().enumerate() {
                let mut of = std::mem::take(&mut inside[at]);
                let before = of.len();
                let mut part = |ty: ValueType| {
                    if let ValueType::Aggregate(id) = ty
                        && let Some(has) = inside.get(id.0 as usize)
                    {
                        of.extend(has.iter().copied());
                    }
                };
                match definition {
                    TypeDefinition::Record { fields, .. } => {
                        fields.iter().for_each(|field| part(field.value_type));
                    }
                    TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. } => {
                        part(*element);
                    }
                    _ => {}
                }
                grown |= of.len() != before;
                inside[at] = of;
            }
            if !grown {
                return inside;
            }
        }
    }

    /// What is reported of `name` in `function`, for the interfaces
    /// `interfaces`.
    pub(crate) fn declined(
        function: &str,
        name: &str,
        reason: FallbackReason,
        interfaces: BTreeSet<TypeId>,
    ) -> Declined {
        debug_assert!(
            !name.is_empty(),
            "a value of `{function}` reported by no name"
        );
        Declined {
            fallback: Fallback {
                function: function.to_string(),
                name: name.to_string(),
                reason,
            },
            interfaces,
        }
    }

    /// Holds the parameter at `index` of what is called by `function`
    /// to be given a value that holds its number, for the interfaces
    /// `of`; whether that was not held of it for all of them before.
    fn need(&mut self, function: &str, index: usize, of: &BTreeSet<TypeId>) -> bool {
        if !self.needs.contains_key(function) {
            self.needs.insert(function.to_string(), BTreeMap::new());
        }
        let Some(needed) = self.needs.get_mut(function) else {
            return false;
        };
        let needed = needed.entry(index).or_default();
        let before = needed.len();
        needed.extend(of.iter().copied());
        needed.len() != before
    }

    /// The names each of `functions` calls, and the functions that call
    /// each name, by their places among `functions`.
    pub(super) fn calls(
        functions: &[&Function],
    ) -> (HashMap<String, Vec<usize>>, Vec<Vec<String>>) {
        let mut callers: HashMap<String, Vec<usize>> = HashMap::new();
        let mut calls: Vec<Vec<String>> = Vec::with_capacity(functions.len());
        for (at, function) in functions.iter().enumerate() {
            let mut called: HashSet<String> = HashSet::new();
            crate::names::each_statement(&function.body, &mut |statement| {
                for expression in crate::names::expressions(statement) {
                    NumberedBody::each(expression, &mut |part| {
                        if let K::Call { function, .. } = &part.kind
                            && !called.contains(function)
                        {
                            called.insert(function.clone());
                        }
                    });
                }
            });
            for name in &called {
                callers.entry(name.clone()).or_default().push(at);
            }
            calls.push(called.into_iter().collect());
        }
        (callers, calls)
    }

    /// The methods each function of `program` is for some record, by the
    /// names they are called by, with the number of parameters each
    /// takes.
    pub(super) fn methods(program: &Program) -> HashMap<&str, Vec<(&str, usize)>> {
        let mut methods: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
        for implementation in &program.implementations {
            let Some(of) = program.interface(ValueType::Aggregate(implementation.interface)) else {
                continue;
            };
            for (method, function) in of.iter().zip(&implementation.functions) {
                methods
                    .entry(function)
                    .or_default()
                    .push((&method.function, method.parameters.len()));
            }
        }
        methods
    }

    /// What the reading of each of `functions` comes after: the
    /// functions it `calls`, by their places among `functions`, and each
    /// method of an interface it calls, as one more place after those of
    /// the functions, given once for all its callers, which comes after
    /// the functions that are that method for some record (`methods`
    /// gives each such function's methods). Each call and each function
    /// that is a method is one step, however many call the method and
    /// however many records it is for.
    pub(super) fn call_graph(
        functions: &[&Function],
        calls: &[Vec<String>],
        methods: &HashMap<&str, Vec<(&str, usize)>>,
    ) -> Vec<Vec<usize>> {
        let index: HashMap<&str, usize> = functions
            .iter()
            .enumerate()
            .map(|(at, function)| (function.name.as_str(), at))
            .collect();
        let mut after: Vec<Vec<usize>> = vec![vec![]; functions.len()];
        let mut method_at: HashMap<&str, usize> = HashMap::new();
        for (function, of) in methods {
            if let Some(&at) = index.get(function) {
                for (method, _) in of {
                    let node = *method_at.entry(method).or_insert_with(|| {
                        after.push(vec![]);
                        after.len() - 1
                    });
                    after[node].push(at);
                }
            }
        }
        for (at, names) in calls.iter().enumerate() {
            after[at] = names
                .iter()
                .flat_map(|name| {
                    index
                        .get(name.as_str())
                        .into_iter()
                        .chain(method_at.get(name.as_str()))
                        .copied()
                })
                .collect();
        }
        after
    }

    /// The place of each of the first `count` places of `after`, the
    /// functions of [`call_graph`](Self::call_graph), in an order where
    /// each comes after those whose needs its reading turns on: those it
    /// comes after there, through a method it calls too, but where they
    /// call each other, as in a cycle. The order a search that follows
    /// `after` from each function in turn leaves them in, each function
    /// as the search is done with it; a method is searched from once,
    /// and has no place of its own.
    pub(super) fn callees_first(after: &[Vec<usize>], count: usize) -> Vec<usize> {
        let mut rank = vec![usize::MAX; count];
        let mut seen = vec![false; after.len()];
        let mut next = 0;
        for start in 0..count {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut stack = vec![(start, 0)];
            while let Some(top) = stack.last_mut() {
                let (at, child) = *top;
                if let Some(&callee) = after[at].get(child) {
                    top.1 += 1;
                    if !std::mem::replace(&mut seen[callee], true) {
                        stack.push((callee, 0));
                    }
                } else {
                    if at < count {
                        rank[at] = next;
                        next += 1;
                    }
                    stack.pop();
                }
            }
        }
        rank
    }

    /// Each name that is lent as an interface where it is not shown to
    /// hold its number, with its function; nothing where each is.
    fn lent(&mut self, body: &Function, direct: &[(String, String)]) -> Vec<Declined> {
        let program = self.program;
        let numbered = self;
        let mut declined = numbered.written_over(body);
        numbered.find_fills();
        if !direct.is_empty() {
            let functions: HashSet<&str> =
                program.functions.iter().map(|f| f.name.as_str()).collect();
            for (written, called) in direct {
                if !functions.contains(written.as_str())
                    && let Some(stated) = numbered.claims.dispatchers.get(written)
                    && let Some(tagged) = numbered.tagged.get(&stated.of)
                {
                    let of = BTreeSet::from([tagged.interface]);
                    numbered.need(called, 0, &of);
                }
            }
        }
        // What is needed of a parameter is needed of each parameter
        // passed on to it, and of a method's where it is needed of a
        // function that is the method for some record: until nothing is
        // added. The functions are read in an order where each comes
        // after those whose needs its reading turns on, but where they
        // call each other: each is read once, and again only where what
        // a name it calls needs has grown since, as in a cycle of calls.
        let functions: Vec<&Function> = program.functions.iter().chain([body]).collect();
        let (callers, calls) = Self::calls(&functions);
        let methods = Self::methods(program);
        let rank = Self::callees_first(
            &Self::call_graph(&functions, &calls, &methods),
            functions.len(),
        );
        let mut waiting: BTreeSet<(usize, usize)> =
            (0..functions.len()).map(|at| (rank[at], at)).collect();
        let mut queued = vec![true; functions.len()];
        let mut grown: Vec<String> = numbered.needs.keys().cloned().collect();
        loop {
            // What is needed of a name is needed of each method it is,
            // and its callers are read again.
            while let Some(name) = grown.pop() {
                for (method, count) in methods.get(name.as_str()).into_iter().flatten() {
                    // The value a method is called on was lent as the
                    // interface, and held its number there.
                    let passed: Vec<(usize, BTreeSet<TypeId>)> = numbered
                        .needs
                        .get(&name)
                        .into_iter()
                        .flat_map(|needed| needed.range(1..(*count).max(1)))
                        .map(|(index, of)| (*index, of.clone()))
                        .collect();
                    let mut more = false;
                    for (index, of) in passed {
                        more |= numbered.need(method, index, &of);
                    }
                    if more {
                        grown.push((*method).to_string());
                    }
                }
                for &caller in callers.get(name.as_str()).into_iter().flatten() {
                    if !std::mem::replace(&mut queued[caller], true) {
                        waiting.insert((rank[caller], caller));
                    }
                }
            }
            let Some((_, at)) = waiting.pop_first() else {
                break;
            };
            queued[at] = false;
            let function = functions[at];
            let mut read = NumberedBody::new(numbered, function, function.name.is_empty());
            read.run();
            let mut more = false;
            for (index, of) in read.asked {
                more |= numbered.need(&function.name, index, &of);
            }
            if more {
                grown.push(function.name.clone());
            }
        }
        // Each call is then seen to give what is needed.
        for function in program.functions.iter().chain([body]) {
            let mut read = NumberedBody::new(numbered, function, function.name.is_empty());
            read.run();
            for (name, of) in read.unshown {
                declined.push(Self::declined(
                    &function.name,
                    &name,
                    FallbackReason::Unnumbered,
                    of,
                ));
            }
        }
        // What a global is bound to lends nothing that is shown.
        let mut read = NumberedBody::new(numbered, body, true);
        read.unshown.clear();
        for global in &program.globals {
            read.expression(&global.value, &BTreeSet::new());
        }
        for (name, of) in read.unshown {
            declined.push(Self::declined("", &name, FallbackReason::Unnumbered, of));
        }
        // Every call of a function that needs is one of these: none
        // that takes such a value is called from where the call is not
        // seen ([`Enclosed`]).
        declined
    }

    /// The record that holds a number which `ty` is, with what is
    /// stated of it.
    pub(crate) fn record(&self, ty: ValueType) -> Option<(TypeId, &'a Tagged)> {
        match ty {
            ValueType::Aggregate(id) => Some((id, *self.tagged.get(&id)?)),
            _ => None,
        }
    }

    /// What a reference of type `ty` reaches.
    pub(crate) fn reached(&self, ty: ValueType) -> Option<ValueType> {
        match ty {
            ValueType::Reference(id) => match self.program.definition(id)? {
                TypeDefinition::Access { target, .. } => Some(*target),
                _ => None,
            },
            _ => None,
        }
    }

    /// The interfaces of the records that hold a number which a value
    /// of type `ty` is, or has in it.
    pub(crate) fn within(&self, ty: ValueType) -> &BTreeSet<TypeId> {
        match ty {
            ValueType::Aggregate(id) => self.inside.get(id.0 as usize).unwrap_or(&NONE),
            _ => &NONE,
        }
    }

    /// The interfaces of the records that hold a number which a
    /// reference of type `ty` reaches, or reaches a value that has in
    /// it: all of them where what it reaches is not known.
    pub(crate) fn through(&self, ty: ValueType) -> &BTreeSet<TypeId> {
        match ty {
            ValueType::Reference(_) => match self.reached(ty) {
                Some(target) => self.within(target),
                None => &self.interfaces,
            },
            _ => &NONE,
        }
    }

    /// The interface `ty` is a reference to.
    pub(crate) fn lent_as(&self, ty: ValueType) -> Option<TypeId> {
        match self.reached(ty)? {
            ValueType::Aggregate(id) => matches!(
                self.program.definition(id),
                Some(TypeDefinition::Interface { .. })
            )
            .then_some(id),
            _ => None,
        }
    }

    /// What the variable `name` holds, where `types` are those of the
    /// names its function binds: a name the function does not bind is
    /// a global's. Nothing where it is not known.
    pub(crate) fn named(
        &self,
        types: &BTreeMap<String, Option<ValueType>>,
        name: &str,
    ) -> Option<ValueType> {
        match types.get(name) {
            Some(ty) => *ty,
            None => self.globals.get(name).copied(),
        }
    }

    /// The type of `place` where each name has the type `types` gives
    /// it; nothing where it is not known.
    pub(crate) fn place_type(
        &self,
        types: &BTreeMap<String, Option<ValueType>>,
        place: &Place,
    ) -> Option<ValueType> {
        let mut ty = self.named(types, &place.root)?;
        for step in &place.path {
            let (id, definition) = match (step, ty) {
                (Projection::Target, _) => {
                    ty = self.reached(ty)?;
                    continue;
                }
                (_, ValueType::Aggregate(id)) => (id, self.program.definition(id)?),
                _ => return None,
            };
            ty = match (definition, step) {
                (TypeDefinition::Record { .. }, Projection::Field(name)) => {
                    self.offsets.field_type(self.program, id, name)?
                }
                (
                    TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. },
                    Projection::Index(_),
                ) => *element,
                _ => return None,
            };
        }
        Some(ty)
    }

    /// The types of the names `function` binds: a name bound to values
    /// of two types has none, a global of the name being one more that
    /// it is bound to. What it does not bind is read by
    /// [`named`](Self::named).
    pub(crate) fn types(&self, function: &Function) -> BTreeMap<String, Option<ValueType>> {
        let mut types: BTreeMap<String, Option<ValueType>> = BTreeMap::new();
        let mut bind = |name: &str, ty: Option<ValueType>| {
            let ty = ty.filter(|ty| self.globals.get(name).is_none_or(|global| global == ty));
            types
                .entry(name.to_string())
                .and_modify(|known| {
                    if *known != ty {
                        *known = None;
                    }
                })
                .or_insert(ty);
        };
        for parameter in &function.parameters {
            bind(&parameter.name, Some(parameter.value_type));
        }
        crate::names::each_statement(&function.body, &mut |statement| match statement {
            Statement::Let {
                name, value_type, ..
            } => bind(name, *value_type),
            Statement::ForEach { name, .. } => bind(name, None),
            Statement::Try { handlers, .. } => {
                for handler in handlers {
                    if let Some(name) = &handler.name {
                        bind(name, None);
                    }
                }
            }
            _ => {}
        });
        types
    }

    /// Each name through which a value that is, or has in it, a record
    /// that holds a number is written whole, or what a reference to one
    /// reaches is moved, with its function: the number is then not
    /// known to stay.
    fn written_over(&self, body: &Function) -> Vec<Declined> {
        let mut declined = vec![];
        for function in self.program.functions.iter().chain([body]) {
            let types = self.types(function);
            // A place whose type is not known may be such a value.
            let whole = |place: &Place| match self.place_type(&types, place) {
                Some(ty) => self.within(ty),
                None => &self.interfaces,
            };
            let named = |name: &String| match self.named(&types, name) {
                Some(ty) => self.within(ty),
                None => &self.interfaces,
            };
            let mut over = |name: &String, of: &BTreeSet<TypeId>| {
                if !of.is_empty() {
                    declined.push(Self::declined(
                        &function.name,
                        name,
                        FallbackReason::Unnumbered,
                        of.clone(),
                    ));
                }
            };
            crate::names::each_statement(&function.body, &mut |statement| {
                match statement {
                    Statement::Set { place, .. } => over(&place.root, whole(place)),
                    Statement::Assign { name, .. } => over(name, named(name)),
                    _ => {}
                }
                for expression in crate::names::expressions(statement) {
                    NumberedBody::each(expression, &mut |part| match &part.kind {
                        K::Assign { name, .. } => over(name, named(name)),
                        K::Move { place } | K::Resize { place, .. } => {
                            let through = match self.named(&types, &place.root) {
                                Some(ty) => self.through(ty),
                                None => &self.interfaces,
                            };
                            over(&place.root, through);
                        }
                        _ => {}
                    });
                }
            });
        }
        declined
    }

    /// Finds the parameters that fill what they reach: the least set
    /// in which each is seen to, by its own write or by a call of one
    /// already in it. Each function is read once: a parameter passed on
    /// waits for the one it is passed to.
    fn find_fills(&mut self) {
        let program = self.program;
        let mut waiting: HashMap<(&'a str, usize), Vec<(&'a str, usize)>> = HashMap::new();
        let mut filled: Vec<(&'a str, usize)> = vec![];
        for function in &program.functions {
            for index in 0..function.parameters.len() {
                let parameter = (function.name.as_str(), index);
                match self.fills_through(function, index) {
                    Some(None) => filled.push(parameter),
                    Some(Some(passed)) => waiting.entry(passed).or_default().push(parameter),
                    None => {}
                }
            }
        }
        while let Some((function, index)) = filled.pop() {
            if self.fills.entry(function).or_default().insert(index) {
                filled.extend(waiting.remove(&(function, index)).into_iter().flatten());
            }
        }
    }

    /// Whether the parameter at `index` of `function` fills what it
    /// reaches.
    pub(crate) fn filling(&self, function: &str, index: usize) -> bool {
        self.fills
            .get(function)
            .is_some_and(|fills| fills.contains(&index))
    }

    /// Whether the first statement of `function` that names its
    /// parameter at `index` writes the number of the record the
    /// parameter reaches through it (`Some(None)`), or passes it on to
    /// a parameter, which fills where that one does (`Some` of it),
    /// with only statements that run on to the next before it:
    /// bindings, assignments, writes and calls.
    fn fills_through(
        &self,
        function: &'a Function,
        index: usize,
    ) -> Option<Option<(&'a str, usize)>> {
        let parameter = &function.parameters[index];
        let (_, tagged) = self
            .reached(parameter.value_type)
            .and_then(|target| self.record(target))?;
        for statement in &function.body {
            if NumberedBody::uses(statement, &parameter.name) == 0 {
                // What runs on to the next statement, or not at all.
                if matches!(
                    statement,
                    Statement::Let { .. }
                        | Statement::Assign { .. }
                        | Statement::Set { .. }
                        | Statement::Store { .. }
                        | Statement::Evaluate { .. }
                ) {
                    continue;
                }
                return None;
            }
            return Self::fill(statement, &parameter.name, true, tagged);
        }
        None
    }

    /// Whether `statement` gives the value `name` is (or, `through` a
    /// reference, reaches) its number, `tagged`, and names it for
    /// nothing else.
    pub(crate) fn fills_here(
        &self,
        statement: &Statement,
        name: &str,
        through: bool,
        tagged: &Tagged,
    ) -> bool {
        match Self::fill(statement, name, through, tagged) {
            Some(None) => true,
            Some(Some((callee, at))) => self.filling(callee, at),
            None => false,
        }
    }

    /// Whether `statement` writes the number `tagged` to the value
    /// `name` is (or, `through` a reference, reaches) and names it for
    /// nothing else (`Some(None)`), or passes it, and names it for
    /// nothing else, to the parameter of a call: `Some` of the
    /// function called and where the parameter is among its own, which
    /// gives the value its number where it fills what it reaches.
    fn fill<'s>(
        statement: &'s Statement,
        name: &str,
        through: bool,
        tagged: &Tagged,
    ) -> Option<Option<(&'s str, usize)>> {
        if NumberedBody::uses(statement, name) != 1 {
            return None;
        }
        match statement {
            Statement::Set { place, value, .. } => {
                let field = match (through, place.path.as_slice()) {
                    (true, [Projection::Target, Projection::Field(field)])
                    | (false, [Projection::Field(field)]) => field,
                    _ => return None,
                };
                (place.root == name && *field == tagged.field && number(value) == Some(tagged.tag))
                    .then_some(None)
            }
            Statement::Evaluate { value } => {
                let K::Call {
                    function: callee,
                    arguments,
                } = &value.kind
                else {
                    return None;
                };
                let at = arguments.iter().position(|argument| match &argument.kind {
                    K::Name(other) => through && other == name,
                    K::Borrow { place, .. } => {
                        place.root == name
                            && match place.path.as_slice() {
                                [] => !through,
                                [Projection::Target] => through,
                                _ => false,
                            }
                    }
                    _ => false,
                })?;
                Some(Some((callee.as_str(), at)))
            }
            _ => None,
        }
    }
}
