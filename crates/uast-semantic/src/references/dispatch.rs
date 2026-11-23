use super::{Declined, Dispatched, Made};
use crate::{
    BinaryOp, Claims, Expression, ExpressionKind as K, Fallback, FallbackReason, Function, Literal,
    Program, Statement, Tagged, TypeDefinition, TypeId, ValueType,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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
        // Read once for every function stated: each function by its
        // name (the first of a name), the interfaces implemented
        // already, and the records stated of each interface, in order.
        let mut named: HashMap<&str, &Function> = HashMap::new();
        for f in program.functions.iter().rev() {
            named.insert(f.name.as_str(), f);
        }
        let implemented: HashSet<TypeId> = program
            .implementations
            .iter()
            .map(|i| i.interface)
            .collect();
        let mut records: HashMap<TypeId, Vec<(TypeId, &Tagged)>> = HashMap::new();
        for (record, tagged) in &claims.tagged {
            records
                .entry(tagged.interface)
                .or_default()
                .push((*record, tagged));
        }
        for (name, stated) in &claims.dispatchers {
            let Some(function) = named.get(name.as_str()).copied() else {
                continue;
            };
            // An interface with no methods yet, of which these are the
            // methods; or one record that says which it is.
            let method_of_interface = match program.definition(stated.of) {
                Some(TypeDefinition::Interface { methods, .. }) => {
                    if !methods.is_empty() || implemented.contains(&stated.of) {
                        continue;
                    }
                    true
                }
                Some(TypeDefinition::Record { .. }) if claims.tagged.contains_key(&stated.of) => {
                    false
                }
                _ => continue,
            };
            // Each record of the interface, or the one record, which
            // is stated `tagged`.
            let one;
            let of: &[(TypeId, &Tagged)] = if method_of_interface {
                records.get(&stated.of).map_or(&[], Vec::as_slice)
            } else {
                one = [(stated.of, &claims.tagged[&stated.of])];
                &one
            };
            let Some(cases) = Self::cases(program, &named, of, function) else {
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

    /// The function `function` calls for each record `of`, each with
    /// what is stated of it (those of an interface, or one record), when
    /// its body is a method written out for them. `named` is each
    /// function of the program by its name.
    fn cases(
        program: &Program,
        named: &HashMap<&str, &Function>,
        of: &[(TypeId, &Tagged)],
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
            let to = named.get(callee.as_str()).copied()?;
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
        for (record, tagged) in of {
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

    /// The interfaces `program`, its pointers made references, has
    /// methods of because they were stated written out (by
    /// `claims.dispatchers`), and the records stated to hold a number
    /// that it goes by, with what is stated of each: those of such an
    /// interface, to which a value is lent by the record it is borrowed
    /// as; and those with a method written out for the one record that
    /// is no longer in the program (`direct` pairs each such method with
    /// the function it called), a call of which is now a call of that
    /// function. An interface no record is stated to implement is among
    /// them: a method written out for it does what it does where no
    /// number is found for every value it is given, which only a value
    /// the program did not make reaches. A record of an interface no
    /// method was made of is found by its number as before, by the
    /// functions that read it: nothing is asked of it.
    pub(crate) fn made<'c>(
        program: &Program,
        claims: &'c Claims,
        direct: &[(String, String)],
    ) -> Made<'c> {
        if claims.tagged.is_empty() && claims.dispatchers.is_empty() {
            return Made::default();
        }
        // What the claims state of: an interface a method was stated
        // of, or a record of.
        let stated: BTreeSet<TypeId> = claims
            .dispatchers
            .values()
            .map(|stated| stated.of)
            .chain(claims.tagged.values().map(|stated| stated.interface))
            .collect();
        let mut interfaces: BTreeSet<TypeId> = stated
            .into_iter()
            .filter(|id| {
                matches!(
                    program.definition(*id),
                    Some(TypeDefinition::Interface { methods, .. }) if !methods.is_empty()
                )
            })
            .collect();
        if !direct.is_empty() {
            let functions: HashSet<&str> =
                program.functions.iter().map(|f| f.name.as_str()).collect();
            for (written, _) in direct {
                if !functions.contains(written.as_str())
                    && let Some(stated) = claims.dispatchers.get(written)
                    && let Some(tagged) = claims.tagged.get(&stated.of)
                {
                    interfaces.insert(tagged.interface);
                }
            }
        }
        let records = claims
            .tagged
            .iter()
            .filter(|(_, tagged)| interfaces.contains(&tagged.interface))
            .map(|(record, tagged)| (*record, tagged))
            .collect();
        Made {
            records,
            interfaces,
        }
    }

    /// Where `program`, its pointers made references, does not hold a
    /// record of `tagged` to the number stated of it: each write of the
    /// field that is not of that number, each value of the record
    /// written out whole without it, and each place that reaches the
    /// field any other way (borrowed, addressed, moved, measured or
    /// resized), with its function, the variable it is reached by and
    /// the interface the record implements. A method written out finds
    /// a record by the number, and a reference to an interface by the
    /// record the value was borrowed as: they agree where every value
    /// of the record holds the record's number, so the interface of a
    /// record named here is not made.
    pub(crate) fn unheld(program: &Program, tagged: &BTreeMap<TypeId, &Tagged>) -> Vec<Declined> {
        if tagged.is_empty() {
            return vec![];
        }
        let globals: HashMap<&str, ValueType> = program
            .globals
            .iter()
            .map(|g| (g.name.as_str(), g.value_type))
            .collect();
        let bodies = program
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f.parameters.as_slice(), &f.body))
            .chain([("", &[][..], &program.body)]);
        // The fields of each record a place names, by name, found once;
        // and the interfaces of the records that keep their number in a
        // field of each name.
        let offsets = super::Offsets::default();
        let mut kept_in: HashMap<&str, BTreeSet<TypeId>> = HashMap::new();
        for stated in tagged.values() {
            kept_in
                .entry(stated.field.as_str())
                .or_default()
                .insert(stated.interface);
        }
        let mut declined: Vec<Declined> = vec![];
        for (function, parameters, body) in bodies {
            // What each variable the body binds holds; none where a
            // name is bound to values of two types, a global's among
            // them. A name the body does not bind is a global's.
            let mut types: HashMap<String, Option<ValueType>> = HashMap::new();
            let mut bind = |name: &str, ty: Option<ValueType>| {
                let ty = ty.filter(|ty| globals.get(name).is_none_or(|global| global == ty));
                types
                    .entry(name.to_string())
                    .and_modify(|known| {
                        if *known != ty {
                            *known = None;
                        }
                    })
                    .or_insert(ty);
            };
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
            let root = |name: &str| match types.get(name) {
                Some(ty) => *ty,
                None => globals.get(name).copied(),
            };
            let mut unheld = |name: &str, interfaces: BTreeSet<TypeId>| {
                declined.push(Declined {
                    fallback: Fallback {
                        function: function.to_string(),
                        name: name.to_string(),
                        reason: FallbackReason::Renumbered,
                    },
                    interfaces,
                });
            };
            crate::names::each_statement(body, &mut |statement| {
                if let Statement::Set { place, value, .. } = statement {
                    match Self::tag_reached(program, &offsets, tagged, &kept_in, &root, place) {
                        Ok(None) => {}
                        Ok(Some(stated)) if number(value) == Some(stated.tag) => {}
                        Ok(Some(stated)) => unheld(&place.root, BTreeSet::from([stated.interface])),
                        Err(interfaces) => unheld(&place.root, interfaces),
                    }
                }
                for expression in crate::names::expressions(statement) {
                    crate::names::each(expression, &mut |part| match &part.kind {
                        K::Address(place)
                        | K::Borrow { place, .. }
                        | K::Move { place }
                        | K::Measure { place, .. }
                        | K::Resize { place, .. } => {
                            match Self::tag_reached(
                                program, &offsets, tagged, &kept_in, &root, place,
                            ) {
                                Ok(None) => {}
                                Ok(Some(stated)) => {
                                    unheld(&place.root, BTreeSet::from([stated.interface]));
                                }
                                Err(interfaces) => unheld(&place.root, interfaces),
                            }
                        }
                        K::Record {
                            value_type: ValueType::Aggregate(record),
                            fields,
                        } => {
                            if let Some(stated) = tagged.get(record)
                                && !fields.iter().any(|(name, value)| {
                                    *name == stated.field && number(value) == Some(stated.tag)
                                })
                            {
                                // By its record.
                                let name = match program.definition(*record) {
                                    Some(TypeDefinition::Record { name, .. }) => name.as_str(),
                                    _ => "",
                                };
                                unheld(name, BTreeSet::from([stated.interface]));
                            }
                        }
                        _ => {}
                    });
                }
            });
        }
        declined
    }

    /// What is stated of the record whose number the field `place` is
    /// holds; nothing when `place` is not in such a field. An error
    /// where it is a part of one, or may be one, the type of what it is
    /// in not being known: the interfaces of the records it may be of,
    /// those that keep their number in a field of its name (`kept_in`).
    /// Each field is found by its name in `offsets`.
    fn tag_reached<'t>(
        program: &Program,
        offsets: &super::Offsets,
        tagged: &BTreeMap<TypeId, &'t Tagged>,
        kept_in: &HashMap<&str, BTreeSet<TypeId>>,
        root: &impl Fn(&str) -> Option<ValueType>,
        place: &crate::Place,
    ) -> Result<Option<&'t Tagged>, BTreeSet<TypeId>> {
        use crate::Projection as P;
        let mut ty = root(&place.root);
        for (at, step) in place.path.iter().enumerate() {
            let last = at + 1 == place.path.len();
            let (id, definition) = match ty {
                Some(ValueType::Aggregate(id) | ValueType::Reference(id)) => {
                    (Some(id), program.definition(id))
                }
                _ => (None, None),
            };
            ty = match (definition, step) {
                (Some(TypeDefinition::Access { target, .. }), P::Target) => Some(*target),
                (Some(TypeDefinition::Record { .. }), P::Field(name)) => {
                    if let Some(ValueType::Aggregate(record)) = ty
                        && let Some(stated) = tagged.get(&record)
                        && stated.field == *name
                    {
                        return if last {
                            Ok(Some(*stated))
                        } else {
                            Err(BTreeSet::from([stated.interface]))
                        };
                    }
                    id.and_then(|id| offsets.field_type(program, id, name))
                }
                (
                    Some(
                        TypeDefinition::Array { element, .. } | TypeDefinition::Run { element, .. },
                    ),
                    P::Index(_),
                ) => Some(*element),
                // Not known: a field of the name a number is kept in
                // may be one.
                (_, P::Field(name)) => {
                    if let Some(may) = kept_in.get(name.as_str()) {
                        return Err(may.clone());
                    }
                    None
                }
                _ => None,
            };
        }
        Ok(None)
    }
}
