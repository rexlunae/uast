use crate::names::{bodies_mut, each, each_statement, expressions, expressions_mut};
use crate::read_kind::ReadKind;
use crate::{Expression, ExpressionKind, Function, Program, Signedness, Statement, ValueType};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Gives variables the types their uses show (plan step L5d); see
/// [`Program::infer_types`](crate::Program::infer_types).
pub(crate) struct Retyper;

/// The new type of each variable whose type changes, by function, `None` standing
/// for the top-level body.
type Changes = BTreeMap<Option<usize>, BTreeMap<String, ValueType>>;

/// A body, by function as in [`Changes`], with the type of each variable it binds.
type Body<'a> = (Option<usize>, BTreeMap<String, ValueType>, &'a [Statement]);

fn convert(to: ValueType, value: Expression) -> Expression {
    let span = value.span;
    Expression::new(
        ExpressionKind::Convert {
            to,
            value: Box::new(value),
        },
        span,
    )
}

/// Records how `expression` reads each variable, where it stands as an address when
/// `address` holds.
fn collect(expression: &Expression, address: bool, out: &mut HashMap<String, Vec<ReadKind>>) {
    match &expression.kind {
        ExpressionKind::Convert {
            to: ValueType::Fixed { bits, signedness },
            value,
        } if matches!(value.kind, ExpressionKind::Name(_)) => {
            let ExpressionKind::Name(name) = &value.kind else {
                unreachable!("a name")
            };
            out.entry(name.clone()).or_default().push(ReadKind::Narrow {
                bits: *bits,
                signedness: *signedness,
            });
        }
        ExpressionKind::Convert {
            to: ValueType::Pointer,
            value,
        } => collect(value, true, out),
        ExpressionKind::Binary {
            op: crate::BinaryOp::Add | crate::BinaryOp::Subtract,
            left,
            right,
        } if address => {
            collect(left, true, out);
            collect(right, false, out);
        }
        ExpressionKind::Name(name) => out.entry(name.clone()).or_default().push(if address {
            ReadKind::Address
        } else {
            ReadKind::Whole
        }),
        ExpressionKind::Literal(_) => {}
        ExpressionKind::Binary { left, right, .. } => {
            collect(left, false, out);
            collect(right, false, out);
        }
        ExpressionKind::Unary { operand, .. } => collect(operand, false, out),
        ExpressionKind::Call { arguments, .. } => {
            for argument in arguments {
                collect(argument, false, out);
            }
        }
        ExpressionKind::FunctionAddress { .. } => {}
        ExpressionKind::CallAddress {
            address, arguments, ..
        } => {
            collect(address, false, out);
            for argument in arguments {
                collect(argument, false, out);
            }
        }
        ExpressionKind::Convert { value, .. } => collect(value, false, out),
        ExpressionKind::Load { address, .. } => collect(address, false, out),
        ExpressionKind::Field { .. }
        | ExpressionKind::Index { .. }
        | ExpressionKind::Record { .. }
        | ExpressionKind::Array { .. }
        | ExpressionKind::Zero(_)
        | ExpressionKind::Address(_)
        | ExpressionKind::Target { .. }
        | ExpressionKind::Own { .. }
        | ExpressionKind::Repeat { .. }
        | ExpressionKind::Resize { .. }
        | ExpressionKind::Text { .. }
        | ExpressionKind::Measure { .. }
        | ExpressionKind::Count { .. }
        | ExpressionKind::Duplicate { .. }
        | ExpressionKind::Move { .. }
        | ExpressionKind::Borrow { .. }
        | ExpressionKind::New { .. }
        | ExpressionKind::Sequence { .. }
        | ExpressionKind::Length { .. }
        | ExpressionKind::Map { .. }
        | ExpressionKind::Tuple { .. }
        | ExpressionKind::Function { .. }
        | ExpressionKind::Invoke { .. }
        | ExpressionKind::Conditional { .. }
        | ExpressionKind::Slice { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Namespace { .. }
        | ExpressionKind::Class { .. }
        | ExpressionKind::Bound { .. }
        | ExpressionKind::Assign { .. }
        | ExpressionKind::CheckedBinary { .. }
        | ExpressionKind::CheckedUnary { .. }
        | ExpressionKind::Variant { .. }
        | ExpressionKind::Some { .. }
        | ExpressionKind::None { .. }
        | ExpressionKind::Closure { .. }
        | ExpressionKind::CallValue { .. }
        | ExpressionKind::Share { .. }
        | ExpressionKind::CloneRef { .. }
        | ExpressionKind::Downgrade { .. }
        | ExpressionKind::Upgrade { .. }
        | ExpressionKind::CellNew { .. }
        | ExpressionKind::CellGet { .. }
        | ExpressionKind::CellSet { .. }
        | ExpressionKind::IsInstance { .. }
        | ExpressionKind::Downcast { .. }
        | ExpressionKind::Await { .. }
        | ExpressionKind::Yield { .. }
        | ExpressionKind::Atomic { .. }
        | ExpressionKind::VolatileLoad { .. }
        | ExpressionKind::Spawn { .. }
        | ExpressionKind::Join { .. }
        | ExpressionKind::ChannelNew { .. }
        | ExpressionKind::Send { .. }
        | ExpressionKind::Receive { .. }
        | ExpressionKind::TypedTuple { .. }
        | ExpressionKind::TypedMap { .. }
        | ExpressionKind::SetLiteral { .. }
        | ExpressionKind::MapGet { .. }
        | ExpressionKind::MapContains { .. }
        | ExpressionKind::ContainerLen { .. } => {
            // Bodies with these are not retyped; what they read is read whole.
            let mut names = std::collections::BTreeSet::new();
            crate::names::reads(expression, &mut names);
            for name in names {
                out.entry(name).or_default().push(ReadKind::Whole);
            }
        }
    }
}

/// How `body` reads each variable, when the variables `pointers` hold addresses.
fn reads(body: &[Statement], pointers: &HashSet<String>) -> HashMap<String, Vec<ReadKind>> {
    let mut out = HashMap::new();
    each_statement(body, &mut |statement| match statement {
        Statement::Let { name, value, .. } | Statement::Assign { name, value, .. } => {
            collect(value, pointers.contains(name), &mut out);
        }
        _ => {
            for expression in expressions(statement) {
                collect(expression, false, &mut out);
            }
        }
    });
    out
}

/// The type of each variable `body` binds, with `parameters`, or `None` when it binds
/// one name twice or leaves a binding's type unstated.
fn variables(
    parameters: &[crate::Parameter],
    body: &[Statement],
) -> Option<BTreeMap<String, ValueType>> {
    let mut types = BTreeMap::new();
    let mut fine = true;
    for parameter in parameters {
        fine &= types
            .insert(parameter.name.clone(), parameter.value_type)
            .is_none();
    }
    each_statement(body, &mut |statement| {
        if let Statement::Let {
            name, value_type, ..
        } = statement
        {
            match value_type {
                Some(value_type) => fine &= types.insert(name.clone(), *value_type).is_none(),
                None => fine = false,
            }
        }
    });
    fine.then_some(types)
}

impl Retyper {
    /// Retypes `program` until nothing changes. A step that would leave a checked
    /// program failing its check is undone.
    pub(crate) fn program(program: &mut Program) {
        let checked = program.check().is_ok();
        let steps: [fn(&Program) -> Changes; 3] = [Self::narrow, Self::sign, Self::point];
        // Each step only narrows, signs or points, so the rounds end.
        loop {
            let mut changed = false;
            for step in steps {
                let mut changes = step(program);
                Self::keep_addressed(program, &mut changes);
                if changes.values().all(BTreeMap::is_empty) {
                    continue;
                }
                let before = program.clone();
                Self::apply(program, &changes);
                program.simplify();
                if checked && program.check().is_err() {
                    *program = before;
                } else {
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// The bodies of `program` with their parameters and the types they bind.
    /// Bodies that use records, arrays, addresses or globals keep their types.
    fn each(program: &Program) -> Vec<Body<'_>> {
        let globals: HashSet<&str> = program.globals.iter().map(|g| g.name.as_str()).collect();
        let mut out = Vec::new();
        for (index, function) in program.functions.iter().enumerate() {
            if !crate::names::plain(&function.body, &globals)
                || function.parameters.iter().any(|p| {
                    matches!(
                        p.value_type,
                        ValueType::Aggregate(_) | ValueType::Reference(_)
                    )
                })
            {
                continue;
            }
            if let Some(types) = variables(&function.parameters, &function.body) {
                out.push((Some(index), types, function.body.as_slice()));
            }
        }
        if !crate::names::plain(&program.body, &globals) {
            return out;
        }
        if let Some(types) = variables(&[], &program.body) {
            out.push((None, types, program.body.as_slice()));
        }
        out
    }

    /// Variables read only as their low bits become as wide as the most of them read.
    fn narrow(program: &Program) -> Changes {
        let mut changes = Changes::new();
        for (index, types, body) in Self::each(program) {
            let reads = reads(body, &HashSet::new());
            let changed = changes.entry(index).or_default();
            for (name, value_type) in &types {
                let ValueType::Fixed { bits: width, .. } = value_type else {
                    continue;
                };
                let Some(kinds) = reads.get(name) else {
                    continue;
                };
                let widest = kinds.iter().try_fold(0, |widest, kind| match kind {
                    ReadKind::Narrow { bits, .. } => Some(widest.max(*bits)),
                    _ => None,
                });
                if let Some(bits) = widest.filter(|bits| *bits < *width) {
                    changed.insert(
                        name.clone(),
                        ValueType::Fixed {
                            bits,
                            signedness: Signedness::Unsigned,
                        },
                    );
                }
            }
        }
        changes
    }

    /// Variables only ever read as signed, at their full width, become signed.
    fn sign(program: &Program) -> Changes {
        let mut changes = Changes::new();
        for (index, types, body) in Self::each(program) {
            let reads = reads(body, &HashSet::new());
            let changed = changes.entry(index).or_default();
            for (name, value_type) in &types {
                let ValueType::Fixed {
                    bits: width,
                    signedness: Signedness::Unsigned,
                } = *value_type
                else {
                    continue;
                };
                let signed = ReadKind::Narrow {
                    bits: width,
                    signedness: Signedness::Signed,
                };
                if reads
                    .get(name)
                    .is_some_and(|kinds| kinds.iter().all(|kind| *kind == signed))
                {
                    changed.insert(
                        name.clone(),
                        ValueType::Fixed {
                            bits: width,
                            signedness: Signedness::Signed,
                        },
                    );
                }
            }
        }
        changes
    }

    /// Variables read only as addresses, and at least once, become pointers: the
    /// largest such set, since a variable copied into one counts as read as an address
    /// only while that one does. Only variables of 64 bits or more qualify: a narrower
    /// one's address arithmetic wraps at its own width, which a pointer's does not.
    fn point(program: &Program) -> Changes {
        let mut changes = Changes::new();
        for (index, types, body) in Self::each(program) {
            let mut pointers: HashSet<String> = types
                .iter()
                .filter(|(_, value_type)| {
                    matches!(value_type, ValueType::Fixed { bits, .. } if *bits >= 64)
                })
                .map(|(name, _)| name.clone())
                .collect();
            loop {
                let reads = reads(body, &pointers);
                let before = pointers.len();
                pointers.retain(|name| {
                    reads
                        .get(name)
                        .is_some_and(|kinds| kinds.iter().all(|kind| *kind == ReadKind::Address))
                });
                if pointers.len() == before {
                    break;
                }
            }
            changes
                .entry(index)
                .or_default()
                .extend(pointers.into_iter().map(|name| (name, ValueType::Pointer)));
        }
        changes
    }

    /// Drops the changes to the parameters of functions whose address is
    /// taken: a call through an address passes what the function's type
    /// says, so the type stays as it is.
    fn keep_addressed(program: &Program, changes: &mut Changes) {
        let mut addressed = HashSet::new();
        let mut visit = |statement: &Statement| {
            for e in expressions(statement) {
                each(e, &mut |e| {
                    if let ExpressionKind::FunctionAddress { name } = &e.kind {
                        addressed.insert(name.clone());
                    }
                });
            }
        };
        each_statement(&program.body, &mut visit);
        for function in &program.functions {
            each_statement(&function.body, &mut visit);
        }
        for (index, function) in program.functions.iter().enumerate() {
            if !addressed.contains(&function.name) {
                continue;
            }
            if let Some(changed) = changes.get_mut(&Some(index)) {
                for parameter in &function.parameters {
                    changed.remove(&parameter.name);
                }
            }
        }
    }

    /// Gives each changed variable its new type: its binding or parameter declares it,
    /// each write converts to it, and each call passes a changed parameter converted.
    fn apply(program: &mut Program, changes: &Changes) {
        let mut parameters: HashMap<String, Vec<Option<ValueType>>> = HashMap::new();
        for (index, changed) in changes {
            let Some(index) = index else { continue };
            let function: &mut Function = &mut program.functions[*index];
            let mut types = Vec::new();
            for parameter in &mut function.parameters {
                let new = changed.get(&parameter.name).copied();
                if let Some(new) = new {
                    parameter.value_type = new;
                }
                types.push(new);
            }
            if types.iter().any(Option::is_some) {
                parameters.insert(function.name.clone(), types);
            }
        }
        let empty = BTreeMap::new();
        for (index, function) in program.functions.iter_mut().enumerate() {
            let changed = changes.get(&Some(index)).unwrap_or(&empty);
            Self::body(&mut function.body, changed, &parameters);
        }
        let changed = changes.get(&None).unwrap_or(&empty);
        Self::body(&mut program.body, changed, &parameters);
    }

    fn body(
        body: &mut [Statement],
        changed: &BTreeMap<String, ValueType>,
        parameters: &HashMap<String, Vec<Option<ValueType>>>,
    ) {
        for statement in body {
            match statement {
                Statement::Let {
                    name,
                    value_type,
                    value,
                    ..
                } => {
                    if let Some(new) = changed.get(name) {
                        *value_type = Some(*new);
                        *value = convert(*new, value.clone());
                    }
                }
                Statement::Assign { name, value, .. } => {
                    if let Some(new) = changed.get(name) {
                        *value = convert(*new, value.clone());
                    }
                }
                _ => {}
            }
            for expression in expressions_mut(statement) {
                Self::calls(expression, parameters);
            }
            for inner in bodies_mut(statement) {
                Self::body(inner, changed, parameters);
            }
        }
    }

    /// Converts the arguments `expression`'s calls pass to changed parameters.
    fn calls(expression: &mut Expression, parameters: &HashMap<String, Vec<Option<ValueType>>>) {
        match &mut expression.kind {
            ExpressionKind::Call {
                function,
                arguments,
            } => {
                for argument in arguments.iter_mut() {
                    Self::calls(argument, parameters);
                }
                if let Some(types) = parameters.get(function.as_str()) {
                    for (argument, new) in arguments.iter_mut().zip(types) {
                        if let Some(new) = new {
                            *argument = convert(*new, argument.clone());
                        }
                    }
                }
            }
            ExpressionKind::Literal(_)
            | ExpressionKind::Name(_)
            | ExpressionKind::FunctionAddress { .. } => {}
            ExpressionKind::CallAddress {
                address, arguments, ..
            } => {
                Self::calls(address, parameters);
                for argument in arguments.iter_mut() {
                    Self::calls(argument, parameters);
                }
            }
            ExpressionKind::Binary { left, right, .. } => {
                Self::calls(left, parameters);
                Self::calls(right, parameters);
            }
            ExpressionKind::Unary { operand, .. } => Self::calls(operand, parameters),
            ExpressionKind::Convert { value, .. } => Self::calls(value, parameters),
            ExpressionKind::Load { address, .. } => Self::calls(address, parameters),
            ExpressionKind::Target { reference } => Self::calls(reference, parameters),
            ExpressionKind::Own { value, .. } => Self::calls(value, parameters),
            ExpressionKind::Repeat { value, count, .. }
            | ExpressionKind::Resize { value, count, .. } => {
                Self::calls(value, parameters);
                Self::calls(count, parameters);
            }
            ExpressionKind::Field { value, .. } => Self::calls(value, parameters),
            ExpressionKind::Index { value, index } => {
                Self::calls(value, parameters);
                Self::calls(index, parameters);
            }
            ExpressionKind::Record { fields, .. } => {
                for (_, field) in fields {
                    Self::calls(field, parameters);
                }
            }
            ExpressionKind::Array { elements, .. } => {
                for (_, element) in elements {
                    Self::calls(element, parameters);
                }
            }
            ExpressionKind::Zero(_) | ExpressionKind::Text { .. } => {}
            ExpressionKind::Address(place)
            | ExpressionKind::Measure { place, .. }
            | ExpressionKind::Count { place, .. }
            | ExpressionKind::Duplicate { place, .. }
            | ExpressionKind::Move { place }
            | ExpressionKind::Borrow { place, .. } => {
                for step in &mut place.path {
                    if let crate::Projection::Index(index) = step {
                        Self::calls(index, parameters);
                    }
                }
            }
            ExpressionKind::New { fields, .. } => {
                for (_, field) in fields {
                    Self::calls(field, parameters);
                }
            }
            ExpressionKind::Sequence { elements, .. } => {
                for element in elements {
                    Self::calls(element, parameters);
                }
            }
            ExpressionKind::Length { value, .. } => Self::calls(value, parameters),
            // Dynamic expressions call by value, not by name; nothing to convert.
            ExpressionKind::Map { .. }
            | ExpressionKind::Tuple { .. }
            | ExpressionKind::Function { .. }
            | ExpressionKind::Invoke { .. }
            | ExpressionKind::Conditional { .. }
            | ExpressionKind::Slice { .. }
            | ExpressionKind::Import { .. }
            | ExpressionKind::Namespace { .. }
            | ExpressionKind::Class { .. }
            | ExpressionKind::Bound { .. }
            | ExpressionKind::Assign { .. }
            | ExpressionKind::CheckedBinary { .. }
            | ExpressionKind::CheckedUnary { .. }
            | ExpressionKind::Variant { .. }
            | ExpressionKind::Some { .. }
            | ExpressionKind::None { .. }
            | ExpressionKind::Closure { .. }
            | ExpressionKind::CallValue { .. }
            | ExpressionKind::Share { .. }
            | ExpressionKind::CloneRef { .. }
            | ExpressionKind::Downgrade { .. }
            | ExpressionKind::Upgrade { .. }
            | ExpressionKind::CellNew { .. }
            | ExpressionKind::CellGet { .. }
            | ExpressionKind::CellSet { .. }
            | ExpressionKind::IsInstance { .. }
            | ExpressionKind::Downcast { .. }
            | ExpressionKind::Await { .. }
            | ExpressionKind::Yield { .. }
            | ExpressionKind::Atomic { .. }
            | ExpressionKind::VolatileLoad { .. }
            | ExpressionKind::Spawn { .. }
            | ExpressionKind::Join { .. }
            | ExpressionKind::ChannelNew { .. }
            | ExpressionKind::Send { .. }
            | ExpressionKind::Receive { .. }
            | ExpressionKind::TypedTuple { .. }
            | ExpressionKind::TypedMap { .. }
            | ExpressionKind::SetLiteral { .. }
            | ExpressionKind::MapGet { .. }
            | ExpressionKind::MapContains { .. }
            | ExpressionKind::ContainerLen { .. } => {}
        }
    }
}
