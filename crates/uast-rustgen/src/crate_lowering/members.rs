//! Functions that belong to a record ([`uast_semantic::Member`]): each
//! is written in the `impl` block of its type under the name it has
//! there, with `&self` or `&mut self` for a first parameter that is a
//! borrow of the record used as nothing else.
use super::*;
use uast_semantic::{Hold, MemberRole, Place, Projection, TypeId};

/// Whether `place` leaves the variable `name` as it is: it is not the
/// variable itself, only what the variable reaches.
fn place_keeps(place: &Place, name: &str) -> bool {
    (place.root != name || matches!(place.path.first(), Some(Projection::Target)))
        && place.path.iter().all(|step| match step {
            Projection::Index(index) => keeps(index, name),
            Projection::Field(_) | Projection::Target | Projection::TupleIndex(_) => true,
        })
}

/// Whether `e` only reads the variable `name`: nothing in it takes the
/// variable's address, borrows it or moves out of it.
fn keeps(e: &Expression, name: &str) -> bool {
    let all = |of: &[&Expression]| of.iter().all(|e| keeps(e, name));
    match &e.kind {
        K::Name(_) | K::Literal(_) | K::Zero(_) | K::Text { .. } | K::FunctionAddress { .. } => {
            true
        }
        K::Binary { left, right, .. } => all(&[left, right]),
        K::Index { value, index } => all(&[value, index]),
        K::Repeat { value, count, .. } => all(&[value, count]),
        K::Unary { operand: value, .. }
        | K::Convert { value, .. }
        | K::Field { value, .. }
        | K::Length { value, .. }
        | K::Load { address: value, .. }
        | K::Target { reference: value }
        | K::Own { value, .. } => keeps(value, name),
        K::Call { arguments, .. }
        | K::Sequence {
            elements: arguments,
            ..
        } => arguments.iter().all(|a| keeps(a, name)),
        K::CallAddress {
            address, arguments, ..
        } => keeps(address, name) && arguments.iter().all(|a| keeps(a, name)),
        K::New { fields, .. } | K::Record { fields, .. } => {
            fields.iter().all(|(_, v)| keeps(v, name))
        }
        K::Array { elements, .. } => elements.iter().all(|(_, v)| keeps(v, name)),
        K::Resize {
            place,
            value,
            count,
        } => place_keeps(place, name) && all(&[value, count]),
        K::Address(place)
        | K::Measure { place, .. }
        | K::Count { place, .. }
        | K::Duplicate { place, .. }
        | K::Move { place }
        | K::Borrow { place, .. } => place_keeps(place, name),
        // `check` rejects dynamic expressions before lowering.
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
        | K::CheckedBinary { .. }
        | K::CheckedUnary { .. }
        | K::Variant { .. }
        | K::Some { .. }
        | K::None { .. }
        | K::Closure { .. }
        | K::CallValue { .. }
        | K::Share { .. }
        | K::CloneRef { .. }
        | K::Downgrade { .. }
        | K::Upgrade { .. }
        | K::CellNew { .. }
        | K::CellGet { .. }
        | K::CellSet { .. }
        | K::IsInstance { .. }
        | K::Downcast { .. }
        | K::Await { .. }
        | K::Yield { .. }
        | K::Atomic { .. }
        | K::VolatileLoad { .. }
        | K::Spawn { .. }
        | K::Join { .. }
        | K::ChannelNew { .. }
        | K::Send { .. }
        | K::Receive { .. }
        | K::TypedTuple { .. }
        | K::TypedMap { .. }
        | K::SetLiteral { .. }
        | K::MapGet { .. }
        | K::MapContains { .. }
        | K::ContainerLen { .. } => false,
    }
}

