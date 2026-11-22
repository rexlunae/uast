use super::Dispatched;
use crate::{
    BinaryOp, Claims, Expression, ExpressionKind as K, Function, Literal, Program, Statement,
    TypeDefinition, TypeId, ValueType,
};
use std::collections::BTreeMap;

/// The functions a frontend states to be methods of an interface
/// written out ([`Claims::dispatchers`]) whose bodies are that: one
/// reads the number the record of its first argument holds and, for
/// each record stated to implement the interface
/// ([`Claims::tagged`]), calls one function on the same argument where
/// the number is that record's, and does nothing else with the
/// argument. A call of such a function is then a call of the method,
/// and its first argument a reference to the interface.
#[derive(Debug)]
pub(crate) struct Dispatch<'a> {
    /// What the frontend states.
    pub(crate) claims: &'a Claims,
    /// By the function's name.
    pub(crate) functions: BTreeMap<String, Dispatched>,
}

/// The number `e` is, when it is a constant that is not negative.
fn number(e: &Expression) -> Option<u64> {
    match &e.kind {
        K::Literal(Literal::Fixed { value, .. } | Literal::Integer(value)) => value.parse().ok(),
        _ => None,
    }
}

/// Whether `e` names the variable `name` anywhere.
fn names(e: &Expression, name: &str) -> bool {
    let mut found = false;
    crate::names::each(e, &mut |part| {
        found |= match &part.kind {
            K::Name(other) => other == name,
            K::Address(place)
            | K::Borrow { place, .. }
            | K::Measure { place, .. }
            | K::Move { place } => place.root == name,
            _ => false,
        };
    });
    found
}

impl<'a> Dispatch<'a> {
    /// Reads the functions stated, leaving out each whose body is not
    /// what is stated of it.
    pub(crate) fn read(program: &Program, claims: &'a Claims) -> Self {
        let mut functions = BTreeMap::new();
        for (name, stated) in &claims.dispatchers {
            let Some(function) = program.functions.iter().find(|f| f.name == *name) else {
                continue;
            };
            // An interface with no methods yet, of which these are the
            // methods; or one record that says which it is.
            let method_of_interface = match program.definition(stated.of) {
                Some(TypeDefinition::Interface { methods, .. }) => {
                    if !methods.is_empty()
                        || program
                            .implementations
                            .iter()
                            .any(|i| i.interface == stated.of)
                    {
                        continue;
                    }
                    true
                }
                Some(TypeDefinition::Record { .. }) if claims.tagged.contains_key(&stated.of) => {
                    false
                }
                _ => continue,
            };
            let Some(cases) =
                Self::cases(program, claims, stated.of, method_of_interface, function)
            else {
                continue;
            };
            functions.insert(
                name.clone(),
                Dispatched {
                    of: stated.of,
                    method_of_interface,
                    method: stated.method.clone(),
                    cases,
                },
            );
        }
        Self { claims, functions }
    }

