use super::{Candidate, CandidateKind, FunctionFacts, children_mut, is_null, resolve};
use crate::{
    BinaryOp, Expression, ExpressionKind as K, Place, Program, Projection, Statement, ValueType,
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
}

impl Rewriter<'_> {
    pub(crate) fn block(&self, body: Vec<Statement>) -> Vec<Statement> {
        let mut out = Vec::with_capacity(body.len());
        for mut statement in body {
            match statement {
                // The variable held an address and nothing else; nothing
                // reads it now.
                Statement::Let { ref name, .. } if self.standing(name) => continue,
                Statement::Store {
                    address,
                    mut value,
                    order,
                } => {
                    let place = self.live_origin(&address).and_then(|(candidate, offset)| {
                        let value_type = self.facts.type_of(self.program, &value)?;
                        self.place(candidate, offset, value_type)
                    });
                    self.expression(&mut value);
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
                _ => {}
            }
            for expression in crate::names::expressions_mut(&mut statement) {
                self.expression(expression);
            }
            for inner in crate::names::bodies_mut(&mut statement) {
                *inner = self.block(std::mem::take(inner));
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
            CandidateKind::Parameter { .. } => Place {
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

    /// The value of a place, read.
    fn read(&self, place: Place, span: uast_core::Span) -> Expression {
        let mut value = Expression::new(K::Name(place.root), span);
        for step in place.path {
            let kind = match step {
                Projection::Target => K::Target {
                    reference: Box::new(value),
                },
                Projection::Field(field) => K::Field {
                    value: Box::new(value),
                    field,
                },
                Projection::Index(index) => K::Index {
                    value: Box::new(value),
                    index: Box::new(index),
                },
            };
            value = Expression::new(kind, span);
        }
        value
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
                    *e = self.read(place, span);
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
                op: BinaryOp::Equal | BinaryOp::NotEqual,
                left,
                right,
            } => {
                let found = [(&**left, &**right), (&**right, &**left)]
                    .into_iter()
                    .find_map(|(name, other)| {
                        if !matches!(name.kind, K::Name(_)) || !is_null(other) {
                            return None;
                        }
                        let (candidate, offset) = self.live_origin(name)?;
                        let ty = self.types[candidate].filter(|_| offset == 0)?;
                        Some((
                            Expression::new(
                                K::Name(self.candidates[candidate].name.clone()),
                                name.span,
                            ),
                            Expression::new(K::Zero(ty), other.span),
                        ))
                    });
                if let Some((reference, zero)) = found {
                    **left = reference;
                    **right = zero;
                    return;
                }
            }
            _ => {}
        }
        for child in children_mut(e) {
            self.expression(child);
        }
    }
}
