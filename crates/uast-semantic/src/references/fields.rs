//! The fields of records that own what they hold: found by what every
//! use of them in the program does, once the pointers that are references
//! have been made references.
use super::slots::{Owning, Part, allocated_bytes, literal, place_of, read, slot_of};
use super::{FunctionFacts, children_mut, is_null, reordered, resolve};
use crate::{
    BinaryOp, Claims, Expression, ExpressionKind as K, FallbackReason, Hold, Literal, MemoryRole,
    Place, Program, Projection, Statement, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The records and arrays a value of each type of `roots` has in it, at
/// any depth: itself, a field or an element, each found once. What a
/// reference in it reaches is not in it.
fn within(program: &Program, roots: impl IntoIterator<Item = ValueType>) -> HashSet<TypeId> {
    let aggregate = |ty: ValueType| match ty {
        ValueType::Aggregate(id) => Some(id),
        _ => None,
    };
    let mut found = HashSet::new();
    let mut walking: Vec<TypeId> = roots.into_iter().filter_map(aggregate).collect();
    while let Some(id) = walking.pop() {
        if !found.insert(id) {
            continue;
        }
        match program.definition(id) {
            Some(TypeDefinition::Record { fields, .. }) => {
                walking.extend(
                    fields
                        .iter()
                        .filter_map(|field| aggregate(field.value_type)),
                );
            }
            Some(TypeDefinition::Array { element, .. }) => walking.extend(aggregate(*element)),
            _ => {}
        }
    }
    found
}

/// The fields a frontend declared the target of that may own what they
/// hold, as far as their records go, and those that may not, with why:
/// the record's fields do not overlap and it is in no record whose fields
/// do; no variable that lives for the whole run holds one; and no
/// function that code outside the program may call takes, returns or
/// reaches one. What is in the records whose fields overlap, in the
/// globals and in what those functions take, return or reach is found
/// once for all the fields, at any depth, and each field and target by
/// its name and its layout once.
pub(crate) fn candidates(
    program: &Program,
    claims: &Claims,
) -> (BTreeSet<Part>, Vec<(Part, FallbackReason)>) {
    let mut standing = BTreeSet::new();
    let mut refuted = vec![];
    let overlapped = within(
        program,
        program
            .types
            .iter()
            .enumerate()
            .filter(|(_, definition)| {
                matches!(
                    definition,
                    TypeDefinition::Record {
                        overlapping: true,
                        ..
                    }
                )
            })
            .map(|(id, _)| ValueType::Aggregate(TypeId(id as u32))),
    );
    let lasting = within(
        program,
        program.globals.iter().map(|global| global.value_type),
    );
    let shared = within(
        program,
        program
            .functions
            .iter()
            .filter(|function| claims.exported.contains(&function.name))
            .flat_map(|function| {
                let targets = claims.targets.get(&function.name).into_iter().flatten();
                std::iter::once(function.return_type)
                    .chain(function.parameters.iter().map(|p| p.value_type))
                    .chain(targets.flatten().copied())
            }),
    );
    let offsets = super::Offsets::default();
    for (record, fields) in &claims.fields {
        for (field, target) in fields {
            let part = (*record, field.clone());
            let Some(TypeDefinition::Record { overlapping, .. }) = program.definition(*record)
            else {
                continue;
            };
            if offsets.field_type(program, *record, field) != Some(ValueType::Pointer) {
                continue;
            }
            if offsets.layout(program, *target).is_none() {
                refuted.push((part, FallbackReason::NoTarget));
                continue;
            }
            if *overlapping || overlapped.contains(record) {
                refuted.push((part, FallbackReason::Overlapping));
                continue;
            }
            if lasting.contains(record) || shared.contains(record) {
                refuted.push((part, FallbackReason::Copied));
                continue;
            }
            standing.insert(part);
        }
    }
    (standing, refuted)
}

/// Makes the fields in `owning` owners in `program`, whose pointers that
/// are references have been made references: every read and write of
/// each becomes what an owner allows. Gives the fields a use refutes,
/// with why; when there are any, `program` is left in no state to keep.
pub(crate) fn rewrite(
    program: &mut Program,
    claims: &Claims,
    owning: &Owning,
) -> Vec<(Part, FallbackReason)> {
    if owning.is_empty() {
        return vec![];
    }
    let global = std::rc::Rc::new(super::GlobalNames::new(program));
    let shape = program.clone();
    // Where the fields of each record of the program as it was lie.
    let offsets = super::Offsets::default();
    let mut fell = vec![];
    let mut fallen = HashSet::new();
    let mut copies = HashSet::new();
    let mut seen = BTreeSet::new();
    for index in 0..program.functions.len() {
        let function = &shape.functions[index];
        let mut facts = FunctionFacts::new(global.clone());
        for parameter in &function.parameters {
            *facts.bound.entry(parameter.name.clone()).or_default() += 1;
            facts
                .types
                .insert(parameter.name.clone(), parameter.value_type);
        }
        crate::names::each_statement(&function.body, &mut |statement| {
            if let Statement::Let {
                name, value_type, ..
            } = statement
            {
                *facts.bound.entry(name.clone()).or_default() += 1;
                if let Some(ty) = value_type {
                    facts.types.insert(name.clone(), *ty);
                }
            }
        });
        let mut walk = Fields {
            program: &shape,
            offsets: &offsets,
            claims,
            owning,
            facts: &facts,
            fell: &mut fell,
            fallen: &mut fallen,
            copies: &mut copies,
            seen: &mut seen,
        };
        walk.block(&mut program.functions[index].body);
    }
    let facts = FunctionFacts::new(global);
    let mut walk = Fields {
        program: &shape,
        offsets: &offsets,
        claims,
        owning,
        facts: &facts,
        fell: &mut fell,
        fallen: &mut fallen,
        copies: &mut copies,
        seen: &mut seen,
    };
    // The top level's variables are not followed.
    if !shape.body.is_empty() {
        walk.all(FallbackReason::Escapes);
    }
    if fell.is_empty() {
        // A field nothing reaches as a field is left as it was: what
        // holds its record is reached by address alone. Each record's
        // fields are found by their names once, the first of each name.
        let mut named: Option<(TypeId, HashMap<String, usize>)> = None;
        for ((record, field), owner) in owning {
            if !seen.contains(&(*record, field.clone())) {
                continue;
            }
            let Some(TypeDefinition::Record { fields, .. }) =
                program.types.get_mut(record.0 as usize)
            else {
                continue;
            };
            if named.as_ref().is_none_or(|(id, _)| id != record) {
                let mut index = HashMap::with_capacity(fields.len());
                for (at, declared) in fields.iter().enumerate() {
                    index.entry(declared.name.clone()).or_insert(at);
                }
                named = Some((*record, index));
            }
            if let Some(at) = named.as_ref().and_then(|(_, index)| index.get(field)) {
                fields[*at].value_type = *owner;
            }
        }
    }
    fell.sort_by(|a, b| a.0.cmp(&b.0));
    fell.dedup_by(|a, b| a.0 == b.0);
    fell
}

/// The walk [`rewrite`] makes of one function.
struct Fields<'a> {
    /// The program as it was before the walk.
    program: &'a Program,
    /// Where the fields of each record of it lie.
    offsets: &'a super::Offsets,
    claims: &'a Claims,
    owning: &'a Owning,
    facts: &'a FunctionFacts,
    fell: &'a mut Vec<(Part, FallbackReason)>,
    /// The fields in `fell`.
    fallen: &'a mut HashSet<Part>,
    /// The records and arrays whose fields, and the fields of what they
    /// have in it, have fallen as copied.
    copies: &'a mut HashSet<TypeId>,
    /// The fields the walk met a use of.
    seen: &'a mut BTreeSet<Part>,
}

