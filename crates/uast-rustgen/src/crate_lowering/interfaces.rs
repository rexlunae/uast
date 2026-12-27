//! Interfaces ([`uast_semantic::TypeDefinition::Interface`]): each is a
//! `trait`, each record that implements one has an `impl` of it whose
//! methods call the functions the program names, and a call of a method
//! is a method call on the reference.
use super::*;
use uast_semantic::{Hold, InterfaceMethod, Place, Projection, TypeDefinition, TypeId, Visibility};

/// The name what an `Option` holds is bound by where it is lent as an
/// interface ([`Lowerer::lent_as`]). No global is spelled so, with any
/// number of `_` after: a binding does not hide a `static`.
pub(crate) const LENT: &str = "lent";

impl Lowerer<'_> {
    /// `from.map(|lent| lent as &dyn I)`: what `from`, an `Option` of a
    /// reference, holds, as a reference to the interface `interface`
    /// that writes where `mutable`. A reference to a record is one to
    /// an interface the record implements wherever such a one is
    /// expected, and a reference that writes to an interface is lent
    /// on for as long as the call takes and no longer, but neither
    /// inside an `Option`: there the reference is of the type it was
    /// made with, for as long as what it reaches may live (`&mut` takes
    /// no other), so each is made anew here, where it is on its own.
    pub(crate) fn lent_as(&self, from: S, interface: TypeId, mutable: bool) -> Result<S> {
        let mut to = vec![tok("&")];
        if mutable {
            to.push(S::leaf("mutable_specifier", "mut"));
        }
        to.push(self.interface_type(interface)?.at("type"));
        let made = S::node(
            "closure_expression",
            vec![
                S::node(
                    "closure_parameters",
                    vec![tok("|"), S::leaf("identifier", LENT), tok("|")],
                )
                .at("parameters"),
                cast(S::leaf("identifier", LENT), S::node("reference_type", to)).at("body"),
            ],
        );
        Ok(method(from, "map", vec![made]))
    }

    /// The method of an interface that is called by the name `function`.
    pub(crate) fn interface_method(&self, function: &str) -> Option<(TypeId, &InterfaceMethod)> {
        let &(interface, at) = self.methods.get(function)?;
        let methods = self.program.interface(ValueType::Aggregate(interface))?;
        Some((interface, &methods[at]))
    }

    /// `dyn I`, which only a reference reaches.
    pub(crate) fn interface_type(&self, id: TypeId) -> Result<S> {
        let name = self.names.types[id.0 as usize]
            .clone()
            .context("an interface without a name")?;
        Ok(S::node(
            "dynamic_type",
            vec![tok("dyn"), self.type_reference(id, &name).at("trait")],
        ))
    }

    /// `fn name(&self, a: A) -> R`, the method as its trait and each
    /// `impl` of it write it.
    fn method_signature(&self, method: &InterfaceMethod) -> Result<Vec<S>> {
        let (receiver, rest) = method
            .parameters
            .split_first()
            .context("a method has a receiver")?;
        let mut parameters = vec![tok("("), self.self_parameter(receiver.value_type)?];
        for p in rest {
            parameters.push(tok(","));
            parameters.push(S::node(
                "parameter",
                vec![
                    S::leaf("identifier", self.names.identifier(&p.name)?).at("pattern"),
                    tok(":"),
                    self.ty(p.value_type)?.at("type"),
                ],
            ));
        }
        parameters.push(tok(")"));
        let mut children = vec![
            tok("fn"),
            S::leaf("identifier", self.names.identifier(&method.name)?).at("name"),
            S::node("parameters", parameters).at("parameters"),
        ];
        if method.return_type != ValueType::Unit {
            children.push(tok("->"));
            children.push(self.ty(method.return_type)?.at("return_type"));
        }
        Ok(children)
    }

    /// The visibility of an interface's trait. An `impl` outside the
    /// interface's module names the trait by its crate path, so a
    /// module-private trait implemented elsewhere is widened to `pub(crate)`.
    fn interface_visibility(&self, interface: TypeId, module: Option<usize>) -> Result<Option<S>> {
        let narrow = self.program.type_meta.get(&interface).is_some_and(|meta| {
            matches!(meta.visibility, Visibility::Private | Visibility::Module)
        });
        let implemented_outside = self.program.implementations.iter().any(|implementation| {
            implementation.interface == interface && self.type_module(implementation.of) != module
        });
        let payload = self.exception_payload_type(interface);
        if narrow && module.is_some() && (implemented_outside || payload) {
            return Ok(Some(crate_visibility()));
        }
        self.type_visibility(interface)
    }

    /// `trait I { fn name(&self, ..) -> R; }` for each interface, and
    /// `impl I for T { fn name(&self, ..) -> R { T::f(self, ..) } }` for
    /// each record that implements one.
    pub(crate) fn interface_items(&self) -> Result<Vec<(Option<usize>, S)>> {
        let mut items = vec![];
        // The implementations of each interface, read once for all.
        let mut implemented: HashMap<TypeId, Vec<&uast_semantic::Implementation>> = HashMap::new();
        for implementation in &self.program.implementations {
            implemented
                .entry(implementation.interface)
                .or_default()
                .push(implementation);
        }
        for (index, definition) in self.program.types.iter().enumerate() {
            let TypeDefinition::Interface { methods, .. } = definition else {
                continue;
            };
            let interface = TypeId(index as u32);
            if self
                .externals
                .is_some_and(|externals| externals.types.contains_key(&interface))
            {
                continue;
            }
            let interface_module = self.type_module(interface);
            let name = self.names.types[index]
                .clone()
                .context("an interface without a name")?;
            let mut body = vec![tok("{")];
            for method in methods {
                let mut signature = self.method_signature(method)?;
                signature.push(tok(";"));
                body.push(S::node("function_signature_item", signature));
            }
            if self.uses_runtime_type {
                let mut signature = vec![
                    tok("fn"),
                    S::leaf("identifier", "__uast_any").at("name"),
                    S::node(
                        "parameters",
                        vec![
                            tok("("),
                            S::node("self_parameter", vec![tok("&"), S::leaf("self", "self")]),
                            tok(")"),
                        ],
                    )
                    .at("parameters"),
                    tok("->"),
                    any_reference().at("return_type"),
                ];
                signature.push(tok(";"));
                body.push(S::node("function_signature_item", signature));
            }
            body.push(tok("}"));
            let mut trait_children = vec![];
            if let Some(visibility) = self.interface_visibility(interface, interface_module)? {
                trait_children.push(visibility);
            }
            trait_children.extend([
                tok("trait"),
                S::leaf("type_identifier", name.clone()).at("name"),
                S::node("declaration_list", body).at("body"),
            ]);
            items.push((interface_module, S::node("trait_item", trait_children)));
            let of = implemented.get(&TypeId(index as u32));
            for implementation in of.into_iter().flatten() {
                if self
                    .externals
                    .is_some_and(|externals| externals.types.contains_key(&implementation.of))
                {
                    continue;
                }
                items.push((
                    self.type_module(implementation.of),
                    self.interface_impl_item(interface, &name, methods, implementation)?,
                ));
            }
        }
        // A record of this crate may implement an interface of another;
        // its `impl` is written here over the external trait path.
        for implementation in &self.program.implementations {
            let interface = implementation.interface;
            let external_interface = self
                .externals
                .is_some_and(|externals| externals.types.contains_key(&interface));
            if !external_interface
                || self
                    .externals
                    .is_some_and(|externals| externals.types.contains_key(&implementation.of))
            {
                continue;
            }
            let Some(TypeDefinition::Interface { methods, .. }) =
                self.program.definition(interface)
            else {
                continue;
            };
            let name = self.names.types[interface.0 as usize]
                .clone()
                .context("an interface without a name")?;
            items.push((
                self.type_module(implementation.of),
                self.interface_impl_item(interface, &name, methods, implementation)?,
            ));
        }
        Ok(items)
    }

    /// `impl I for T { fn name(&self, ..) -> R { T::f(self, ..) } }` for one
    /// record implementing `interface`.
    fn interface_impl_item(
        &self,
        interface: TypeId,
        interface_name: &str,
        methods: &[InterfaceMethod],
        implementation: &uast_semantic::Implementation,
    ) -> Result<S> {
        let record = implementation.of;
        let of = self.names.types[record.0 as usize]
            .clone()
            .context("a record that implements an interface has a name")?;
        let mut body = vec![tok("{")];
        for (method, function) in methods.iter().zip(&implementation.functions) {
            let mut arguments = vec![S::leaf("self", "self")];
            for p in &method.parameters[1..] {
                arguments.push(S::leaf("identifier", self.names.identifier(&p.name)?));
            }
            let mut run = call(self.callee(function)?, arguments);
            // A block that is unsafe stands as a statement, so
            // what it gives is returned.
            if self.unsafe_functions.contains(function) {
                run = if method.return_type == ValueType::Unit {
                    statement(unsafe_block(run))
                } else {
                    statement(S::node(
                        "return_expression",
                        vec![tok("return"), unsafe_block(run)],
                    ))
                };
            }
            let mut item = self.method_signature(method)?;
            item.push(block(vec![run]).at("body"));
            body.push(S::node("function_item", item));
        }
        if self.uses_runtime_type {
            let parameters = S::node(
                "parameters",
                vec![
                    tok("("),
                    S::node("self_parameter", vec![tok("&"), S::leaf("self", "self")]),
                    tok(")"),
                ],
            )
            .at("parameters");
            let item = vec![
                tok("fn"),
                S::leaf("identifier", "__uast_any").at("name"),
                parameters,
                tok("->"),
                any_reference().at("return_type"),
                block(vec![S::leaf("self", "self")]).at("body"),
            ];
            body.push(S::node("function_item", item));
        }
        body.push(tok("}"));
        Ok(S::node(
            "impl_item",
            vec![
                tok("impl"),
                self.type_reference(interface, interface_name).at("trait"),
                tok("for"),
                S::leaf("type_identifier", of).at("type"),
                S::node("declaration_list", body).at("body"),
            ],
        ))
    }

    /// A call of the method `called` of `interface` with `arguments`,
    /// the receiver first: `receiver.name(rest)`. On a value borrowed
    /// where the call is made, whose record is known there, it is a call
    /// of the function that implements the method for that record.
    pub(crate) fn dispatch(
        &self,
        interface: TypeId,
        called: &InterfaceMethod,
        arguments: &[Expression],
    ) -> Result<S> {
        let (receiver, rest) = arguments
            .split_first()
            .context("a call of a method passes its receiver")?;
        if let K::Borrow { place, .. } = &receiver.kind
            && let (_, _, ValueType::Aggregate(of)) = self.place(place, receiver.span)?
            && of != interface
        {
            let implementation = self
                .implemented
                .get(&(interface, of))
                .map(|&at| &self.program.implementations[at])
                .context("a record lent as an interface implements it")?;
            let &(_, at) = self
                .methods
                .get(called.function.as_str())
                .context("a method of its interface")?;
            let function = &implementation.functions[at];
            let takes = self
                .signatures
                .get(function.as_str())
                .and_then(|f| f.parameters.first())
                .with_context(|| format!("`{function}` is not defined"))?
                .value_type;
            let mut passed = vec![Expression::new(
                K::Borrow {
                    place: place.clone(),
                    value_type: takes,
                },
                receiver.span,
            )];
            passed.extend(rest.iter().cloned());
            return self.expression(&Expression::new(
                K::Call {
                    function: function.clone(),
                    arguments: passed,
                },
                receiver.span,
            ));
        }
        // A method with the name of one every value has is called by
        // its path, `I::name(receiver, ..)`: called on a reference that
        // writes, a method that reads would be Rust's own, which takes
        // the reference as it stands. A receiver lent to write that
        // another argument reads is lent after the others, as for any
        // call written by its path.
        let name = self.names.identifier(&called.name)?;
        if EVERY_VALUE_HAS.contains(&name.as_str()) {
            let of = self.names.types[interface.0 as usize]
                .as_deref()
                .context("an interface without a name")?;
            let path = self.type_member_path(interface, of, &name);
            if let Some((lets, passed)) = self.lent_last(&called.function, &path, arguments)? {
                return Ok(block(
                    lets.into_iter().chain([call(path, passed)]).collect(),
                ));
            }
            let mut passed = vec![self.expression(receiver)?];
            for a in rest {
                passed.push(self.argument(a)?);
            }
            return Ok(call(path, passed));
        }
        let on = match &receiver.kind {
            K::Name(n) if self.global(n).is_none() => self.local(n)?,
            // Lent on from another reference: called on that one.
            K::Borrow { place, .. }
                if matches!(place.path.last(), Some(Projection::Target))
                    && matches!(
                        self.access(self.type_of(receiver)?)?,
                        Some((_, Hold::Borrowed { .. }, false))
                    ) =>
            {
                let holder = Place {
                    root: place.root.clone(),
                    path: place.path[..place.path.len() - 1].to_vec(),
                };
                let (on, unchecked, ty) = self.place(&holder, receiver.span)?;
                if unchecked || matches!(self.access(ty)?, Some((_, _, true))) {
                    called_on(self.expression(receiver)?)
                } else {
                    on
                }
            }
            _ => called_on(self.expression(receiver)?),
        };
        let rest = rest
            .iter()
            .map(|a| self.argument(a))
            .collect::<Result<Vec<_>>>()?;
        Ok(method(on, &name, rest))
    }
}

/// What a method is called on: in parentheses where the call would
/// otherwise be of a part of it.
fn called_on(e: S) -> S {
    if e.kind == "reference_expression" {
        paren(e)
    } else {
        operand(e)
    }
}

/// `&dyn std::any::Any`.
fn any_reference() -> S {
    S::node(
        "reference_type",
        vec![
            tok("&"),
            S::node(
                "dynamic_type",
                vec![tok("dyn"), scoped_type(&["std", "any", "Any"]).at("trait")],
            )
            .at("type"),
        ],
    )
}
