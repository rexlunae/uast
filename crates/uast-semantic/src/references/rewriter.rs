use super::slots::{Owning, read, stored};
use super::{Candidate, CandidateKind, FunctionFacts, children_mut, is_null, resolve};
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
}

impl Rewriter<'_> {
    pub(crate) fn block(&self, body: Vec<Statement>) -> Vec<Statement> {
        let mut out = Vec::with_capacity(body.len());
        for mut statement in body {
            // An owner stored into a field that owns what it holds is
            // moved into it.
            let kept = stored(
                self.program,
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
                            value.kind = K::Own {
                                value: Box::new(Expression::new(K::Zero(target), value.span)),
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
                    let place = self.live_origin(&address).and_then(|(candidate, offset)| {
                        let value_type = self.facts.type_of(self.program, &value)?;
                        self.place(candidate, offset, value_type)
                    });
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

    /// The type of the owner `name` and of what it owns, when `name` is an
    /// owner that stands.
    fn owner(&self, name: &str) -> Option<(ValueType, ValueType)> {
        let (candidate, _) = self.facts.origins.get(name).copied()?;
        let found = &self.candidates[candidate];
        (found.live() && found.kind.is_owner() && found.name == name)
            .then(|| self.types[candidate].zip(found.target))
            .flatten()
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
        let part = resolve(self.program, candidate.target?, offset, value_type)?;
        Some(match &candidate.kind {
            CandidateKind::Parameter { .. } | CandidateKind::Owner { .. } => Place {
                root: candidate.name.clone(),
                path: std::iter::once(Projection::Target).chain(part).collect(),
            },
            CandidateKind::Local { place } => Place {
                root: place.root.clone(),
                path: place.path.iter().cloned().chain(part).collect(),
            },
        })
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
                let place = self
                    .live_origin(address)
                    .and_then(|(candidate, offset)| self.place(candidate, offset, *value_type));
                if let Some(place) = place {
                    *e = read(place, span);
                    return;
                }
            }
            K::Call {
                function,
                arguments,
            } => {
                for (index, argument) in arguments.iter_mut().enumerate() {
                    let Some(&to) = self.parameters.get(&(function.clone(), index)) else {
                        self.expression(argument);
                        continue;
                    };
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
                    let target = match self.program.definition(match to {
                        ValueType::Reference(id) => id,
                        _ => continue,
                    }) {
                        Some(crate::TypeDefinition::Access { target, .. }) => *target,
                        _ => continue,
                    };
                    if let Some(place) = self.place(candidate, offset, target) {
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
