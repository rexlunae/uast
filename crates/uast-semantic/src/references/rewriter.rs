use super::slots::{Owning, allocated_run, read, resized, stored};
use super::{
    Candidate, CandidateKind, Constant, FunctionFacts, Indexed, children_mut, element_part,
    is_null, resolve,
};
use crate::{
    BinaryOp, Expression, ExpressionKind as K, Literal, Place, Program, Projection, Statement,
    ValueType,
};
use std::collections::HashMap;

/// Rewrites one function's body so that the pointers found to be
/// references are references: loads and stores through them become reads
/// and writes of the parts they reach, and the variables that held only an
/// address are gone.
pub(crate) struct Rewriter<'a> {
    pub(crate) program: &'a Program,
    /// Where the fields of each record reached lie.
    pub(crate) offsets: &'a super::Offsets,
    /// The records stated to implement interfaces.
    pub(crate) dispatch: &'a super::Dispatch<'a>,
    pub(crate) candidates: &'a [Candidate],
    pub(crate) facts: &'a FunctionFacts,
    /// The reference type of each parameter candidate that stands.
    pub(crate) types: &'a [Option<ValueType>],
    /// The reference type of each parameter that became one, by function
    /// name and index.
    pub(crate) parameters: &'a HashMap<(String, usize), ValueType>,
    /// What the functions the program does not define do with memory.
    pub(crate) roles: &'a std::collections::BTreeMap<String, crate::MemoryRole>,
    /// What the function returns, when it gives an owner.
    pub(crate) returns: Option<ValueType>,
    /// The fields taken to own what they hold.
    pub(crate) owning: &'a Owning,
    /// The program's constant text.
    pub(crate) constants: &'a [Constant],
    /// The type constant text has where it is given to a parameter that
    /// reads a run, by function name and index.
    pub(crate) texts: &'a HashMap<(String, usize), ValueType>,
}