/// Whether `body` neither assigns the variable `name` nor binds the name
/// again, and uses it only for its value.
fn kept(body: &[Statement], name: &str) -> bool {
    body.iter().all(|s| match s {
        Statement::Let {
            name: bound, value, ..
        }
        | Statement::Assign {
            name: bound, value, ..
        } => bound != name && keeps(value, name),
        Statement::Set { place, value, .. } => place_keeps(place, name) && keeps(value, name),
        Statement::If {
            condition,
            then_body,
            else_body,
        } => keeps(condition, name) && kept(then_body, name) && kept(else_body, name),
        Statement::While {
            condition, body, ..
        } => keeps(condition, name) && kept(body, name),
        Statement::Return { value }
        | Statement::Evaluate { value }
        | Statement::Assert { condition: value } => keeps(value, name),
        Statement::Print { values } => values.iter().all(|v| keeps(v, name)),
        Statement::Store { address, value, .. }
        | Statement::Push {
            list: address,
            value,
        } => keeps(address, name) && keeps(value, name),
        Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. } => true,
        _ => false,
    })
}

/// The members whose name Rust may take for another method where the
/// call is written `value.name(..)`: a method every value has
/// ([`EVERY_VALUE_HAS`]), or a method of an interface the member's record
/// implements that is another function's. Rust looks for a method by how
/// much of the value it borrows before it looks at whose it is, so a
/// `trait`'s `&self` method is taken before the record's own `&mut self`
/// one of the same name. Each of these is called by its path,
/// `T::name(value, ..)`, each name as `names` spells it.
pub(crate) fn called_by_path<'a>(
    program: &'a Program,
    names: &super::aggregates::Names,
) -> Result<HashSet<&'a str>> {
    // For each record, the functions that are the methods of each name
    // in the interfaces it implements.
    let mut methods: HashMap<TypeId, HashMap<String, Vec<&str>>> = HashMap::new();
    for implementation in &program.implementations {
        let Some(named) = program.interface(ValueType::Aggregate(implementation.interface)) else {
            continue;
        };
        let of = methods.entry(implementation.of).or_default();
        for (method, function) in named.iter().zip(&implementation.functions) {
            of.entry(names.identifier(&method.name)?)
                .or_default()
                .push(function.as_str());
        }
    }
    let mut by_path = HashSet::new();
    for member in &program.members {
        let name = names.identifier(&member.name)?;
        let another = methods
            .get(&member.of)
            .and_then(|of| of.get(&name))
            .is_some_and(|functions| functions.iter().any(|f| *f != member.function));
        if another || EVERY_VALUE_HAS.contains(&name.as_str()) {
            by_path.insert(member.function.as_str());
        }
    }
    Ok(by_path)
}

/// The name, with `_` added where it is taken, of each variable an
/// argument of a call is evaluated into before the place the call lends
/// to write ([`Lowerer::lent_last`]); no global is spelled so.
pub(crate) const ARGUMENT: &str = "argument";

