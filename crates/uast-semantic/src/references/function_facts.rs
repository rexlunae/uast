use super::{Indexed, ReturnSource};
use crate::{BinaryOp, Expression, ExpressionKind as K, Literal, Program, UnaryOp, ValueType};
use std::collections::HashMap;

/// What is known of one function's variables while its pointers are looked at.
#[derive(Debug, Clone, Default)]
pub(crate) struct FunctionFacts {
    /// How many times each name is bound, as a parameter or by a `Let`.
    pub(crate) bound: HashMap<String, usize>,
    /// The type of each name bound once, when its binding states it.
    pub(crate) types: HashMap<String, ValueType>,
    /// For each pointer variable that is a candidate or a constant number
    /// of bytes on from one: the candidate's number and that many bytes.
    pub(crate) origins: HashMap<String, (usize, u64)>,
    /// For each pointer variable bound once to the address of an element
    /// of a candidate's run, at an index that is not a constant: the
    /// candidate's number, the bytes a step of the index moves by, and
    /// the constant number of bytes on from the element. The variable
    /// stands for the index.
    pub(crate) walked: HashMap<String, (usize, u64, u64)>,
    /// Whether the function holds statements or expressions only an
    /// evaluator runs, which are not looked into.
    pub(crate) dynamic: bool,
    /// What each `Return` of the function gives.
    pub(crate) returns: Vec<ReturnSource>,
    /// How many calls the function makes of each function, by name.
    pub(crate) called: HashMap<String, usize>,
}

impl FunctionFacts {
    /// The candidate a comparison tests for null, and whether the
    /// comparison holds when it is null, when `condition` is one.
    pub(crate) fn null_test(&self, condition: &Expression) -> Option<(usize, bool)> {
        if let K::Unary {
            op: UnaryOp::Not,
            operand,
        } = &condition.kind
        {
            return self
                .null_test(operand)
                .map(|(candidate, null)| (candidate, !null));
        }
        let K::Binary {
            op: op @ (BinaryOp::Equal | BinaryOp::NotEqual),
            left,
            right,
        } = &condition.kind
        else {
            return None;
        };
        let (name, other) = match (&left.kind, &right.kind) {
            (K::Name(name), _) => (name, right),
            (_, K::Name(name)) => (name, left),
            _ => return None,
        };
        let (candidate, offset) = self.origins.get(name).copied()?;
        (offset == 0 && super::is_null(other)).then_some((candidate, *op == BinaryOp::Equal))
    }

    pub(crate) fn bound_once(&self, name: &str) -> bool {
        self.bound.get(name) == Some(&1)
    }

