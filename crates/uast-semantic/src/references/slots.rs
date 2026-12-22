//! The fields of records that hold a pointer, as the program reaches them:
//! by an address a candidate gives, or as a part of a variable.
use super::{Candidate, CandidateKind, FunctionFacts, reordered, resolve};
use crate::{
    Expression, ExpressionKind as K, Literal, MemoryRole, Place, Program, Projection, Statement,
    TypeDefinition, TypeId, ValueType,
};
use std::collections::BTreeMap;
use uast_core::Span;

/// A field of a record: the record's type and the field's name.
pub(crate) type Part = (TypeId, String);

/// The fields taken to own what they hold, with the type each then has.
pub(crate) type Owning = BTreeMap<Part, ValueType>;

/// The field `path` ends at, from a value of type `root`: none when it
/// ends anywhere else.
/// The field of each step is found in the index of its record's fields
/// by name.
pub(crate) fn part_of(
    program: &Program,
    offsets: &super::Offsets,
    root: ValueType,
    path: &[Projection],
) -> Option<Part> {
    let mut ty = root;
    let mut last = None;
    for step in path {
        let (ValueType::Aggregate(id) | ValueType::Reference(id)) = ty else {
            return None;
        };
        (ty, last) = match (program.definition(id)?, step) {
            (TypeDefinition::Record { .. }, Projection::Field(name))
                if matches!(ty, ValueType::Aggregate(_)) =>
            {
                let field = offsets.field_type(program, id, name)?;
                (field, Some((id, name.clone())))
            }
            (TypeDefinition::Array { element, .. }, Projection::Index(_)) => (*element, None),
            (TypeDefinition::Access { target, .. }, Projection::Target) => (*target, None),
            _ => return None,
        };
    }
    last
}

/// The place `e` reads, when it names a variable or a part of one.
pub(crate) fn place_of(e: &Expression) -> Option<Place> {
    match &e.kind {
        K::Name(name) => Some(Place {
            root: name.clone(),
            path: vec![],
        }),
        K::Field { value, field } => {
            let mut place = place_of(value)?;
            place.path.push(Projection::Field(field.clone()));
            Some(place)
        }
        K::Index { value, index } => {
            let mut place = place_of(value)?;
            place.path.push(Projection::Index((**index).clone()));
            Some(place)
        }
        K::Target { reference } => {
            let mut place = place_of(reference)?;
            place.path.push(Projection::Target);
            Some(place)
        }
        _ => None,
    }
}

/// The field at `address`, the address of a pointer a candidate reaches:
/// with the candidate and how far into what it reaches the field is.
pub(crate) fn slot_at(
    program: &Program,
    offsets: &super::Offsets,
    candidates: &[Candidate],
    facts: &FunctionFacts,
    address: &Expression,
) -> Option<(usize, u64, Part)> {
    let (candidate, offset) = facts.origin(address)?;
    let target = candidates[candidate].target?;
    let path = resolve(program, offsets, target, offset, ValueType::Pointer)?;
    Some((candidate, offset, part_of(program, offsets, target, &path)?))
}

/// The field `place` is, a part of a variable of the function.
pub(crate) fn slot_of(
    program: &Program,
    offsets: &super::Offsets,
    facts: &FunctionFacts,
    place: &Place,
) -> Option<Part> {
    let root = Expression::new(K::Name(place.root.clone()), uast_core::Span::EMPTY);
    part_of(
        program,
        offsets,
        facts.type_of(program, &root)?,
        &place.path,
    )
}

/// The field `e` reads the pointer of: with the candidate it is reached
/// through and how far in it is, when it is reached through one.
pub(crate) fn slot_read(
    program: &Program,
    offsets: &super::Offsets,
    candidates: &[Candidate],
    facts: &FunctionFacts,
    e: &Expression,
) -> Option<(Option<(usize, u64)>, Part)> {
    match &e.kind {
        K::Load {
            value_type: ValueType::Pointer,
            address,
            order,
        } if !reordered(*order) => {
            let (candidate, offset, part) = slot_at(program, offsets, candidates, facts, address)?;
            Some((Some((candidate, offset)), part))
        }
        K::Field { .. } => Some((None, slot_of(program, offsets, facts, &place_of(e)?)?)),
        _ => None,
    }
}