impl Lowerer<'_> {
    /// The arguments of a call written by its path, `f(&mut q, q.n)`,
    /// whose first lends a place to write that another reads: Rust holds
    /// the borrow from where it is written, and refuses the read, where
    /// a call written on the value, `q.m(q.n)`, lends it only once the
    /// other arguments are evaluated. The other arguments are evaluated
    /// first, in order, each into a variable of its own, and the place is
    /// lent after them, as the program computes: lending a variable, or a
    /// part of one reached by fields and references, does nothing else,
    /// and the place is the same after them where none of them may write
    /// a reference on the way to it. One the variable is, or that lies in
    /// it, is written only where the variable is named
    /// ([`Lowerer::may_write`]), unless the function lends the variable
    /// to write or takes its address anywhere ([`Lowerer::lent`]), or it
    /// is a global: a reference held apart from the name may then reach
    /// it, as one may reach any that lies where a reference reaches, and
    /// any call may write it, or any move or resize of a place that such
    /// a reference reaches ([`Lowerer::writes_reached`]). Where an
    /// argument may write one, the program lends what the reference
    /// reached before, which Rust can lend neither after the argument (it
    /// may be another place) nor before it (two borrows that write held
    /// at once): the call is refused, with why. The variables are named
    /// apart from what the call is written by, `callee`, as from its
    /// arguments. Gives the `let`s and the arguments of the call; nothing
    /// for any other call.
    pub(crate) fn lent_last(
        &self,
        function: &str,
        callee: &S,
        args: &[Expression],
    ) -> Result<Option<(Vec<S>, Vec<S>)>> {
        let Some((receiver, rest)) = args.split_first() else {
            return Ok(None);
        };
        let K::Borrow { place, value_type } = &receiver.kind else {
            return Ok(None);
        };
        let writes = matches!(
            self.access(*value_type)?,
            Some((_, Hold::Borrowed { mutable: true }, _))
        );
        let plain = place
            .path
            .iter()
            .all(|step| matches!(step, Projection::Field(_) | Projection::Target));
        let read = rest
            .iter()
            .any(|a| super::aggregates::mentions(a, &place.root));
        if !(writes && plain && read) {
            return Ok(None);
        }
        let apart = self.global(&place.root).is_some() || self.lent.contains(&place.root);
        for (at, step) in place.path.iter().enumerate() {
            if let Projection::Target = step {
                let on_the_way = &place.path[..at];
                let reached = apart
                    || on_the_way
                        .iter()
                        .any(|step| matches!(step, Projection::Target));
                for a in rest {
                    if self.may_write(a, &place.root, on_the_way, true)?
                        || (reached && self.writes_reached(a))
                    {
                        let shown: String = place
                            .path
                            .iter()
                            .map(|step| match step {
                                Projection::Field(field) => format!(".{field}"),
                                Projection::Target => ".*".to_string(),
                                Projection::Index(_) => "[..]".to_string(),
                                Projection::TupleIndex(idx) => format!(".{idx}"),
                            })
                            .collect();
                        bail!(
                            "a call of `{function}` lends `{}{shown}` to write, reached through \
                             a reference another argument may write: the program lends the \
                             place before that argument runs, and Rust can lend it neither \
                             after (it may be another place) nor before (two borrows that \
                             write would be held at once)",
                            place.root
                        );
                    }
                }
            }
        }
        let lent = self.argument(receiver)?;
        let values = rest
            .iter()
            .map(|a| self.argument(a))
            .collect::<Result<Vec<_>>>()?;
        let uses: Vec<&S> = [callee, &lent].into_iter().chain(&values).collect();
        let mut base = ARGUMENT.to_string();
        let mut lets = vec![];
        let mut arguments = vec![lent.clone()];
        for value in &values {
            let name = super::vectors::fresh_against(&base, &uses);
            base = format!("{name}_");
            lets.push(super::references::let_binding(&name, value.clone()));
            arguments.push(S::leaf("identifier", name));
        }
        Ok(Some((lets, arguments)))
    }

    /// Whether evaluating `e` may write the reference `root` holds at
    /// `path` by naming `root`: by a borrow that writes, a move, a resize
    /// or an address of a place that holds the reference, or by passing
    /// on the reference `root` is, where it writes what it reaches. Where
    /// `e` is not `passed` on, to a call or into a value made of it, but
    /// only read, as an operand, as what is reached through or compared
    /// with null, naming the reference writes nothing. What may write it
    /// without naming `root` is [`Lowerer::writes_reached`].
    pub(crate) fn may_write(
        &self,
        e: &Expression,
        root: &str,
        path: &[Projection],
        passed: bool,
    ) -> Result<bool> {
        let holds = |place: &Place| {
            place.root == root
                && place.path.len() <= path.len()
                && place.path.iter().zip(path).all(|steps| match steps {
                    (Projection::Field(a), Projection::Field(b)) => a == b,
                    (Projection::Target, Projection::Target) => true,
                    _ => false,
                })
        };
        let any = |of: &[&Expression], passed: bool| -> Result<bool> {
            for e in of {
                if self.may_write(e, root, path, passed)? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let indices = |place: &Place| -> Result<bool> {
            let of: Vec<&Expression> = place
                .path
                .iter()
                .filter_map(|step| match step {
                    Projection::Index(index) => Some(index),
                    Projection::Field(_) | Projection::Target | Projection::TupleIndex(_) => None,
                })
                .collect();
            any(&of, false)
        };
        Ok(match &e.kind {
            K::Name(n) => {
                passed
                    && n == root
                    && matches!(path.first(), Some(Projection::Target))
                    && matches!(
                        self.access(self.type_of(e)?)?,
                        Some((_, hold, _)) if hold.writes()
                    )
            }
            K::Literal(_) | K::Zero(_) | K::Text { .. } | K::FunctionAddress { .. } => false,
            K::Binary { left, right, .. } => any(&[left, right], false)?,
            K::Index { value, index } => any(&[value, index], false)?,
            K::Repeat { value, count, .. } => any(&[value], true)? || any(&[count], false)?,
            K::Convert { value, .. } => any(&[value], passed)?,
            K::Unary { operand: value, .. }
            | K::Field { value, .. }
            | K::Length { value, .. }
            | K::Load { address: value, .. }
            | K::Target { reference: value } => any(&[value], false)?,
            K::Own { value, .. } => any(&[value], true)?,
            K::Call { arguments, .. } => any(&arguments.iter().collect::<Vec<_>>(), true)?,
            K::CallAddress {
                address, arguments, ..
            } => any(&[address], false)? || any(&arguments.iter().collect::<Vec<_>>(), true)?,
            K::Sequence { elements, .. } => any(&elements.iter().collect::<Vec<_>>(), true)?,
            K::New { fields, .. } | K::Record { fields, .. } => {
                any(&fields.iter().map(|(_, v)| v).collect::<Vec<_>>(), true)?
            }
            K::Array { elements, .. } => {
                any(&elements.iter().map(|(_, v)| v).collect::<Vec<_>>(), true)?
            }
            K::Resize {
                place,
                value,
                count,
            } => holds(place) || any(&[value], true)? || any(&[count], false)? || indices(place)?,
            K::Borrow { place, value_type } => {
                (holds(place)
                    && matches!(self.access(*value_type)?, Some((_, hold, _)) if hold.writes()))
                    || indices(place)?
            }
            K::Move { place } | K::Address(place) => holds(place) || indices(place)?,
            K::Measure { place, .. } | K::Count { place, .. } | K::Duplicate { place, .. } => {
                indices(place)?
            }
            // `check` rejects dynamic expressions before lowering.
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
            | K::CheckedBinary { .. }
            | K::CheckedUnary { .. }
            | K::Variant { .. }
            | K::Some { .. }
            | K::None { .. }
            | K::Closure { .. }
            | K::CallValue { .. }
            | K::Share { .. }
            | K::CloneRef { .. }
            | K::Downgrade { .. }
            | K::Upgrade { .. }
            | K::CellNew { .. }
            | K::CellGet { .. }
            | K::CellSet { .. }
            | K::IsInstance { .. }
            | K::Downcast { .. }
            | K::Await { .. }
            | K::Yield { .. }
            | K::Atomic { .. }
            | K::VolatileLoad { .. }
            | K::Spawn { .. }
            | K::Join { .. }
            | K::ChannelNew { .. }
            | K::Send { .. }
            | K::Receive { .. }
            | K::TypedTuple { .. }
            | K::TypedMap { .. }
            | K::SetLiteral { .. }
            | K::MapGet { .. }
            | K::MapContains { .. }
            | K::ContainerLen { .. } => true,
        })
    }

    /// Whether evaluating `e` may write what a reference reaches, or a
    /// variable a reference held apart from its name may reach (one the
    /// function lends to write or takes the address of, or a global),
    /// without naming it: by a call, which may write whatever it is given
    /// or a global holds, or by moving out of or resizing a place a
    /// reference reaches, or one of those variables.
    pub(crate) fn writes_reached(&self, e: &Expression) -> bool {
        let mut writes = false;
        super::addressed::each_inside(e, &mut |part| {
            writes |= match &part.kind {
                K::Call { .. } | K::CallAddress { .. } => true,
                K::Move { place } | K::Resize { place, .. } => {
                    place
                        .path
                        .iter()
                        .any(|step| matches!(step, Projection::Target))
                        || self.lent.contains(&place.root)
                        || self.global(&place.root).is_some()
                }
                // `check` rejects dynamic expressions before lowering.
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
                | K::Assign { .. } => true,
                _ => false,
            };
        });
        writes
    }

    /// The variables `body` lends to write, or takes the address of, the
    /// storage of, or a part of it: by a borrow or an address of a place
    /// reached from the variable by fields and elements only. A borrow
    /// that only reads writes nothing.
    pub(crate) fn storage_lent(&self, body: &[Statement]) -> Result<HashSet<String>> {
        let mut places = vec![];
        super::addressed::each_expression(body, &mut |e| {
            let (place, borrowed) = match &e.kind {
                K::Address(place) => (place, None),
                K::Borrow { place, value_type } => (place, Some(*value_type)),
                _ => return,
            };
            if !place
                .path
                .iter()
                .any(|step| matches!(step, Projection::Target))
            {
                places.push((place.root.clone(), borrowed));
            }
        });
        let mut lent = HashSet::new();
        for (root, borrowed) in places {
            if let Some(ty) = borrowed
                && let Some((_, Hold::Borrowed { mutable: false }, _)) = self.access(ty)?
            {
                continue;
            }
            lent.insert(root);
        }
        Ok(lent)
    }

    /// Whether the first parameter of `f` is written `&self` or `&mut
    /// self`: `f` is a method of a record, the parameter is a borrow of
    /// that record that always reaches one, and the body uses its name
    /// for nothing but the borrow it was given.
    pub(crate) fn takes_self(&self, f: &Function) -> Result<bool> {
        let Some(member) = self.members.get(f.name.as_str()) else {
            return Ok(false);
        };
        let Some(first) = f.parameters.first() else {
            return Ok(false);
        };
        Ok(matches!(
            member.role,
            MemberRole::Method
                | MemberRole::Initializer
                | MemberRole::Destructor
                | MemberRole::Finalizer
        ) && !self.addressed.contains(&f.name)
            && matches!(
                self.access(first.value_type)?,
                Some((target, Hold::Borrowed { .. }, false))
                    if target == ValueType::Aggregate(member.of)
            )
            && f.parameters[1..].iter().all(|p| p.name != first.name)
            && kept(&f.body, &first.name))
    }

    /// Whether `ty` is a record that has members, from those found once.
    pub(crate) fn has_members(&self, ty: ValueType) -> bool {
        matches!(ty, ValueType::Aggregate(id) if self.with_members.contains(&id))
    }

    /// The state-machine field `name` currently resolves to in a generator,
    /// if the innermost scope binding it is a generator field. A binding in
    /// an inner construct's own scope with no field mapping is an ordinary
    /// local and shadows any outer field.
    pub(crate) fn generator_field_ident(&self, name: &str) -> Option<&str> {
        if !self.generator_mode {
            return None;
        }
        for index in (0..self.scopes.len()).rev() {
            if self.scopes[index].contains_key(name) {
                return self
                    .generator_bindings
                    .get(index)
                    .and_then(|bindings| bindings.get(name))
                    .map(String::as_str);
            }
        }
        None
    }

    /// Whether `name` is a field of the generator state machine being lowered.
    pub(crate) fn generator_field(&self, name: &str) -> bool {
        self.generator_field_ident(name).is_some()
    }

    /// Whether `name` is a generator field wrapped in `Option`.
    pub(crate) fn generator_field_optional(&self, name: &str) -> bool {
        match self.generator_field_ident(name) {
            Some(field) => self.generator_optional_fields.contains(field),
            None => false,
        }
    }

    /// A local variable by its name: `self` for the receiver of the
    /// method being written, and `self.<field>` for a generator's field.
    pub(crate) fn local(&self, name: &str) -> Result<S> {
        if self.receiver.as_deref() == Some(name) {
            return Ok(S::leaf("self", "self"));
        }
        if let Some(field) = self.generator_field_ident(name) {
            return Ok(S::node(
                "field_expression",
                vec![
                    S::leaf("self", "self").at("value"),
                    tok("."),
                    S::leaf("field_identifier", field.to_string()).at("field"),
                ],
            ));
        }
        Ok(S::leaf("identifier", self.names.identifier(name)?))
    }

    /// `&self` or `&mut self`, for a receiver of the type `ty`.
    pub(crate) fn self_parameter(&self, ty: ValueType) -> Result<S> {
        let mut children = vec![tok("&")];
        if let Some((_, Hold::Borrowed { mutable: true }, _)) = self.access(ty)? {
            children.push(S::leaf("mutable_specifier", "mut"));
        }
        children.push(S::leaf("self", "self"));
        Ok(S::node("self_parameter", children))
    }

    /// The path that names the member `function`: `T::name`.
    pub(crate) fn member_path(&self, function: &str) -> Result<Option<S>> {
        let Some(member) = self.members.get(function) else {
            return Ok(None);
        };
        let of = self.names.types[member.of.0 as usize]
            .as_deref()
            .context("a member's record has a name")?;
        Ok(Some(self.type_member_path(
            member.of,
            of,
            &self.names.identifier(&member.name)?,
        )))
    }

    /// A call of a method on what its first argument borrows:
    /// `place.name(rest)`, where the method takes `self` and the argument
    /// is a borrow of a place or a variable that holds one. `rest` is
    /// the other arguments, lowered. Nothing where the method is called
    /// by its path.
    pub(crate) fn method_call(
        &self,
        function: &str,
        receiver: &Expression,
        rest: Vec<S>,
    ) -> Result<Option<S>> {
        if !self.receivers.contains(function) || self.by_path.contains(function) {
            return Ok(None);
        }
        let on = match &receiver.kind {
            K::Name(n) if self.global(n).is_none() => self.local(n)?,
            K::Borrow { place, value_type }
                if matches!(self.access(*value_type)?, Some((_, _, false))) =>
            {
                // The target of a reference is what the reference is
                // called on.
                let place = match place.path.split_last() {
                    Some((Projection::Target, before)) => Place {
                        root: place.root.clone(),
                        path: before.to_vec(),
                    },
                    _ => place.clone(),
                };
                let (on, unchecked, ty) = self.place(&place, receiver.span)?;
                if unchecked || matches!(self.access(ty)?, Some((_, _, true))) {
                    return Ok(None);
                }
                on
            }
            _ => return Ok(None),
        };
        let name = self.names.identifier(&self.members[function].name)?;
        Ok(Some(method(on, &name, rest)))
    }

    /// `impl T { members }`.
    pub(crate) fn impl_item(&self, of: usize, members: Vec<S>) -> Result<S> {
        let name = self.names.types[of]
            .clone()
            .context("a member's record has a name")?;
        let mut body = vec![tok("{")];
        body.extend(members);
        body.push(tok("}"));
        Ok(S::node(
            "impl_item",
            vec![
                tok("impl"),
                S::leaf("type_identifier", name).at("type"),
                S::node("declaration_list", body).at("body"),
            ],
        ))
    }

    /// `impl core::ops::Drop for T { fn drop(&mut self) { self.finalizer() } }`: the
    /// finalizer of a record runs where a value of it ends.
    pub(crate) fn drop_item(&self, of: usize, finalizer: &str) -> Result<S> {
        let name = self.names.types[of]
            .clone()
            .context("a member's record has a name")?;
        let this = S::leaf("self", "self");
        let mut run = if self.receivers.contains(finalizer) && !self.by_path.contains(finalizer) {
            method(
                this,
                &self.names.identifier(&self.members[finalizer].name)?,
                vec![],
            )
        } else {
            call(self.callee(finalizer)?, vec![this])
        };
        if self.unsafe_functions.contains(finalizer) {
            run = unsafe_block(run);
        }
        let drop = S::node(
            "function_item",
            vec![
                tok("fn"),
                S::leaf("identifier", "drop").at("name"),
                S::node(
                    "parameters",
                    vec![
                        tok("("),
                        S::node(
                            "self_parameter",
                            vec![
                                tok("&"),
                                S::leaf("mutable_specifier", "mut"),
                                S::leaf("self", "self"),
                            ],
                        ),
                        tok(")"),
                    ],
                )
                .at("parameters"),
                block(vec![statement(run)]).at("body"),
            ],
        );
        Ok(S::node(
            "impl_item",
            vec![
                tok("impl"),
                // By its path: a record of the program may be named
                // `Drop`.
                scoped_type(&["core", "ops", "Drop"]).at("trait"),
                tok("for"),
                S::leaf("type_identifier", name).at("type"),
                S::node("declaration_list", vec![tok("{"), drop, tok("}")]).at("body"),
            ],
        ))
    }
}