impl Rewriter<'_> {
    pub(crate) fn block(&self, body: Vec<Statement>) -> Vec<Statement> {
        let mut out = Vec::with_capacity(body.len());
        for mut statement in body {
            // An owner stored into a field that owns what it holds is
            // moved into it.
            let kept = stored(
                self.program,
                self.offsets,
                self.candidates,
                self.facts,
                self.owning,
                &statement,
            )
            .filter(|(candidate, _, _)| {
                self.candidates[*candidate].live() && self.candidates[*candidate].owns()
            })
            .map(|(candidate, part, _)| {
                self.moved(
                    self.candidates[candidate].name.clone(),
                    self.types[candidate],
                    self.owning.get(&part).copied(),
                    uast_core::Span::EMPTY,
                )
            });
            match statement {
                // The variable held an address and nothing else; nothing
                // reads it now.
                Statement::Let { ref name, .. } if self.standing(name) => continue,
                // The variable held the address of an element: it holds
                // the element's index now.
                Statement::Let {
                    ref name,
                    ref mut value_type,
                    ref mut value,
                    ..
                } if self.walked(name) => {
                    if let Some(mut element) = self.facts.indexed(self.program, value) {
                        self.expression(&mut element.index);
                        *value_type = self.facts.type_of(self.program, &element.index);
                        *value = element.index;
                    }
                    out.push(statement);
                    continue;
                }
                // The borrow a lender gives is bound as it is.
                Statement::Let {
                    ref name,
                    ref mut value_type,
                    ref mut value,
                    ..
                } if self.lent_type(name).is_some() => {
                    *value_type = self.lent_type(name);
                    self.expression(value);
                    out.push(statement);
                    continue;
                }
                // The owner is bound to a new value of what it owns, in
                // place of the memory a call gave it.
                Statement::Let {
                    ref name,
                    ref mut value_type,
                    ref mut value,
                    ..
                } if self.owner(name).is_some() => {
                    if let Some((ty, target)) = self.owner(name) {
                        *value_type = Some(ty);
                        if self.given(name) {
                            // The call gives the owner it made.
                            self.expression(value);
                        } else {
                            let zero = Expression::new(K::Zero(target), value.span);
                            let made = match self.count(name, value, target) {
                                Some((count, run)) => Expression::new(
                                    K::Repeat {
                                        value: Box::new(zero),
                                        count: Box::new(count),
                                        value_type: run,
                                    },
                                    value.span,
                                ),
                                None => zero,
                            };
                            value.kind = K::Own {
                                value: Box::new(made),
                                value_type: ty,
                            };
                        }
                    }
                    out.push(statement);
                    continue;
                }
                // The owner returned is moved out to the caller.
                Statement::Return { ref mut value } if self.returned(value).is_some() => {
                    if let Some((owner, ty)) = self.returned(value) {
                        *value = self.moved(owner, ty, self.returns, value.span);
                    }
                    out.push(statement);
                    continue;
                }
                // A function that gives an owner gives none here.
                Statement::Return { ref mut value } if self.returns.is_some() && is_null(value) => {
                    if let Some(ty) = self.returns {
                        value.kind = K::Zero(ty);
                    }
                    out.push(statement);
                    continue;
                }
                // The owner given back its own memory, resized, holds its
                // run with that many elements.
                Statement::Assign {
                    ref name,
                    ref value,
                    span,
                } if self.resizes(name, value).is_some() => {
                    if let Some(value) = self.resizes(name, value) {
                        out.push(Statement::Evaluate {
                            value: Expression::new(value, span),
                        });
                    }
                    continue;
                }
                // The call that released what the owner holds moves it out
                // of the owner, which ends its life there.
                Statement::Evaluate { ref mut value } if self.releases(value).is_some() => {
                    if let Some(owner) = self.releases(value) {
                        value.kind = K::Move {
                            place: Place {
                                root: owner,
                                path: vec![],
                            },
                        };
                    }
                    out.push(statement);
                    continue;
                }
                Statement::Store {
                    address,
                    mut value,
                    order,
                } => {
                    let stored = self.facts.type_of(self.program, &value);
                    let place = match self.live_origin(&address) {
                        Some((candidate, offset)) => {
                            stored.and_then(|value_type| self.place(candidate, offset, value_type))
                        }
                        None => stored.and_then(|value_type| self.element(&address, value_type)),
                    };
                    match kept {
                        Some(moved) => value = moved,
                        None => self.expression(&mut value),
                    }
                    match place {
                        Some(place) => out.push(Statement::Set {
                            place,
                            span: address.span,
                            value,
                        }),
                        None => {
                            let mut address = address;
                            self.expression(&mut address);
                            out.push(Statement::Store {
                                address,
                                value,
                                order,
                            });
                        }
                    }
                    continue;
                }
                Statement::Set {
                    ref mut place,
                    ref mut value,
                    ..
                } if kept.is_some() => {
                    if let Some(moved) = kept {
                        *value = moved;
                    }
                    for step in &mut place.path {
                        if let Projection::Index(index) = step {
                            self.expression(index);
                        }
                    }
                    out.push(statement);
                    continue;
                }
                _ => {}
            }
            for expression in crate::names::expressions_mut(&mut statement) {
                self.expression(expression);
            }
            for inner in crate::names::bodies_mut(&mut statement) {
                *inner = self.block(std::mem::take(inner));
            }
            // A test the references settled chooses its branch here. The
            // branch's statements take the test's place when none of them
            // binds a name, which would then be bound for longer.
            if let Statement::If {
                condition,
                then_body,
                else_body,
            } = &mut statement
                && let Some(holds) = settled(condition)
            {
                let taken = if holds { then_body } else { else_body };
                if !taken.iter().any(|s| matches!(s, Statement::Let { .. })) {
                    out.append(taken);
                    continue;
                }
            }
            out.push(statement);
        }
        out
    }

    /// Whether `name` is a pointer variable of a candidate that stands.
    fn standing(&self, name: &str) -> bool {
        self.facts.origins.get(name).is_some_and(|(candidate, _)| {
            let candidate = &self.candidates[*candidate];
            candidate.live()
                && (candidate.name != name || matches!(candidate.kind, CandidateKind::Local { .. }))
        })
    }

    /// The type of the borrow `name` is bound to, when `name` is bound to
    /// what a lender gives and stands.
    fn lent_type(&self, name: &str) -> Option<ValueType> {
        let (candidate, _) = self.facts.origins.get(name).copied()?;
        let found = &self.candidates[candidate];
        (found.live() && matches!(found.kind, CandidateKind::Lent { .. }) && found.name == name)
            .then(|| self.types[candidate])
            .flatten()
    }

    /// The type of the owner `name` and of what it owns, when `name` is an
    /// owner that stands.
    fn owner(&self, name: &str) -> Option<(ValueType, ValueType)> {
        let (candidate, _) = self.facts.origins.get(name).copied()?;
        let found = &self.candidates[candidate];
        (found.live() && found.kind.is_owner() && found.name == name)
            .then(|| self.types[candidate].zip(found.target))
            .flatten()
    }

    /// For the owner `name` of a run of `element`s, bound to the call
    /// `value` of a function that allocates: how many elements the bytes
    /// it asks for hold, as the call computes them, and the run's type.
    fn count(
        &self,
        name: &str,
        value: &Expression,
        element: ValueType,
    ) -> Option<(Expression, ValueType)> {
        let (candidate, _) = self.facts.origins.get(name).copied()?;
        if !self.candidates[candidate].several {
            return None;
        }
        let run = match self.types[candidate]? {
            ValueType::Reference(id) => match self.program.definition(id)? {
                crate::TypeDefinition::Access { target, .. } => *target,
                _ => return None,
            },
            _ => return None,
        };
        let K::Call {
            function,
            arguments,
        } = &value.kind
        else {
            return None;
        };
        let bytes = allocated_run(self.roles, function, arguments)?;
        Some((self.elements(bytes, element)?, run))
    }

    /// The resize of the run the owner `name` holds that assigning it
    /// `value` is, when `name` is an owner of a run that stands and
    /// `value` a call that resizes what it holds.
    fn resizes(&self, name: &str, value: &Expression) -> Option<K> {
        let (candidate, offset) = self.facts.origins.get(name).copied()?;
        let found = &self.candidates[candidate];
        if !(found.live() && found.owns() && found.several && found.name == name && offset == 0) {
            return None;
        }
        let element = found.target?;
        let (bytes, _) = resized(self.roles, name, value)?;
        Some(K::Resize {
            place: Place {
                root: name.to_string(),
                path: vec![],
            },
            count: Box::new(self.elements(bytes, element)?),
            value: Box::new(Expression::new(K::Zero(element), value.span)),
        })
    }

    /// How many `element`s `bytes` bytes hold, as the program computes
    /// the bytes.
    fn elements(&self, mut bytes: Expression, element: ValueType) -> Option<Expression> {
        self.expression(&mut bytes);
        let size = self.offsets.size(self.program, element)?;
        let span = bytes.span;
        if size == 1 {
            // Every byte is an element.
            return Some(bytes);
        }
        let each = Expression::new(
            K::Literal(Literal::Fixed {
                value: size.to_string(),
                bits: 64,
                signedness: crate::Signedness::Unsigned,
            }),
            span,
        );
        Some(Expression::new(
            K::Binary {
                op: BinaryOp::Divide,
                left: Box::new(bytes),
                right: Box::new(each),
            },
            span,
        ))
    }

    /// Whether `name` is a variable bound to the address of an element of
    /// a run that stands.
    fn walked(&self, name: &str) -> bool {
        self.facts
            .walked
            .get(name)
            .is_some_and(|(candidate, _, _)| self.candidates[*candidate].live())
    }

    /// The place of the `value_type` at `address`, when that is in an
    /// element, at an index that is not a constant, of the run a
    /// candidate that stands reaches.
    fn element(&self, address: &Expression, value_type: ValueType) -> Option<Place> {
        let Indexed {
            candidate,
            scale,
            mut index,
            offset,
        } = self.facts.indexed(self.program, address)?;
        let candidate = &self.candidates[candidate];
        if !candidate.live() {
            return None;
        }
        let (mut place, element) = match (&candidate.kind, &candidate.spans) {
            (CandidateKind::Local { .. }, Some((array, element))) => (array.clone(), *element),
            (CandidateKind::Local { .. }, None) => return None,
            _ if candidate.several => (
                Place {
                    root: candidate.name.clone(),
                    path: vec![Projection::Target],
                },
                candidate.target?,
            ),
            _ => return None,
        };
        let part = element_part(
            self.program,
            self.offsets,
            element,
            scale,
            offset,
            value_type,
        )?;
        self.expression(&mut index);
        place.path.push(Projection::Index(index));
        place.path.extend(part);
        Some(place)
    }

    /// Whether the owner `name` holds what a function of the program gave.
    fn given(&self, name: &str) -> bool {
        self.facts.origins.get(name).is_some_and(|(candidate, _)| {
            matches!(
                self.candidates[*candidate].kind,
                CandidateKind::Owner { giver: Some(_) }
            )
        })
    }

    /// The owner that stands which `value` names, for a `Return` of it.
    fn returned(&self, value: &Expression) -> Option<(String, Option<ValueType>)> {
        let (number, offset) = self.live_origin(value)?;
        let candidate = &self.candidates[number];
        (offset == 0 && candidate.kind.is_owner())
            .then(|| (candidate.name.clone(), self.types[number]))
    }

    /// The owner `name`, of type `held`, moved out to where a `wanted` is
    /// expected: as it is, or as the owner that may hold nothing which
    /// holds it.
    fn moved(
        &self,
        name: String,
        held: Option<ValueType>,
        wanted: Option<ValueType>,
        span: uast_core::Span,
    ) -> Expression {
        let owner = Expression::new(
            K::Move {
                place: Place {
                    root: name,
                    path: vec![],
                },
            },
            span,
        );
        match wanted {
            Some(to) if held != wanted => Expression::new(
                K::Convert {
                    to,
                    value: Box::new(owner),
                },
                span,
            ),
            _ => owner,
        }
    }

    /// The owner that stands which `value`, a call, releases.
    fn releases(&self, value: &Expression) -> Option<String> {
        let K::Call {
            function,
            arguments,
        } = &value.kind
        else {
            return None;
        };
        let Some(crate::MemoryRole::Releases { pointer }) = self.roles.get(function) else {
            return None;
        };
        let (candidate, offset) = self.live_origin(arguments.get(*pointer)?)?;
        let candidate = &self.candidates[candidate];
        (offset == 0 && candidate.owns()).then(|| candidate.name.clone())
    }

    fn live_origin(&self, address: &Expression) -> Option<(usize, u64)> {
        self.facts
            .origin(address)
            .filter(|(candidate, _)| self.candidates[*candidate].live())
    }

    /// The place `offset` bytes into what the candidate reaches that holds
    /// exactly a `value_type`.
    fn place(&self, candidate: usize, offset: u64, value_type: ValueType) -> Option<Place> {
        let candidate = &self.candidates[candidate];
        if candidate.several && !matches!(candidate.kind, CandidateKind::Local { .. }) {
            // The element that many sizes on, and the part of it.
            let target = candidate.target?;
            let size = self.offsets.size(self.program, target)?;
            let index = Expression::new(
                K::Literal(Literal::Fixed {
                    value: offset.checked_div(size)?.to_string(),
                    bits: 64,
                    signedness: crate::Signedness::Unsigned,
                }),
                uast_core::Span::EMPTY,
            );
            let part = resolve(
                self.program,
                self.offsets,
                target,
                offset % size,
                value_type,
            )?;
            return Some(Place {
                root: candidate.name.clone(),
                path: [Projection::Target, Projection::Index(index)]
                    .into_iter()
                    .chain(part)
                    .collect(),
            });
        }
        let part = resolve(
            self.program,
            self.offsets,
            candidate.target?,
            offset,
            value_type,
        )?;
        Some(match &candidate.kind {
            CandidateKind::Parameter { .. }
            | CandidateKind::Owner { .. }
            | CandidateKind::Lent { .. } => Place {
                root: candidate.name.clone(),
                path: std::iter::once(Projection::Target).chain(part).collect(),
            },
            CandidateKind::Local { place } => Place {
                root: place.root.clone(),
                path: place.path.iter().cloned().chain(part).collect(),
            },
        })
    }

    /// The constant text `e` is the address of, when no variable of the
    /// function hides it.
    fn constant(&self, e: &Expression) -> Option<&Constant> {
        let K::Address(Place { root, path }) = &e.kind else {
            return None;
        };
        if !path.is_empty() || self.facts.bound.contains_key(root) {
            return None;
        }
        self.constants.iter().find(|c| c.name == *root)
    }

    /// What a call of `function` with `arguments` is, when the function
    /// measures to the first zero and what it is given is constant text
    /// (the count itself) or a run or array that stands (a measure of it).
    fn measured(&self, function: &str, arguments: &[Expression]) -> Option<K> {
        let Some(crate::MemoryRole::Measures { pointer }) = self.roles.get(function) else {
            return None;
        };
        if self.facts.global.function(function).is_some() {
            return None;
        }
        let value_type = self.facts.global.declared(function)?;
        let ValueType::Fixed { bits, signedness } = value_type else {
            return None;
        };
        let given = arguments.get(*pointer)?;
        if !arguments
            .iter()
            .enumerate()
            .all(|(index, argument)| index == *pointer || super::slots::literal(argument))
        {
            return None;
        }
        if let Some(constant) = self.constant(given) {
            let count = constant
                .bytes
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(constant.bytes.len());
            return Some(K::Literal(Literal::Fixed {
                value: count.to_string(),
                bits,
                signedness,
            }));
        }
        let (candidate, 0) = self.live_origin(given)? else {
            return None;
        };
        let from = &self.candidates[candidate];
        if !from.uses.contains(&super::PointerUse::Measure) {
            return None;
        }
        let place = match (&from.kind, &from.spans) {
            (CandidateKind::Local { .. }, Some((array, _))) => array.clone(),
            (CandidateKind::Local { .. }, None) => return None,
            _ => Place {
                root: from.name.clone(),
                path: vec![Projection::Target],
            },
        };
        Some(K::Measure { place, value_type })
    }

    /// The element type of the run `ty` reaches, when it is a reference
    /// to one.
    fn run_of(&self, ty: ValueType) -> Option<ValueType> {
        let ValueType::Reference(id) = ty else {
            return None;
        };
        let crate::TypeDefinition::Access {
            target: ValueType::Aggregate(run),
            ..
        } = self.program.definition(id)?
        else {
            return None;
        };
        match self.program.definition(*run)? {
            crate::TypeDefinition::Run { element, .. } => Some(*element),
            _ => None,
        }
    }

    /// `e` as the address it was, when it is the address of a variable
    /// that is now used in place, or one a constant number of bytes on.
    fn lent(&self, e: &Expression) -> Option<Expression> {
        if !matches!(e.kind, K::Name(_) | K::Binary { .. }) {
            return None;
        }
        let (candidate, offset) = self.live_origin(e)?;
        let candidate = &self.candidates[candidate];
        let CandidateKind::Local { place } = &candidate.kind else {
            return None;
        };
        let address = Expression::new(
            K::Address(Place {
                root: place.root.clone(),
                path: vec![],
            }),
            e.span,
        );
        let bytes = candidate.base.checked_add(offset)?;
        if bytes == 0 {
            return Some(address);
        }
        Some(Expression::new(
            K::Binary {
                op: BinaryOp::Add,
                left: Box::new(address),
                right: Box::new(Expression::new(
                    K::Literal(crate::Literal::Fixed {
                        value: bytes.to_string(),
                        bits: 64,
                        signedness: crate::Signedness::Signed,
                    }),
                    e.span,
                )),
            },
            e.span,
        ))
    }

    fn expression(&self, e: &mut Expression) {
        let span = e.span;
        // The address of a variable that is otherwise used in place, lent
        // as an address to a parameter that does not keep it.
        if let Some(address) = self.lent(e) {
            *e = address;
            return;
        }
        match &mut e.kind {
            K::Load {
                value_type,
                address,
                ..
            } => {
                let place = match self.live_origin(address) {
                    Some((candidate, offset)) => self.place(candidate, offset, *value_type),
                    None => self.element(address, *value_type),
                };
                if let Some(place) = place {
                    *e = read(place, span);
                    return;
                }
            }
            K::Call {
                function,
                arguments,
            } => {
                if let Some(measure) = self.measured(function, arguments) {
                    e.kind = measure;
                    return;
                }
                for (index, argument) in arguments.iter_mut().enumerate() {
                    let Some(&to) = self.parameters.get(&(function.clone(), index)) else {
                        self.expression(argument);
                        continue;
                    };
                    // Constant text, given as what the parameter reads.
                    if let Some(constant) = self.constant(argument)
                        && let Some(&lent) = self.texts.get(&(function.clone(), index))
                    {
                        let text = Expression::new(
                            K::Text {
                                bytes: constant.bytes.clone(),
                                value_type: lent,
                            },
                            argument.span,
                        );
                        *argument = if lent == to {
                            text
                        } else {
                            Expression::new(
                                K::Convert {
                                    to,
                                    value: Box::new(text),
                                },
                                argument.span,
                            )
                        };
                        continue;
                    }
                    if is_null(argument) {
                        argument.kind = K::Zero(to);
                        continue;
                    }
                    let Some((candidate, offset)) = self.live_origin(argument) else {
                        self.expression(argument);
                        continue;
                    };
                    // An owner passed to a parameter that takes one is
                    // moved into it.
                    let taken = matches!(to, ValueType::Reference(id) if matches!(
                        self.program.definition(id),
                        Some(crate::TypeDefinition::Access { hold: crate::Hold::Owned, .. })
                    ));
                    if taken {
                        *argument = self.moved(
                            self.candidates[candidate].name.clone(),
                            self.types[candidate],
                            Some(to),
                            argument.span,
                        );
                        continue;
                    }
                    let same = offset == 0 && self.types[candidate] == Some(to);
                    if same {
                        argument.kind = K::Name(self.candidates[candidate].name.clone());
                        continue;
                    }
                    // A run is lent what starts one: a run, the elements
                    // of an array, or one value.
                    if self.run_of(to).is_some() {
                        let from = &self.candidates[candidate];
                        let place = match (&from.kind, &from.spans) {
                            (CandidateKind::Local { .. }, Some((array, _))) => array.clone(),
                            (CandidateKind::Local { place }, None) => place.clone(),
                            _ => Place {
                                root: from.name.clone(),
                                path: vec![Projection::Target],
                            },
                        };
                        argument.kind = K::Borrow {
                            place,
                            value_type: to,
                        };
                        continue;
                    }
                    let target = match self.program.definition(match to {
                        ValueType::Reference(id) => id,
                        _ => continue,
                    }) {
                        Some(crate::TypeDefinition::Access { target, .. }) => *target,
                        _ => continue,
                    };
                    // A record given as the interface it implements is
                    // lent whole.
                    let whole = self.candidates[candidate].target.filter(|have| {
                        offset == 0
                            && matches!(
                                (have, target),
                                (ValueType::Aggregate(record), ValueType::Aggregate(interface))
                                    if self.dispatch.implements(interface, *record)
                            )
                    });
                    if let Some(place) = self
                        .place(candidate, offset, target)
                        .or_else(|| self.place(candidate, 0, whole?))
                    {
                        argument.kind = K::Borrow {
                            place,
                            value_type: to,
                        };
                    }
                }
                return;
            }
            K::Binary {
                op: op @ (BinaryOp::Equal | BinaryOp::NotEqual),
                left,
                right,
            } => {
                let differs = *op == BinaryOp::NotEqual;
                let found = [(&**left, &**right), (&**right, &**left)]
                    .into_iter()
                    .find_map(|(name, other)| {
                        if !matches!(name.kind, K::Name(_)) || !is_null(other) {
                            return None;
                        }
                        let (candidate, offset) = self.live_origin(name)?;
                        let ty = self.types[candidate].filter(|_| offset == 0)?;
                        if self.candidates[candidate].owns() && !self.candidates[candidate].nullable
                        {
                            return Some(Err(()));
                        }
                        Some(Ok((
                            Expression::new(
                                K::Name(self.candidates[candidate].name.clone()),
                                name.span,
                            ),
                            Expression::new(K::Zero(ty), other.span),
                        )))
                    });
                match found {
                    Some(Ok((reference, zero))) => {
                        **left = reference;
                        **right = zero;
                        return;
                    }
                    // What an owner that always holds its value holds is
                    // there: it is not null.
                    Some(Err(())) => {
                        e.kind = K::Literal(Literal::Boolean(differs));
                        return;
                    }
                    None => {}
                }
            }
            _ => {}
        }
        for child in children_mut(e) {
            self.expression(child);
        }
    }
}

/// What `condition` is, when it is made only of what is already decided.
fn settled(condition: &Expression) -> Option<bool> {
    match &condition.kind {
        K::Literal(Literal::Boolean(value)) => Some(*value),
        K::Unary {
            op: crate::UnaryOp::Not,
            operand,
        } => settled(operand).map(|value| !value),
        _ => None,
    }
}
