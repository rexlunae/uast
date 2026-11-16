use super::{
    ArgumentSource, CallSite, Candidate, CandidateKind, FunctionFacts, PointerUse, ReturnSource,
    children, is_null, offset_of, overlaps, place_type, reordered, within,
};
use crate::{
    Claims, Expression, ExpressionKind as K, FallbackReason, Function, Literal, MemoryRole, Place,
    Program, Projection, Statement, ValueType,
};
use std::collections::{BTreeSet, HashSet};

/// Finds one function's candidate pointers and every use it makes of them.
pub(crate) struct Scanner<'a> {
    pub(crate) program: &'a Program,
    pub(crate) index: usize,
    pub(crate) function: &'a Function,
    pub(crate) defined: &'a HashSet<&'a str>,
    pub(crate) facts: FunctionFacts,
    pub(crate) candidates: &'a mut Vec<Candidate>,
    pub(crate) calls: Vec<CallSite>,
    /// Variables whose address is used other than by a candidate.
    pub(crate) shared: BTreeSet<String>,
    /// The candidates a comparison has found not null where the walk is.
    pub(crate) checked: Vec<usize>,
    /// The functions called by a body that is not looked into.
    pub(crate) unknown_calls: Vec<String>,
    pub(crate) claims: &'a Claims,
    /// Whether the function has a place a jump may come to.
    pub(crate) labels: bool,
}