impl Fields<'_> {
    /// The field `part` falls, for the first reason it falls for: one
    /// given again is not kept.
    fn fall(&mut self, part: &Part, reason: FallbackReason) {
        if self.fallen.insert(part.clone()) {
            self.fell.push((part.clone(), reason));
        }
    }

    /// Every field falls: something here is not followed. Once every
    /// field has fallen, nothing is left to do.
    fn all(&mut self, reason: FallbackReason) {
        if self.fallen.len() >= self.owning.len() {
            return;
        }
        let owning = self.owning;
        for part in owning.keys() {
            self.fall(part, reason);
        }
    }

    /// The fields of the records a value of type `ty` has in it, at any
    /// depth, fall: the value is copied whole, or its address taken. A
    /// record or an array whose fields have fallen so once is not walked
    /// again, nor what it has in it, which fell with it.
    fn copied(&mut self, ty: Option<ValueType>) {
        let Some(ty) = ty else {
            // What it is is not known.
            return self.all(FallbackReason::Copied);
        };
        let ValueType::Aggregate(id) = ty else {
            return;
        };
        let owning = self.owning;
        let mut walking = vec![id];
        while let Some(id) = walking.pop() {
            if !self.copies.insert(id) {
                continue;
            }
            let held = owning
                .range((id, String::new())..)
                .take_while(|((record, _), _)| *record == id);
            for (part, _) in held {
                self.fall(part, FallbackReason::Copied);
            }
            let inner = |ty: &ValueType| match ty {
                ValueType::Aggregate(id) => Some(*id),
                _ => None,
            };
            match self.program.definition(id) {
                Some(TypeDefinition::Record { fields, .. }) => {
                    walking.extend(fields.iter().filter_map(|field| inner(&field.value_type)));
                }
                Some(TypeDefinition::Array { element, .. }) => walking.extend(inner(element)),
                _ => {}
            }
        }
    }

    /// What the field `part` is declared to point at.
    fn target(&self, part: &Part) -> Option<ValueType> {
        self.claims.fields.get(&part.0)?.get(&part.1).copied()
    }

    /// The field `e` reads, when it reads one that owns what it holds,
    /// with the place the field is.
    fn held(&mut self, e: &Expression) -> Option<(Place, Part)> {
        if !matches!(e.kind, K::Field { .. }) {
            return None;
        }
        let place = place_of(e)?;
        let part = slot_of(self.program, self.offsets, self.facts, &place)?;
        if !self.owning.contains_key(&part) {
            return None;
        }
        self.seen.insert(part.clone());
        Some((place, part))
    }

    /// The field whose pointer `address` is, or is a constant number of
    /// bytes on from: with the place the field is and that many bytes.
    fn held_at(&mut self, address: &Expression) -> Option<(Place, Part, u64)> {
        let mut held = address;
        let mut offset = 0u64;
        while let K::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } = &held.kind
        {
            let K::Literal(Literal::Fixed { value, .. }) = &right.kind else {
                return None;
            };
            offset = offset.checked_add(value.parse().ok()?)?;
            held = left;
        }
        let (place, part) = self.held(held)?;
        Some((place, part, offset))
    }

    /// The place `offset` bytes into what the field at `place` owns that
    /// holds exactly a `value_type`.
    fn reached(
        &self,
        mut place: Place,
        part: &Part,
        offset: u64,
        value_type: ValueType,
    ) -> Option<Place> {
        let path = resolve(
            self.program,
            self.offsets,
            self.target(part)?,
            offset,
            value_type,
        )?;
        place.path.push(Projection::Target);
        place.path.extend(path);
        Some(place)
    }

    fn block(&mut self, body: &mut [Statement]) {
        for statement in body {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::ForEach { .. }
            | Statement::Try { .. }
            | Statement::Raise { .. }
            | Statement::Remove { .. }
            | Statement::Spread { .. }
            | Statement::Unbind { .. }
            | Statement::Push { .. } => self.all(FallbackReason::Escapes),
            // A store through what the field owns writes a part of it.
            Statement::Store {
                address,
                value,
                order,
            } if self.held_at(address).is_some() => {
                let Some((place, part, offset)) = self.held_at(address) else {
                    return;
                };
                self.value(value, false);
                let reached = self
                    .facts
                    .type_of(self.program, value)
                    .filter(|_| !reordered(*order))
                    .and_then(|ty| self.reached(place, &part, offset, ty));
                match reached {
                    Some(place) => {
                        let span = address.span;
                        let value = std::mem::replace(
                            value,
                            Expression::new(K::Zero(ValueType::Unit), span),
                        );
                        *statement = Statement::Set { place, value, span };
                    }
                    None => self.fall(&part, FallbackReason::OutsideTarget),
                }
            }
            // What the field is given: nothing, a new value of its own,
            // or an owner moved in.
            Statement::Set { place, value, .. } => {
                for step in &mut place.path {
                    if let Projection::Index(index) = step {
                        self.value(index, false);
                    }
                }
                match slot_of(self.program, self.offsets, self.facts, place) {
                    Some(part) if self.owning.contains_key(&part) => self.given(&part, value),
                    _ => self.value(value, false),
                }
            }
            // A release of what the field holds ends it, and leaves the
            // field holding nothing.
            Statement::Evaluate { value } if self.released(value).is_some() => {
                if let Some(place) = self.released(value) {
                    value.kind = K::Move { place };
                }
            }
            other => {
                for expression in crate::names::expressions_mut(other) {
                    self.value(expression, false);
                }
                for inner in crate::names::bodies_mut(other) {
                    self.block(inner);
                }
            }
        }
    }

    /// The field whose pointer `e`, a call, releases, when the call's
    /// other arguments are literals.
    fn released(&mut self, e: &Expression) -> Option<Place> {
        let K::Call {
            function,
            arguments,
        } = &e.kind
        else {
            return None;
        };
        if self.facts.global.function(function).is_some() {
            return None;
        }
        let Some(MemoryRole::Releases { pointer }) = self.claims.roles.get(function) else {
            return None;
        };
        let (place, _) = self.held(arguments.get(*pointer)?)?;
        arguments
            .iter()
            .enumerate()
            .all(|(index, argument)| index == *pointer || literal(argument))
            .then_some(place)
    }

    /// Makes `value`, stored into the field `part`, what an owner is
    /// given, or refutes the field.
    fn given(&mut self, part: &Part, value: &mut Expression) {
        self.seen.insert(part.clone());
        let (Some(owner), Some(target)) = (self.owning.get(part).copied(), self.target(part))
        else {
            return;
        };
        match &value.kind {
            _ if is_null(value) => value.kind = K::Zero(owner),
            // An owner the references moved in.
            K::Convert { to, value: moved }
                if *to == owner && matches!(moved.kind, K::Move { .. }) => {}
            // One that may hold nothing, as the field may: moved in as it
            // is. The variable is bound once, so its type is the owner's.
            K::Move { place }
                if place.path.is_empty()
                    && self.facts.types.get(&place.root) == Some(&owner)
                    && self.facts.bound.get(&place.root) == Some(&1) => {}
            K::Call {
                function,
                arguments,
            } if self.facts.global.function(function).is_none()
                && allocated_bytes(&self.claims.roles, function, arguments).is_some_and(
                    |bytes| bytes > 0 && self.offsets.size(self.program, target) == Some(bytes),
                ) =>
            {
                value.kind = K::Own {
                    value: Box::new(Expression::new(K::Zero(target), value.span)),
                    value_type: owner,
                };
            }
            _ => self.fall(part, FallbackReason::Escapes),
        }
    }

    /// Makes the uses `e` holds of the fields what an owner allows.
    /// `projected` when a part of `e` is what is read, not the whole.
    fn value(&mut self, e: &mut Expression, projected: bool) {
        let span = e.span;
        match &mut e.kind {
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
            | K::Length { .. } => self.all(FallbackReason::Escapes),
            // A load through what the field owns reads a part of it.
            K::Load {
                value_type,
                address,
                order,
            } => {
                if let Some((place, part, offset)) = self.held_at(address) {
                    let reached = (!reordered(*order))
                        .then(|| self.reached(place, &part, offset, *value_type))
                        .flatten();
                    match reached {
                        Some(place) => *e = read(place, span),
                        None => self.fall(&part, FallbackReason::OutsideTarget),
                    }
                    return;
                }
                self.copied(Some(*value_type));
                self.value(address, false);
            }
            // Whether the field holds nothing.
            K::Binary {
                op: BinaryOp::Equal | BinaryOp::NotEqual,
                left,
                right,
            } if (self.held(left).is_some() && is_null(right))
                || (self.held(right).is_some() && is_null(left)) =>
            {
                let (field, null) = if is_null(right) {
                    (left, right)
                } else {
                    (right, left)
                };
                if let Some(owner) = self
                    .held(field)
                    .and_then(|(_, part)| self.owning.get(&part).copied())
                {
                    null.kind = K::Zero(owner);
                }
            }
            // What the field owns is lent to a reference that may be
            // null, which is null where the field holds nothing.
            K::Call {
                function,
                arguments,
            } => {
                let parameters: Vec<ValueType> = self
                    .facts
                    .global
                    .function(function)
                    .and_then(|at| self.program.functions.get(at))
                    .map(|f| f.parameters.iter().map(|p| p.value_type).collect())
                    .unwrap_or_default();
                for (index, argument) in arguments.iter_mut().enumerate() {
                    let Some((mut place, part)) = self.held(argument) else {
                        self.value(argument, false);
                        continue;
                    };
                    let lent = parameters.get(index).copied().filter(|to| {
                        matches!(to, ValueType::Reference(id) if matches!(
                            self.program.definition(*id),
                            Some(TypeDefinition::Access {
                                target,
                                hold: Hold::Borrowed { .. },
                                nullable: true,
                            }) if Some(*target) == self.target(&part)
                        ))
                    });
                    match lent {
                        Some(value_type) => {
                            place.path.push(Projection::Target);
                            argument.kind = K::Borrow { place, value_type };
                        }
                        None => self.fall(&part, FallbackReason::Escapes),
                    }
                }
            }
            // A new record whose field holds nothing.
            K::Record { value_type, fields } => {
                let record = match value_type {
                    ValueType::Aggregate(id) => Some(*id),
                    _ => None,
                };
                for (name, value) in fields {
                    let part = record.map(|id| (id, name.clone()));
                    match part.filter(|part| self.owning.contains_key(part)) {
                        Some(part) if is_null(value) => {
                            self.seen.insert(part.clone());
                            if let Some(owner) = self.owning.get(&part) {
                                value.kind = K::Zero(*owner);
                            }
                        }
                        Some(part) => self.fall(&part, FallbackReason::Escapes),
                        None => self.value(value, false),
                    }
                }
            }
            K::Address(place) => {
                let root = Expression::new(K::Name(place.root.clone()), span);
                self.copied(self.facts.type_of(self.program, &root));
                for step in &mut place.path {
                    if let Projection::Index(index) = step {
                        self.value(index, false);
                    }
                }
            }
            K::Borrow { place, .. } => {
                // A reference to the field itself would hold its address.
                if let Some(part) = slot_of(self.program, self.offsets, self.facts, place)
                    && self.owning.contains_key(&part)
                {
                    self.fall(&part, FallbackReason::Escapes);
                }
                for step in &mut place.path {
                    if let Projection::Index(index) = step {
                        self.value(index, false);
                    }
                }
            }
            K::Name(_) | K::Field { .. } | K::Index { .. } | K::Target { .. } => {
                // The pointer the field holds, used as an address in its
                // own right.
                if let Some((_, part)) = self.held(e) {
                    self.fall(&part, FallbackReason::Escapes);
                }
                if !projected {
                    let ty = self.facts.type_of(self.program, e);
                    // A name that is not a variable's is no value held.
                    if ty.is_some() || !matches!(e.kind, K::Name(_)) {
                        self.copied(ty);
                    } else if let K::Name(name) = &e.kind
                        && self.facts.bound.contains_key(name)
                    {
                        self.copied(None);
                    }
                }
                match &mut e.kind {
                    K::Field { value, .. } => self.value(value, true),
                    K::Index { value, index } => {
                        self.value(value, true);
                        self.value(index, false);
                    }
                    K::Target { reference } => self.value(reference, true),
                    _ => {}
                }
            }
            _ => {
                for child in children_mut(e) {
                    self.value(child, false);
                }
            }
        }
    }
}