    /// The candidate and offset `address` is, when it is the name of a
    /// pointer with an origin, or such an address plus a constant that is
    /// not negative.
    pub(crate) fn origin(&self, address: &Expression) -> Option<(usize, u64)> {
        match &address.kind {
            K::Name(name) => self.origins.get(name).copied(),
            K::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } => {
                let (candidate, offset) = self.origin(left)?;
                let K::Literal(Literal::Fixed { value, .. }) = &right.kind else {
                    return None;
                };
                let more: u64 = value.parse().ok()?;
                Some((candidate, offset.checked_add(more)?))
            }
            _ => None,
        }
    }

    /// What `address` is when it is the address of an element of a
    /// candidate's run at an index that is not a constant: a pointer with
    /// an origin, plus an integer, or an integer times a constant, plus
    /// constants that are not negative; or a variable bound to such an
    /// address, plus such constants.
    pub(crate) fn indexed(&self, program: &Program, address: &Expression) -> Option<Indexed> {
        fn terms<'a>(e: &'a Expression, out: &mut Vec<&'a Expression>) {
            match &e.kind {
                K::Binary {
                    op: BinaryOp::Add,
                    left,
                    right,
                } => {
                    terms(left, out);
                    terms(right, out);
                }
                _ => out.push(e),
            }
        }
        let constant = |e: &Expression| match &e.kind {
            K::Literal(Literal::Fixed { value, .. }) => value.parse::<u64>().ok(),
            _ => None,
        };
        let mut parts = vec![];
        terms(address, &mut parts);
        let mut base: Option<usize> = None;
        let mut index: Option<(Expression, u64)> = None;
        let mut offset = 0u64;
        for part in parts {
            if let Some(more) = constant(part) {
                offset = offset.checked_add(more)?;
                continue;
            }
            match &part.kind {
                K::Literal(_) => return None,
                K::Name(name) if self.origins.contains_key(name) => {
                    let (candidate, more) = self.origins[name];
                    if base.replace(candidate).is_some() {
                        return None;
                    }
                    offset = offset.checked_add(more)?;
                }
                K::Name(name) if self.walked.contains_key(name) => {
                    let (candidate, scale, more) = self.walked[name];
                    if base.replace(candidate).is_some()
                        || index.replace((part.clone(), scale)).is_some()
                    {
                        return None;
                    }
                    offset = offset.checked_add(more)?;
                }
                K::Binary {
                    op: BinaryOp::Multiply,
                    left,
                    right,
                } if constant(left).is_some() != constant(right).is_some() => {
                    let (by, scale) = match (constant(left), constant(right)) {
                        (Some(scale), _) => (right, scale),
                        (_, Some(scale)) => (left, scale),
                        _ => return None,
                    };
                    if index.replace(((**by).clone(), scale)).is_some() {
                        return None;
                    }
                }
                _ => {
                    if index.replace((part.clone(), 1)).is_some() {
                        return None;
                    }
                }
            }
        }
        let (index, scale) = index?;
        let walked = matches!(&index.kind, K::Name(name) if self.walked.contains_key(name));
        if !walked && !matches!(self.type_of(program, &index), Some(ValueType::Fixed { .. })) {
            return None;
        }
        Some(Indexed {
            candidate: base?,
            scale,
            index,
            offset,
        })
    }

    /// The type of `expression`, when it can be told without doubt.
    pub(crate) fn type_of(&self, program: &Program, expression: &Expression) -> Option<ValueType> {
        match &expression.kind {
            K::Literal(Literal::Fixed {
                bits, signedness, ..
            }) => Some(ValueType::Fixed {
                bits: *bits,
                signedness: *signedness,
            }),
            K::Literal(Literal::Boolean(_)) => Some(ValueType::Boolean),
            K::Literal(Literal::Float(_)) => Some(ValueType::Float),
            K::Literal(_) => None,
            K::Name(name) => match self.bound.get(name) {
                Some(1) => self.types.get(name).copied(),
                Some(_) => None,
                None => program
                    .globals
                    .iter()
                    .find(|g| g.name == *name)
                    .map(|g| g.value_type)
                    .or_else(|| {
                        program
                            .declarations
                            .iter()
                            .find(|d| d.name == *name && !d.kind.is_function())
                            .map(|d| d.return_type)
                    }),
            },
            K::Convert { to, .. } => Some(*to),
            K::Target { reference } => match self.type_of(program, reference)? {
                ValueType::Reference(id) => match program.definition(id)? {
                    crate::TypeDefinition::Access { target, .. } => Some(*target),
                    _ => None,
                },
                _ => None,
            },
            K::Load { value_type, .. }
            | K::Record { value_type, .. }
            | K::Array { value_type, .. }
            | K::Zero(value_type)
            | K::Borrow { value_type, .. } => Some(*value_type),
            K::CallAddress { return_type, .. } => Some(*return_type),
            K::Address(_) | K::FunctionAddress { .. } => Some(ValueType::Pointer),
            K::Call { function, .. } => program
                .functions
                .iter()
                .find(|f| f.name == *function)
                .map(|f| f.return_type)
                .or_else(|| {
                    program
                        .declarations
                        .iter()
                        .find(|d| d.name == *function)
                        .map(|d| d.return_type)
                }),
            K::Unary { op, operand } => match op {
                UnaryOp::Not => Some(ValueType::Boolean),
                UnaryOp::Negate | UnaryOp::BitNot => self.type_of(program, operand),
            },
            K::Binary { op, left, right } => {
                let left_type = self.type_of(program, left)?;
                match op {
                    BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual
                        if !matches!(left_type, ValueType::Vector { .. }) =>
                    {
                        Some(ValueType::Boolean)
                    }
                    BinaryOp::And | BinaryOp::Or => Some(ValueType::Boolean),
                    BinaryOp::Add if self.type_of(program, right)? == ValueType::Pointer => {
                        Some(ValueType::Pointer)
                    }
                    _ => Some(left_type),
                }
            }
            K::Field { value, field } => {
                let ValueType::Aggregate(id) = self.type_of(program, value)? else {
                    return None;
                };
                match program.definition(id)? {
                    crate::TypeDefinition::Record { fields, .. } => fields
                        .iter()
                        .find(|f| f.name == *field)
                        .map(|f| f.value_type),
                    _ => None,
                }
            }
            K::Index { value, .. } => match self.type_of(program, value)? {
                ValueType::Aggregate(id) => match program.definition(id)? {
                    crate::TypeDefinition::Array { element, .. }
                    | crate::TypeDefinition::Run { element, .. } => Some(*element),
                    _ => None,
                },
                ValueType::Vector {
                    bits, signedness, ..
                } => Some(ValueType::Fixed { bits, signedness }),
                _ => None,
            },
            _ => None,
        }
    }
}