    /// The function `function` calls for each record of the interface
    /// `of` (or for `of`, a record, where it is not `interface`), when
    /// its body is a method written out for them.
    fn cases(
        program: &Program,
        claims: &Claims,
        of: TypeId,
        interface: bool,
        function: &Function,
    ) -> Option<Vec<(TypeId, String)>> {
        let word = ValueType::Fixed {
            bits: 64,
            signedness: crate::Signedness::Unsigned,
        };
        let (receiver, rest) = function.parameters.split_first()?;
        if receiver.value_type != ValueType::Pointer {
            return None;
        }
        // The number is read first, from where the argument points.
        let (first, then) = function.body.split_first()?;
        let Statement::Let {
            name: tag,
            value_type: Some(tag_type),
            value,
            ..
        } = first
        else {
            return None;
        };
        let K::Load {
            value_type,
            address,
            order,
        } = &value.kind
        else {
            return None;
        };
        let read = *tag_type == word
            && *value_type == word
            && !super::reordered(*order)
            && matches!(&address.kind, K::Name(name) if *name == receiver.name);
        if !read || function.parameters.iter().any(|p| p.name == *tag) {
            return None;
        }
        // Then one call for each number, on the same arguments.
        let mut found: BTreeMap<u64, String> = BTreeMap::new();
        let mut at = 0;
        while let Some(Statement::If {
            condition,
            then_body,
            else_body,
        }) = then.get(at)
        {
            let K::Binary {
                op: BinaryOp::Equal,
                left,
                right,
            } = &condition.kind
            else {
                break;
            };
            if !matches!(&left.kind, K::Name(name) if name == tag) || !else_body.is_empty() {
                return None;
            }
            let number = number(right)?;
            let call = match then_body.as_slice() {
                [Statement::Return { value }] if function.return_type != ValueType::Unit => value,
                [
                    Statement::Evaluate { value },
                    Statement::Return { value: nothing },
                ] if function.return_type == ValueType::Unit
                    && matches!(nothing.kind, K::Literal(Literal::Unit)) =>
                {
                    value
                }
                _ => return None,
            };
            let K::Call {
                function: callee,
                arguments,
            } = &call.kind
            else {
                return None;
            };
            let same = arguments.len() == function.parameters.len()
                && arguments
                    .iter()
                    .zip(&function.parameters)
                    .all(|(a, p)| matches!(&a.kind, K::Name(name) if *name == p.name));
            let to = program.functions.iter().find(|f| f.name == *callee)?;
            let agrees = to.return_type == function.return_type
                && to.parameters.len() == function.parameters.len()
                && to
                    .parameters
                    .iter()
                    .skip(1)
                    .zip(rest)
                    .all(|(a, b)| a.value_type == b.value_type);
            if !same
                || !agrees
                || callee == &function.name
                || found.insert(number, callee.clone()).is_some()
            {
                return None;
            }
            at += 1;
        }
        // What is left runs where no record's number was found, and
        // has nothing to do with the argument.
        let mut clean = true;
        crate::names::each_statement(&then[at..], &mut |statement| {
            if let Statement::Assign { name, .. } = statement {
                clean &= *name != receiver.name && name != tag;
            }
            for expression in crate::names::expressions(statement) {
                clean &= !names(expression, &receiver.name) && !names(expression, tag);
            }
        });
        if !clean {
            return None;
        }
        // Each record of the interface has its call, and each call is
        // a record's.
        let mut cases = vec![];
        for (record, tagged) in &claims.tagged {
            let one = if interface {
                tagged.interface == of
            } else {
                *record == of
            };
            if !one {
                continue;
            }
            let first = match program.definition(*record) {
                Some(TypeDefinition::Record {
                    fields,
                    overlapping: false,
                    ..
                }) => fields.first()?,
                _ => return None,
            };
            if first.name != tagged.field || first.value_type != word {
                return None;
            }
            cases.push((*record, found.remove(&tagged.tag)?));
        }
        found.is_empty().then_some(cases)
    }

    /// Whether the record `record` is stated to implement `interface`.
    pub(crate) fn implements(&self, interface: TypeId, record: TypeId) -> bool {
        self.claims
            .tagged
            .get(&record)
            .is_some_and(|tagged| tagged.interface == interface)
    }

    /// Whether the address of a `have` may be passed, by the function
    /// `from`, as the argument at `index` of a call of `callee` that
    /// takes the address of a `want`, though a `want` is no part of a
    /// `have`: a record given as the interface it implements, or, by a
    /// method written out, the interface given as the record whose
    /// number was found, to that record's function.
    pub(crate) fn converts(
        &self,
        from: &str,
        callee: &str,
        index: usize,
        have: ValueType,
        want: ValueType,
    ) -> bool {
        let (ValueType::Aggregate(have), ValueType::Aggregate(want)) = (have, want) else {
            return false;
        };
        self.implements(want, have)
            || index == 0
                && self.functions.get(from).is_some_and(|written| {
                    written.method_of_interface
                        && written.of == have
                        && written
                            .cases
                            .iter()
                            .any(|(record, function)| *record == want && function == callee)
                })
    }

    /// Whether a load of a `value_type` at `offset` through the first
    /// parameter of the function `from`, the address of a value of
    /// `target`, is the read of the number by a method written out.
    pub(crate) fn reads_tag(
        &self,
        from: &str,
        target: ValueType,
        offset: u64,
        value_type: ValueType,
    ) -> bool {
        offset == 0
            && value_type
                == ValueType::Fixed {
                    bits: 64,
                    signedness: crate::Signedness::Unsigned,
                }
            && self
                .functions
                .get(from)
                .is_some_and(|written| ValueType::Aggregate(written.of) == target)
    }