/// The candidate `statement` stores whole into a field that owns what it
/// holds, with the field and the candidate its record is reached by,
/// when it is reached by one: what moves an owner into the field.
pub(crate) fn stored(
    program: &Program,
    offsets: &super::Offsets,
    candidates: &[Candidate],
    facts: &FunctionFacts,
    owning: &Owning,
    statement: &Statement,
) -> Option<(usize, Part, Option<usize>)> {
    let (value, part, through) = match statement {
        Statement::Store {
            address,
            value,
            order,
        } if !reordered(*order) => {
            let (through, _, part) = slot_at(program, offsets, candidates, facts, address)?;
            (value, part, Some(through))
        }
        Statement::Set { place, value, .. } => {
            (value, slot_of(program, offsets, facts, place)?, None)
        }
        _ => return None,
    };
    let (candidate, 0) = facts.origin(value)? else {
        return None;
    };
    let local = matches!(candidates[candidate].kind, CandidateKind::Local { .. });
    (!local && owning.contains_key(&part)).then_some((candidate, part, through))
}

/// How many bytes a call of `function` with `arguments` allocates, when
/// `roles` says it allocates and every argument is a literal: the call
/// is replaced by a new value, so no argument is evaluated at all, and
/// one that did something would lose its effect.
pub(crate) fn allocated_bytes(
    roles: &BTreeMap<String, MemoryRole>,
    function: &str,
    arguments: &[Expression],
) -> Option<u64> {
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
    let bytes = match roles.get(function)? {
        MemoryRole::Allocates { size } => constant(*size)?,
        MemoryRole::AllocatesZeroed { count, size } => {
            constant(*count)?.checked_mul(constant(*size)?)?
        }
        MemoryRole::Releases { .. }
        | MemoryRole::Resizes { .. }
        | MemoryRole::Measures { .. }
        | MemoryRole::Counts { .. } => {
            return None;
        }
    };
    arguments.iter().all(literal).then_some(bytes)
}

/// How many bytes a call of `function` with `arguments` asks for, as an
/// unsigned 64-bit value computed as the call computes it, when the
/// function allocates and its other arguments are literals.
pub(crate) fn allocated_run(
    roles: &BTreeMap<String, MemoryRole>,
    function: &str,
    arguments: &[Expression],
) -> Option<Expression> {
    let sized = |index: usize| arguments.get(index).map(wide);
    let (bytes, counted) = match roles.get(function)? {
        MemoryRole::Allocates { size } => (sized(*size)?, vec![*size]),
        MemoryRole::AllocatesZeroed { count, size } => {
            let (left, right) = (sized(*count)?, sized(*size)?);
            let span = left.span;
            (
                Expression::new(
                    K::Binary {
                        op: crate::BinaryOp::Multiply,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                ),
                vec![*count, *size],
            )
        }
        MemoryRole::Releases { .. }
        | MemoryRole::Resizes { .. }
        | MemoryRole::Measures { .. }
        | MemoryRole::Counts { .. } => {
            return None;
        }
    };
    arguments
        .iter()
        .enumerate()
        .all(|(index, argument)| counted.contains(&index) || literal(argument))
        .then_some(bytes)
}

/// A number of bytes, as the `u64` a count is worked out in.
fn wide(bytes: &Expression) -> Expression {
    Expression::new(
        K::Convert {
            to: ValueType::Fixed {
                bits: 64,
                signedness: crate::Signedness::Unsigned,
            },
            value: Box::new(bytes.clone()),
        },
        bytes.span,
    )
}

/// The bytes the call `value` asks for, as a `u64`, when it is a call of
/// a function that resizes, given the variable `name` itself as the
/// memory to resize: with the argument that says how many, as it is
/// written. Its other arguments are literals.
pub(crate) fn resized<'a>(
    roles: &BTreeMap<String, MemoryRole>,
    name: &str,
    value: &'a Expression,
) -> Option<(Expression, &'a Expression)> {
    let K::Call {
        function,
        arguments,
    } = &value.kind
    else {
        return None;
    };
    let Some(MemoryRole::Resizes { pointer, size }) = roles.get(function) else {
        return None;
    };
    let given = arguments.get(*pointer)?;
    let bytes = arguments.get(*size)?;
    (matches!(&given.kind, K::Name(given) if given == name)
        && pointer != size
        && arguments
            .iter()
            .enumerate()
            .all(|(index, argument)| index == *pointer || index == *size || literal(argument)))
    .then(|| (wide(bytes), bytes))
}

/// Whether `e` is a literal, or a literal converted to another type, so
/// that evaluating it does nothing but make a value.
pub(crate) fn literal(e: &Expression) -> bool {
    match &e.kind {
        K::Literal(_) => true,
        K::Convert { value, .. } => literal(value),
        _ => false,
    }
}

/// The value of a place, read.
pub(crate) fn read(place: Place, span: Span) -> Expression {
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
            Projection::TupleIndex(index) => K::Index {
                value: Box::new(value),
                index: Box::new(Expression::new(
                    K::Literal(Literal::Integer(index.to_string())),
                    span,
                )),
            },
        };
        value = Expression::new(kind, span);
    }
    value
}
