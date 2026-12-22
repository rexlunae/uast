use super::slots::{Owning, allocated_bytes, allocated_run, resized, slot_at, slot_read, stored};
use super::{
    ArgumentSource, CallSite, Candidate, CandidateKind, Constant, FunctionFacts, PointerUse,
    ReturnSource, children, is_null, offset_of, overlaps, place_type, reordered, within,
};
use crate::{
    Claims, Expression, ExpressionKind as K, FallbackReason, Function, Literal, MemoryRole, Place,
    Program, Projection, Statement, ValueType,
};
use std::collections::{BTreeSet, HashSet};

/// Finds one function's candidate pointers and every use it makes of them.
pub(crate) struct Scanner<'a> {
    pub(crate) program: &'a Program,
    /// Where the fields of each record reached lie.
    pub(crate) offsets: &'a super::Offsets,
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
    /// The fields taken to own what they hold.
    pub(crate) owning: &'a Owning,
    /// The program's constant text.
    pub(crate) constants: &'a [Constant],
    /// Which types hold an owner, read once.
    pub(crate) owners: &'a crate::Owners,
    /// The functions taken to lend a part of what a parameter reaches.
    pub(crate) lending: &'a super::Lendings,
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
                // A variable given back its own memory, resized, holds
                // one allocation throughout.
                Statement::Assign { name, value, .. } => {
                    if self.resizes(name, value).is_none() {
                        assigned.insert(name.clone());
                    }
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
        // Each name it binds is looked up among the program's, read once.
        let global = std::rc::Rc::clone(&self.facts.global);
        for (name, count) in &mut self.facts.bound {
            if global.held(name).is_some() || global.declared(name).is_some() {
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
                // An interface is reached too, though it has no bytes
                // of its own.
                .filter(|target| {
                    self.offsets.size(self.program, *target).is_some()
                        || self.program.interface(*target).is_some()
                });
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
                several: false,
                spans: None,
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
                    let origin = self.facts.origins.get(name).copied();
                    let bytes = self.resizes(name, value).filter(|_| {
                        !assigned.contains(name)
                            && origin.is_some_and(|(candidate, offset)| {
                                offset == 0 && self.candidates[candidate].name == *name
                            })
                    });
                    match (origin, bytes) {
                        (Some((candidate, _)), Some(bytes)) => {
                            self.note(candidate, PointerUse::Resize);
                            self.expression(bytes);
                        }
                        (Some((candidate, _)), None) => {
                            self.note(candidate, PointerUse::Assigned);
                            self.expression(value);
                        }
                        (None, _) => self.expression(value),
                    }
                }
                Statement::Set { place, value, .. } => {
                    self.place(place);
                    if !self.keeps(statement) {
                        self.expression(value);
                    }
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
                        None if !reordered(*order)
                            && self.element_write(
                                address,
                                self.facts.type_of(self.program, value),
                            ) => {}
                        None => {
                            self.through(address);
                            self.expression(address)
                        }
                    }
                    if !self.keeps(statement) {
                        self.expression(value);
                    }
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
                Projection::Field(_) | Projection::TupleIndex(_) => true,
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
                .and_then(|root| place_type(self.program, self.offsets, *root, &place.path))
                // An interface is reached too, though it has no bytes
                // of its own.
                .filter(|target| {
                    self.offsets.size(self.program, *target).is_some()
                        || self.program.interface(*target).is_some()
                });
            let base = self
                .facts
                .types
                .get(&place.root)
                .and_then(|root| offset_of(self.program, self.offsets, *root, &place.path));
            let (true, Some(_), Some(base)) = (literal, target, base) else {
                return false;
            };
            // A part of a record whose fields overlap is reached through
            // the record's other fields too, so nothing reaches it alone.
            let overlapping = self
                .facts
                .types
                .get(&place.root)
                .is_some_and(|root| overlaps(self.program, self.offsets, *root, &place.path));
            // The address one past the end of an array is an address and
            // reaches no element.
            let outside = self
                .facts
                .types
                .get(&place.root)
                .is_some_and(|root| !within(self.program, self.offsets, *root, &place.path));
            let spans = self.spans(place, target);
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
                several: false,
                spans,
            });
            return true;
        }
        // What a function that lends gives: a borrow of what the call's
        // argument there reaches.
        if self.facts.types.get(name) == Some(&ValueType::Pointer)
            && let K::Call { function, .. } = &value.kind
            && let Some(lending) = self.lending.get(function)
        {
            self.expression(value);
            self.facts
                .origins
                .insert(name.to_string(), (self.candidates.len(), 0));
            self.candidates.push(Candidate {
                function: self.index,
                name: name.to_string(),
                kind: CandidateKind::Lent {
                    lender: function.clone(),
                    index: lending.index,
                },
                target: Some(lending.target),
                uses: vec![],
                dead: None,
                leaks: false,
                base: 0,
                mutable: false,
                nullable: false,
                takes: false,
                several: false,
                spans: None,
            });
            return true;
        }
        if let Some((target, giver, several)) = self.allocated(name, value) {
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
                several,
                spans: None,
            });
            return true;
        }
        if self.facts.types.get(name) == Some(&ValueType::Pointer)
            && let Some(origin) = self.facts.origin(value)
        {
            self.facts.origins.insert(name.to_string(), origin);
            return true;
        }
        // The address of an element at an index that is not a constant:
        // the variable stands for the index from here on.
        if self.facts.types.get(name) == Some(&ValueType::Pointer)
            && let Some(element) = self.facts.indexed(self.program, value)
            && !matches!(&element.index.kind, K::Name(n) if self.facts.walked.contains_key(n))
        {
            self.expression(&element.index);
            self.note(
                element.candidate,
                PointerUse::Walked {
                    scale: element.scale,
                    offset: element.offset,
                },
            );
            self.facts.walked.insert(
                name.to_string(),
                (element.candidate, element.scale, element.offset),
            );
            return true;
        }
        false
    }

    /// The array `place`, of type `target`, is or is the first element
    /// of, with the type of its elements.
    fn spans(&self, place: &Place, target: Option<ValueType>) -> Option<(Place, ValueType)> {
        let element_of = |ty: ValueType| match ty {
            ValueType::Aggregate(id) => match self.program.definition(id)? {
                crate::TypeDefinition::Array { element, .. } => Some(*element),
                _ => None,
            },
            _ => None,
        };
        let target = target?;
        if let Some(element) = element_of(target) {
            return Some((place.clone(), element));
        }
        let (last, before) = place.path.split_last()?;
        let first = matches!(
            last,
            Projection::Index(index)
                if matches!(&index.kind, K::Literal(Literal::Fixed { value, .. }) if value == "0")
        );
        let root = *self.facts.types.get(&place.root)?;
        let array = place_type(self.program, self.offsets, root, before)?;
        (first && element_of(array) == Some(target)).then(|| {
            (
                Place {
                    root: place.root.clone(),
                    path: before.to_vec(),
                },
                target,
            )
        })
    }

    /// Notes the store of a `value_type` at `address` of the candidate
    /// whose run it is an element of, when it is one at an index that is
    /// not a constant.
    fn element_write(&mut self, address: &Expression, value_type: Option<ValueType>) -> bool {
        let Some(element) = self.facts.indexed(self.program, address) else {
            return false;
        };
        if !matches!(&element.index.kind, K::Name(n) if self.facts.walked.contains_key(n)) {
            self.expression(&element.index);
        }
        let (scale, offset) = (element.scale, element.offset);
        self.note(
            element.candidate,
            PointerUse::ElementWrite {
                scale,
                offset,
                value_type,
            },
        );
        true
    }

    /// What `name`, bound to `value`, is declared to point at, when `value`
    /// is a call of a function that allocates: for exactly the bytes of one
    /// such value, or (the last part true) for a count of them the call
    /// computes; or a call of a function of the program, named, that may
    /// give an owner.
    fn allocated(
        &self,
        name: &str,
        value: &Expression,
    ) -> Option<(ValueType, Option<String>, bool)> {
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
            let returns = self.facts.global.call(function)?;
            let target = declared().filter(|_| returns == ValueType::Pointer)?;
            self.offsets.size(self.program, target)?;
            return Some((target, Some(function.clone()), false));
        }
        let target = declared()?;
        let size = self.offsets.size(self.program, target)?;
        if size == 0 {
            return None;
        }
        if allocated_bytes(&self.claims.roles, function, arguments) == Some(size) {
            return Some((target, None, false));
        }
        // Any other number of bytes is room for a run of them. One whose
        // elements hold owners is not followed.
        allocated_run(&self.claims.roles, function, arguments)
            .filter(|_| !self.owners.holds_owner(target))
            .map(|_| (target, None, true))
    }

    /// The constant text `e` is the address of, when it is the address of
    /// one that no variable of the function hides.
    fn constant(&self, e: &Expression) -> Option<usize> {
        let K::Address(Place { root, path }) = &e.kind else {
            return None;
        };
        if !path.is_empty() || self.facts.bound.contains_key(root) {
            return None;
        }
        self.constants.iter().position(|c| c.name == *root)
    }

    /// Whether the argument at `index` of a call of `function` is what a
    /// function the program does not define measures to its first zero,
    /// giving a fixed integer, its other arguments being literals.
    fn measures(&self, function: &str, index: usize, arguments: &[Expression]) -> bool {
        !self.defined.contains(function)
            && arguments
                .iter()
                .enumerate()
                .all(|(at, argument)| at == index || super::slots::literal(argument))
            && matches!(
                self.claims.roles.get(function),
                Some(MemoryRole::Measures { pointer }) if *pointer == index
            )
            && matches!(
                self.facts.global.declared(function),
                Some(ValueType::Fixed { .. })
            )
    }

    /// The argument that says how many bytes, when `value` is a call of a
    /// function that resizes, given the variable `name` itself.
    fn resizes<'e>(&self, name: &str, value: &'e Expression) -> Option<&'e Expression> {
        let K::Call { function, .. } = &value.kind else {
            return None;
        };
        if self.defined.contains(function.as_str()) {
            return None;
        }
        resized(&self.claims.roles, name, value).map(|(_, bytes)| bytes)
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

    /// Whether `statement` moves an owner into a field that owns what it
    /// holds, which is then noted of the owner.
    fn keeps(&mut self, statement: &Statement) -> bool {
        let kept = stored(
            self.program,
            self.offsets,
            self.candidates,
            &self.facts,
            self.owning,
            statement,
        );
        match kept {
            Some((candidate, (record, field), through)) => {
                self.note(
                    candidate,
                    PointerUse::Kept {
                        record,
                        field,
                        through,
                    },
                );
                true
            }
            None => false,
        }
    }

    /// Notes of the candidate a field is reached through that what the
    /// field owns is written, or ended, at `address`, a constant number of
    /// bytes on from what the field holds: only what may write the record
    /// may write what the record owns.
    fn through(&mut self, address: &Expression) {
        let mut held = address;
        while let K::Binary {
            op: crate::BinaryOp::Add,
            left,
            right,
        } = &held.kind
        {
            if !matches!(right.kind, K::Literal(Literal::Fixed { .. })) {
                return;
            }
            held = left;
        }
        let K::Load {
            value_type: ValueType::Pointer,
            address: field,
            ..
        } = &held.kind
        else {
            return;
        };
        if let Some((candidate, offset, part)) = slot_at(
            self.program,
            self.offsets,
            self.candidates,
            &self.facts,
            field,
        ) && self.owning.contains_key(&part)
        {
            self.note(
                candidate,
                PointerUse::Write {
                    offset,
                    value_type: Some(ValueType::Pointer),
                },
            );
        }
    }

    /// A place written or borrowed: its root is used, and its indices read.
    fn place(&mut self, place: &Place) {
        if let Some((candidate, _)) = self.facts.origins.get(&place.root).copied() {
            self.note(candidate, PointerUse::Escape);
        }
        if let Some((candidate, _, _)) = self.facts.walked.get(&place.root).copied() {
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
                // The address an index stands for, used as an address.
                if let Some((candidate, _, _)) = self.facts.walked.get(name).copied() {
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
                None => {
                    let read = (!reordered(*order))
                        .then(|| self.facts.indexed(self.program, address))
                        .flatten();
                    match read {
                        Some(element) => {
                            if !matches!(
                                &element.index.kind,
                                K::Name(n) if self.facts.walked.contains_key(n)
                            ) {
                                self.expression(&element.index);
                            }
                            self.note(
                                element.candidate,
                                PointerUse::ElementRead {
                                    scale: element.scale,
                                    offset: element.offset,
                                    value_type: *value_type,
                                },
                            );
                        }
                        None => self.expression(address),
                    }
                }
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
                    // Constant text is read by whatever it is given to,
                    // and has no variable of the function behind it.
                    if let Some(constant) = self.constant(argument)
                        && (defined || self.measures(function, index, arguments))
                    {
                        sources.push(ArgumentSource::Constant { constant });
                        continue;
                    }
                    if self.measures(function, index, arguments)
                        && let Some((candidate, 0)) = self.facts.origin(argument)
                    {
                        self.note(candidate, PointerUse::Measure);
                        sources.push(ArgumentSource::Other);
                        continue;
                    }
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
                            let kept = slot_read(
                                self.program,
                                self.offsets,
                                self.candidates,
                                &self.facts,
                                argument,
                            )
                            .filter(|(_, part)| self.owning.contains_key(part));
                            let target = kept.as_ref().and_then(|(_, (record, field))| {
                                self.claims.fields.get(record)?.get(field).copied()
                            });
                            match (kept, target) {
                                (Some((base, _)), Some(target)) if defined => {
                                    if let Some((candidate, _)) = base {
                                        self.note(
                                            candidate,
                                            PointerUse::Lend {
                                                callee: function.clone(),
                                                index,
                                            },
                                        );
                                    }
                                    sources.push(ArgumentSource::Kept { target });
                                }
                                // A release of what the field holds
                                // empties the field.
                                (Some((Some(_), _)), _)
                                    if matches!(
                                        self.claims.roles.get(function),
                                        Some(MemoryRole::Releases { pointer }) if *pointer == index
                                    ) =>
                                {
                                    self.through(argument);
                                    sources.push(ArgumentSource::Other);
                                }
                                _ => sources.push(ArgumentSource::Other),
                            }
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