impl Scanner<'_> {
    /// Counts the bindings, makes the parameters candidates, then walks the
    /// body.
    pub(crate) fn run(&mut self, claims: &Claims, addressed: &HashSet<String>) {
        let function = self.function;
        let mut assigned = HashSet::new();
        for parameter in &function.parameters {
            *self.facts.bound.entry(parameter.name.clone()).or_default() += 1;
            self.facts
                .types
                .insert(parameter.name.clone(), parameter.value_type);
        }
        crate::names::each_statement(&function.body, &mut |statement| {
            match statement {
                Statement::Let {
                    name, value_type, ..
                } => {
                    *self.facts.bound.entry(name.clone()).or_default() += 1;
                    if let Some(ty) = value_type {
                        self.facts.types.insert(name.clone(), *ty);
                    }
                }
                Statement::Assign { name, .. } => {
                    assigned.insert(name.clone());
                }
                Statement::Label { .. } => self.labels = true,
                Statement::ForEach { .. }
                | Statement::Try { .. }
                | Statement::Raise { .. }
                | Statement::Remove { .. }
                | Statement::Spread { .. }
                | Statement::Unbind { .. }
                | Statement::Push { .. } => self.facts.dynamic = true,
                _ => {}
            }
            for expression in crate::names::expressions(statement) {
                crate::names::each(expression, &mut |e| {
                    if matches!(
                        e.kind,
                        K::Map { .. }
                            | K::Tuple { .. }
                            | K::Function { .. }
                            | K::Invoke { .. }
                            | K::Conditional { .. }
                            | K::Slice { .. }
                            | K::Import { .. }
                            | K::Namespace { .. }
                            | K::Class { .. }
                            | K::Bound { .. }
                            | K::Assign { .. }
                            | K::New { .. }
                            | K::Sequence { .. }
                            | K::Length { .. }
                    ) {
                        self.facts.dynamic = true;
                    }
                });
            }
        });
        // A name the function binds that a variable outside it has too
        // stands for either, by where it is read: it is not one variable.
        let outside = self
            .program
            .globals
            .iter()
            .map(|g| &g.name)
            .chain(self.program.declarations.iter().map(|d| &d.name));
        for name in outside {
            if let Some(count) = self.facts.bound.get_mut(name) {
                *count += 1;
            }
        }
        let claimed = claims.targets.get(&function.name);
        for (index, parameter) in function.parameters.iter().enumerate() {
            if parameter.value_type != ValueType::Pointer {
                continue;
            }
            let target = claimed
                .and_then(|targets| targets.get(index).copied().flatten())
                .filter(|target| self.program.layout(*target).is_some());
            let dead = if self.facts.dynamic {
                Some(FallbackReason::Escapes)
            } else if target.is_none() {
                Some(FallbackReason::NoTarget)
            } else if !self.facts.bound_once(&parameter.name) {
                Some(FallbackReason::Rebound)
            } else if assigned.contains(&parameter.name) {
                Some(FallbackReason::Assigned)
            } else if addressed.contains(&function.name) {
                Some(FallbackReason::FunctionAddressed)
            } else {
                None
            };
            self.facts
                .origins
                .insert(parameter.name.clone(), (self.candidates.len(), 0));
            self.candidates.push(Candidate {
                function: self.index,
                name: parameter.name.clone(),
                kind: CandidateKind::Parameter { index },
                target,
                uses: vec![],
                dead,
                leaks: self.facts.dynamic || !self.facts.bound_once(&parameter.name),
                base: 0,
                mutable: false,
                nullable: false,
                takes: false,
            });
        }
        if !self.facts.dynamic {
            self.block(&function.body, &assigned);
            return;
        }
        crate::names::each_statement(&function.body, &mut |statement| {
            for expression in crate::names::expressions(statement) {
                crate::names::each(expression, &mut |part| {
                    if let K::Call { function, .. } = &part.kind {
                        self.unknown_calls.push(function.clone());
                    }
                });
            }
        });
    }

    fn note(&mut self, candidate: usize, pointer_use: PointerUse) {
        self.candidates[candidate].uses.push(pointer_use);
    }

    fn block(&mut self, body: &[Statement], assigned: &HashSet<String>) {
        // The candidates found not null for the rest of this block.
        let mut settled = 0;
        for statement in body {
            match statement {
                Statement::Let { name, value, .. } => {
                    if !self.binds_candidate(name, value, assigned) {
                        self.expression(value);
                    }
                }
                Statement::Return { value } => {
                    let owner = self
                        .facts
                        .origin(value)
                        .filter(|(candidate, offset)| {
                            *offset == 0 && self.candidates[*candidate].kind.is_owner()
                        })
                        .map(|(candidate, _)| candidate);
                    let source = match owner {
                        Some(candidate) => {
                            self.note(candidate, PointerUse::Returned);
                            ReturnSource::Owner(candidate)
                        }
                        None if is_null(value) => ReturnSource::Null,
                        None => {
                            self.expression(value);
                            ReturnSource::Other
                        }
                    };
                    self.facts.returns.push(source);
                }
                Statement::Evaluate { value } if self.released(value).is_some() => {
                    if let Some(candidate) = self.released(value) {
                        self.note(candidate, PointerUse::Release);
                    }
                }
                Statement::Assign { name, value, .. } => {
                    if let Some((candidate, _)) = self.facts.origins.get(name).copied() {
                        self.note(candidate, PointerUse::Assigned);
                    }
                    self.expression(value);
                }
                Statement::Set { place, value, .. } => {
                    self.place(place);
                    self.expression(value);
                }
                Statement::Store {
                    address,
                    value,
                    order,
                } => {
                    match self.facts.origin(address) {
                        Some((candidate, _)) if reordered(*order) => {
                            self.note(candidate, PointerUse::Reordered);
                        }
                        Some((candidate, offset)) => {
                            let value_type = self.facts.type_of(self.program, value);
                            self.note(candidate, PointerUse::Write { offset, value_type });
                        }
                        None => self.expression(address),
                    }
                    self.expression(value);
                }
                Statement::If {
                    condition,
                    then_body,
                    else_body,
                } => {
                    self.expression(condition);
                    // A candidate is never assigned, so what the
                    // comparison found holds throughout the branch.
                    let tested = self
                        .facts
                        .null_test(condition)
                        .map(|(candidate, null)| (candidate, !null));
                    for (body, present) in [(then_body, true), (else_body, false)] {
                        let known = tested.filter(|(_, not_null)| *not_null == present);
                        if let Some((candidate, _)) = known {
                            self.checked.push(candidate);
                        }
                        self.block(body, assigned);
                        if known.is_some() {
                            self.checked.pop();
                        }
                    }
                    // Where the branch taken when it is null always leaves
                    // the block, what follows runs only when it is not. A
                    // jump to a label could come in past the test.
                    if let Some((candidate, not_null)) = tested
                        && !self.labels
                    {
                        let absent = if not_null { else_body } else { then_body };
                        if matches!(
                            absent.last(),
                            Some(
                                Statement::Return { .. }
                                    | Statement::Break { .. }
                                    | Statement::Continue { .. }
                            )
                        ) {
                            self.checked.push(candidate);
                            settled += 1;
                        }
                    }
                }
                other => {
                    for expression in crate::names::expressions(other) {
                        self.expression(expression);
                    }
                    for inner in crate::names::bodies(other) {
                        self.block(inner, assigned);
                    }
                }
            }
        }
        self.checked.truncate(self.checked.len() - settled);
    }

    /// Whether the binding of `name` to `value` makes it a candidate, or a
    /// pointer a constant number of bytes on from one.
    fn binds_candidate(
        &mut self,
        name: &str,
        value: &Expression,
        assigned: &HashSet<String>,
    ) -> bool {
        if !self.facts.bound_once(name) || assigned.contains(name) {
            return false;
        }
        if let K::Address(place) = &value.kind {
            if self.facts.origins.contains_key(&place.root) {
                return false;
            }
            let literal = place.path.iter().all(|step| match step {
                Projection::Field(_) => true,
                Projection::Index(index) => {
                    matches!(index.kind, K::Literal(Literal::Fixed { .. }))
                }
                Projection::Target => false,
            });
            let target = self
                .facts
                .types
                .get(&place.root)
                .filter(|_| self.facts.bound_once(&place.root))
                .and_then(|root| place_type(self.program, *root, &place.path))
                .filter(|target| self.program.layout(*target).is_some());
            let base = self
                .facts
                .types
                .get(&place.root)
                .and_then(|root| offset_of(self.program, *root, &place.path));
            let (true, Some(_), Some(base)) = (literal, target, base) else {
                return false;
            };
            // A part of a record whose fields overlap is reached through
            // the record's other fields too, so nothing reaches it alone.
            let overlapping = self
                .facts
                .types
                .get(&place.root)
                .is_some_and(|root| overlaps(self.program, *root, &place.path));
            // The address one past the end of an array is an address and
            // reaches no element.
            let outside = self
                .facts
                .types
                .get(&place.root)
                .is_some_and(|root| !within(self.program, *root, &place.path));
            self.facts
                .origins
                .insert(name.to_string(), (self.candidates.len(), 0));
            self.candidates.push(Candidate {
                function: self.index,
                name: name.to_string(),
                kind: CandidateKind::Local {
                    place: place.clone(),
                },
                target,
                uses: vec![],
                dead: if overlapping {
                    Some(FallbackReason::Overlapping)
                } else if outside {
                    Some(FallbackReason::OutsideTarget)
                } else {
                    None
                },
                leaks: false,
                base,
                mutable: false,
                nullable: false,
                takes: false,
            });
            return true;
        }
        if let Some((target, giver)) = self.allocated(name, value) {
            if giver.is_some() {
                // The call is a call like any other, too.
                self.expression(value);
            }
            self.facts
                .origins
                .insert(name.to_string(), (self.candidates.len(), 0));
            self.candidates.push(Candidate {
                function: self.index,
                name: name.to_string(),
                kind: CandidateKind::Owner { giver },
                target: Some(target),
                uses: vec![],
                dead: None,
                leaks: false,
                base: 0,
                mutable: true,
                nullable: false,
                takes: false,
            });
            return true;
        }
        if self.facts.types.get(name) == Some(&ValueType::Pointer)
            && let Some(origin) = self.facts.origin(value)
        {
            self.facts.origins.insert(name.to_string(), origin);
            return true;
        }
        false
    }

    /// What `name`, bound to `value`, is declared to point at, when `value`
    /// is a call of a function that allocates, for exactly the bytes of one
    /// such value.
    fn allocated(&self, name: &str, value: &Expression) -> Option<(ValueType, Option<String>)> {
        let K::Call {
            function,
            arguments,
        } = &value.kind
        else {
            return None;
        };
        let declared = || {
            self.claims
                .locals
                .get(&self.function.name)?
                .get(name)
                .filter(|_| self.facts.types.get(name) == Some(&ValueType::Pointer))
                .copied()
        };
        if self.defined.contains(function.as_str()) {
            // A function of the program that returns an address may be
            // returning an owner; whether it is is found with the rest.
            let returns = self
                .program
                .functions
                .iter()
                .find(|f| f.name == *function)?
                .return_type;
            let target = declared().filter(|_| returns == ValueType::Pointer)?;
            self.program.layout(target)?;
            return Some((target, Some(function.clone())));
        }
        let constant = |index: usize| -> Option<u64> {
            let mut argument = arguments.get(index)?;
            while let K::Convert { value, .. } = &argument.kind {
                argument = value;
            }
            match &argument.kind {
                K::Literal(Literal::Fixed { value, .. }) => value.parse().ok(),
                _ => None,
            }
        };
        let bytes = match self.claims.roles.get(function)? {
            MemoryRole::Allocates { size } => constant(*size)?,
            MemoryRole::AllocatesZeroed { count, size } => {
                constant(*count)?.checked_mul(constant(*size)?)?
            }
            MemoryRole::Releases { .. } => return None,
        };
        // The rewrite replaces the call with a new value written field by
        // field, so no argument is evaluated at all: an argument that
        // does something would lose its effect. Only a literal may be
        // dropped.
        if !arguments.iter().all(literal) {
            return None;
        }
        let target = declared()?;
        (self.program.layout(target)?.size == bytes && bytes > 0).then_some((target, None))
    }

    /// The owner `value` releases, when it is a call of a function that
    /// releases, given the owner itself.
    fn released(&self, value: &Expression) -> Option<usize> {
        let K::Call {
            function,
            arguments,
        } = &value.kind
        else {
            return None;
        };
        if self.defined.contains(function.as_str()) {
            return None;
        }
        let Some(MemoryRole::Releases { pointer }) = self.claims.roles.get(function) else {
            return None;
        };
        let (candidate, offset) = self.facts.origin(arguments.get(*pointer)?)?;
        let local = matches!(self.candidates[candidate].kind, CandidateKind::Local { .. });
        (offset == 0 && !local).then_some(candidate)
    }

    /// A place written or borrowed: its root is used, and its indices read.
    fn place(&mut self, place: &Place) {
        if let Some((candidate, _)) = self.facts.origins.get(&place.root).copied() {
            self.note(candidate, PointerUse::Escape);
        }
        for index in crate::names::indices(place) {
            self.expression(index);
        }
    }

    fn expression(&mut self, e: &Expression) {
        match &e.kind {
            K::Name(name) => {
                if let Some((candidate, _)) = self.facts.origins.get(name).copied() {
                    self.note(candidate, PointerUse::Escape);
                }
            }
            K::Load {
                value_type,
                address,
                order,
            } => match self.facts.origin(address) {
                Some((candidate, _)) if reordered(*order) => {
                    self.note(candidate, PointerUse::Reordered)
                }
                Some((candidate, offset)) => self.note(
                    candidate,
                    PointerUse::Read {
                        offset,
                        value_type: *value_type,
                    },
                ),
                None => self.expression(address),
            },
            K::Call {
                function,
                arguments,
            } => {
                *self.facts.called.entry(function.clone()).or_default() += 1;
                let defined = self.defined.contains(function.as_str());
                let mut sources = vec![];
                let mut mentions = vec![];
                for (index, argument) in arguments.iter().enumerate() {
                    let mut named = BTreeSet::new();
                    crate::names::each(argument, &mut |part| match &part.kind {
                        K::Name(name) => {
                            named.insert(name.clone());
                        }
                        K::Address(place) | K::Borrow { place, .. } => {
                            named.insert(place.root.clone());
                        }
                        _ => {}
                    });
                    mentions.push(named);
                    match self.facts.origin(argument) {
                        Some((candidate, offset)) if defined => {
                            self.note(
                                candidate,
                                PointerUse::Pass {
                                    callee: function.clone(),
                                    index,
                                    offset,
                                    checked: self.checked.contains(&candidate),
                                },
                            );
                            sources.push(ArgumentSource::Candidate { candidate, offset });
                        }
                        _ if is_null(argument) => sources.push(ArgumentSource::Null),
                        _ => {
                            self.expression(argument);
                            sources.push(ArgumentSource::Other);
                        }
                    }
                }
                if defined {
                    self.calls.push(CallSite {
                        callee: function.clone(),
                        sources,
                        mentions,
                    });
                }
            }
            K::Binary { .. } if self.facts.null_test(e).is_some() => {
                if let Some((candidate, _)) = self.facts.null_test(e) {
                    self.note(candidate, PointerUse::NullTest);
                }
            }
            K::Address(place) | K::Borrow { place, .. } => {
                self.shared.insert(place.root.clone());
                self.place(place);
            }
            _ => {
                for child in children(e) {
                    self.expression(child);
                }
            }
        }
    }
}

/// Whether `e` is a literal, or a literal converted to another type, so
/// that evaluating it does nothing but make a value.
fn literal(e: &Expression) -> bool {
    match &e.kind {
        K::Literal(_) => true,
        K::Convert { value, .. } => literal(value),
        _ => false,
    }
}