    /// Whether the number each record stated to implement an interface
    /// holds is the one stated wherever `program`, its pointers made
    /// references, writes it: each write of the field is of that
    /// number, each value of the record written out whole has it, and
    /// nothing reaches the field any other way. A method written out
    /// finds a record by the number, and a reference to an interface by
    /// the record the value was borrowed as: they agree where every
    /// value of the record holds the record's number.
    pub(crate) fn tags_hold(program: &Program, claims: &Claims) -> bool {
        if claims.tagged.is_empty() {
            return true;
        }
        let globals: Vec<(String, ValueType)> = program
            .globals
            .iter()
            .map(|g| (g.name.clone(), g.value_type))
            .collect();
        let bodies = program
            .functions
            .iter()
            .map(|f| (f.parameters.as_slice(), &f.body))
            .chain([(&[][..], &program.body)]);
        for (parameters, body) in bodies {
            // What each variable holds; none where a name is bound to
            // values of two types.
            let mut types: BTreeMap<String, Option<ValueType>> = BTreeMap::new();
            let mut bind = |name: &str, ty: Option<ValueType>| {
                types
                    .entry(name.to_string())
                    .and_modify(|known| {
                        if *known != ty {
                            *known = None;
                        }
                    })
                    .or_insert(ty);
            };
            for (name, ty) in &globals {
                bind(name, Some(*ty));
            }
            for parameter in parameters {
                bind(&parameter.name, Some(parameter.value_type));
            }
            crate::names::each_statement(body, &mut |statement| {
                if let Statement::Let {
                    name, value_type, ..
                } = statement
                {
                    bind(name, *value_type);
                }
            });
            let mut holds = true;
            crate::names::each_statement(body, &mut |statement| {
                if let Statement::Set { place, value, .. } = statement {
                    holds &= match Self::tag_reached(program, claims, &types, place) {
                        Ok(None) => true,
                        Ok(Some(tag)) => number(value) == Some(tag),
                        Err(()) => false,
                    };
                }
                for expression in crate::names::expressions(statement) {
                    crate::names::each(expression, &mut |part| match &part.kind {
                        K::Address(place)
                        | K::Borrow { place, .. }
                        | K::Move { place }
                        | K::Measure { place, .. }
                        | K::Resize { place, .. } => {
                            holds &= Self::tag_reached(program, claims, &types, place) == Ok(None);
                        }
                        K::Record {
                            value_type: ValueType::Aggregate(record),
                            fields,
                        } => {
                            if let Some(tagged) = claims.tagged.get(record) {
                                holds &= fields.iter().any(|(name, value)| {
                                    *name == tagged.field && number(value) == Some(tagged.tag)
                                });
                            }
                        }
                        _ => {}
                    });
                }
            });
            if !holds {
                return false;
            }
        }
        true
    }

    /// The number the field `place` is must hold, when it is the field
    /// of a record that holds its number; nothing when `place` is not
    /// in such a field. An error where it is a part of one, or may be
    /// one: the type of what it is in is not known.
    fn tag_reached(
        program: &Program,
        claims: &Claims,
        types: &BTreeMap<String, Option<ValueType>>,
        place: &crate::Place,
    ) -> Result<Option<u64>, ()> {
        use crate::Projection as P;
        let mut ty = types.get(&place.root).copied().flatten();
        for (at, step) in place.path.iter().enumerate() {
            let last = at + 1 == place.path.len();
            let definition = match ty {
                Some(ValueType::Aggregate(id) | ValueType::Reference(id)) => program.definition(id),
                _ => None,
            };
            ty = match (definition, step) {
                (Some(TypeDefinition::Access { target, .. }), P::Target) => Some(*target),
                (Some(TypeDefinition::Record { fields, .. }), P::Field(name)) => {
                    if let Some(ValueType::Aggregate(record)) = ty
                        && let Some(tagged) = claims.tagged.get(&record)
                        && tagged.field == *name
                    {
                        return if last { Ok(Some(tagged.tag)) } else { Err(()) };
                    }
                    fields
                        .iter()
                        .find(|f| f.name == *name)
                        .map(|f| f.value_type)
                }
                (
                    Some(
                        TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. },
                    ),
                    P::Index(_),
                ) => Some(*element),
                // Not known: a field of the name a number is kept in
                // may be one.
                (_, P::Field(name)) if claims.tagged.values().any(|t| t.field == *name) => {
                    return Err(());
                }
                _ => None,
            };
        }
        Ok(None)
    }
}
