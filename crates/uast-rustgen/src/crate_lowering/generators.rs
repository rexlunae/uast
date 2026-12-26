//! Generator functions lowered to lazy `Iterator` state machines.
use super::lowerer::{ident, if_expr, match_arm, match_expression, option_type};
use super::*;
use uast_semantic::{CaptureKind, Function, TypeDefinition as T};

/// `self.<field>`.
fn self_field(field: &str) -> S {
    S::node(
        "field_expression",
        vec![
            S::leaf("self", "self").at("value"),
            tok("."),
            S::leaf("field_identifier", field.to_string()).at("field"),
        ],
    )
}

/// A `fn()` pointer type for stored generator defer guards.
fn fn_pointer_type() -> S {
    S::node(
        "function_type",
        vec![
            tok("fn"),
            S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
        ],
    )
}

/// The statements of generated cleanup: run stored defer guards in reverse
/// order, taking each so it runs at most once.
fn defer_cleanup(fields: &[String]) -> Vec<S> {
    fields
        .iter()
        .rev()
        .map(|field| {
            let condition = method(self_field(field), "is_some", vec![]);
            let taken = method(method(self_field(field), "take", vec![]), "unwrap", vec![]);
            statement(if_expr(
                condition,
                block(vec![statement(call(paren(taken), vec![]))]),
                None,
            ))
        })
        .collect()
}

fn boxed_iterator(yielded: S) -> S {
    let iterator = S::node(
        "generic_type",
        vec![
            S::leaf("type_identifier", "Iterator").at("type"),
            S::node(
                "type_arguments",
                vec![
                    tok("<"),
                    S::node(
                        "type_binding",
                        vec![
                            S::leaf("type_identifier", "Item").at("name"),
                            tok("="),
                            yielded.at("type"),
                        ],
                    ),
                    tok(">"),
                ],
            )
            .at("type_arguments"),
        ],
    );
    S::node(
        "generic_type",
        vec![
            S::leaf("type_identifier", "Box").at("type"),
            S::node(
                "type_arguments",
                vec![
                    tok("<"),
                    S::node("dynamic_type", vec![tok("dyn"), iterator.at("trait")]),
                    tok(">"),
                ],
            )
            .at("type_arguments"),
        ],
    )
}

fn state_field() -> S {
    S::node(
        "field_expression",
        vec![
            S::leaf("self", "self").at("value"),
            tok("."),
            S::leaf("field_identifier", "state").at("field"),
        ],
    )
}

fn state_assign(index: usize) -> S {
    statement(S::node(
        "assignment_expression",
        vec![
            state_field().at("left"),
            tok("="),
            S::leaf("integer_literal", index.to_string()).at("right"),
        ],
    ))
}

fn continue_stmt() -> S {
    statement(S::node("continue_expression", vec![tok("continue")]))
}

fn branch_block(target: usize) -> S {
    block(vec![state_assign(target), continue_stmt()])
}

fn alloc_arm(arms: &mut Vec<Vec<S>>) -> usize {
    arms.push(vec![]);
    arms.len() - 1
}

impl Lowerer<'_> {
    pub(crate) fn is_generator(&self, f: &Function) -> bool {
        self.program
            .function_meta
            .get(&f.name)
            .is_some_and(|m| m.effects.is_generator)
    }

    fn generator_yielded(&self, f: &Function) -> Result<ValueType> {
        if let ValueType::Aggregate(id) | ValueType::Reference(id) = f.return_type
            && let T::Generator { yielded, .. } = self.definition(id)?
        {
            return Ok(*yielded);
        }
        if let Some(meta) = self.program.function_meta.get(&f.name)
            && let Some(yielded) = meta.effects.yield_type
        {
            return Ok(yielded);
        }
        bail!(
            "generator function `{}` has neither a Generator return type nor a yield type",
            f.name
        )
    }

    /// How a callable type captures its environment, or `None` where `ty`
    /// is not a callable type.
    pub(crate) fn callable_capture(&self, ty: ValueType) -> Result<Option<CaptureKind>> {
        if let ValueType::Aggregate(id) = ty
            && let T::Function { capture, .. } = self.definition(id)?
        {
            return Ok(Some(*capture));
        }
        Ok(None)
    }

    /// Whether `ty` is a callable type, which has no valid zero value.
    fn is_callable(&self, ty: ValueType) -> Result<bool> {
        Ok(self.callable_capture(ty)?.is_some())
    }

    /// The callee of a generator's `Option`-wrapped callable field, read
    /// without cloning: a plain function pointer is copied out, an `Fn`
    /// field is called through a shared reference, an `FnMut` field through
    /// a mutable reference, and an `FnOnce` field by taking it. `None` where
    /// `callee` is not such a field.
    pub(crate) fn generator_callable_callee(&self, callee: &Expression) -> Result<Option<S>> {
        let K::Name(name) = &callee.kind else {
            return Ok(None);
        };
        if !self.generator_field_optional(name) {
            return Ok(None);
        }
        let Some(capture) = self.callable_capture(self.type_of(callee)?)? else {
            return Ok(None);
        };
        let field = self.local(name)?;
        Ok(Some(match capture {
            CaptureKind::None => method(field, "unwrap", vec![]),
            CaptureKind::Immutable | CaptureKind::Shared => {
                method(method(field, "as_ref", vec![]), "unwrap", vec![])
            }
            CaptureKind::Mutable => method(method(field, "as_mut", vec![]), "unwrap", vec![]),
            CaptureKind::Once => method(method(field, "take", vec![]), "unwrap", vec![]),
        }))
    }

    /// A fresh state-machine field identifier for a binding of `source`.
    fn fresh_generator_field(&mut self, source: &str) -> Result<String> {
        let mut candidate = self.names.identifier(source)?;
        let mut suffix = 0usize;
        while self.generator_fields_used.contains(&candidate) {
            suffix += 1;
            candidate = self.names.identifier(&format!("{source}__{suffix}"))?;
        }
        self.generator_fields_used.insert(candidate.clone());
        Ok(candidate)
    }

    /// Adds a binding's state-machine field, wrapping callables in `Option`
    /// because they have no valid zero value.
    fn add_generator_field(&mut self, source: &str, ty: ValueType) -> Result<String> {
        let field = self.fresh_generator_field(source)?;
        if self.is_callable(ty)? {
            self.generator_optional_fields.insert(field.clone());
        }
        self.generator_fields.push((field.clone(), ty));
        Ok(field)
    }

    /// A fresh `Option<fn()>` cleanup field for a top-level generator defer.
    fn fresh_defer_field(&mut self, id: usize) -> Result<String> {
        let mut candidate = format!("__uast_defer_{id}");
        while self.generator_fields_used.contains(&candidate) {
            candidate.push('_');
        }
        self.generator_fields_used.insert(candidate.clone());
        self.generator_defer_fields.push(candidate.clone());
        Ok(candidate)
    }
}

fn find_loop(
    loops: &[(Option<String>, usize, usize)],
    label: &Option<String>,
    is_break: bool,
) -> Result<usize> {
    let target = match label {
        Some(name) => loops
            .iter()
            .rev()
            .find(|(label, _, _)| label.as_deref() == Some(name.as_str())),
        None => loops.last(),
    };
    let Some((_, break_state, continue_state)) = target else {
        bail!("break or continue outside a loop in a generator");
    };
    Ok(if is_break {
        *break_state
    } else {
        *continue_state
    })
}

fn compile_generator_block(
    lowerer: &mut Lowerer,
    stmts: &[Statement],
    cont: usize,
    arms: &mut Vec<Vec<S>>,
    loops: &mut Vec<(Option<String>, usize, usize)>,
) -> Result<usize> {
    lowerer.push_scope();
    let entry = alloc_arm(arms);
    let mut current = entry;
    for stmt in stmts {
        match stmt {
            Statement::Let {
                name,
                value_type,
                value,
                ..
            } => {
                let ty = match value_type {
                    Some(ty) => *ty,
                    None => lowerer.type_of(value)?,
                };
                // Evaluate the initializer before the new binding shadows an
                // outer name it may read.
                let lowered = lowerer.expression(value)?;
                let field = lowerer.add_generator_field(name, ty)?;
                let optional = lowerer.generator_optional_fields.contains(&field);
                lowerer
                    .scopes
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), ty);
                lowerer
                    .generator_bindings
                    .last_mut()
                    .context("scope")?
                    .insert(name.clone(), field.clone());
                let value = if optional {
                    call(S::leaf("identifier", "Some"), vec![lowered])
                } else {
                    lowered
                };
                arms[current].push(statement(S::node(
                    "assignment_expression",
                    vec![self_field(&field).at("left"), tok("="), value.at("right")],
                )));
            }
            Statement::Defer { body } => {
                if lowerer.scopes.len() != 2 {
                    bail!(
                        "a defer inside a nested block of a generator cannot be stored on the state machine across yields"
                    );
                }
                let mut locals = HashSet::new();
                let mut reads = HashSet::new();
                let mut writes = HashSet::new();
                super::lowerer::collect_block_rw(
                    lowerer.program,
                    body,
                    &mut locals,
                    &mut reads,
                    &mut writes,
                );
                let references_local = reads
                    .iter()
                    .chain(writes.iter())
                    .any(|v| lowerer.scopes.iter().any(|s| s.contains_key(v)));
                if references_local {
                    bail!(
                        "a defer inside a generator that reads or writes a local variable or parameter cannot be stored on the state machine"
                    );
                }
                if super::lowerer::has_unenclosed_control_flow(body, true) {
                    bail!(
                        "defer body with return or non-local break/continue has no sound Rust lowering"
                    );
                }
                if lowerer.may_raise(body) {
                    bail!(
                        "defer body that may raise an exception cannot be stored on a generator state machine"
                    );
                }
                let id = lowerer.defer_counter.get();
                lowerer.defer_counter.set(id + 1);
                let field = lowerer.fresh_defer_field(id)?;
                let lowered = lowerer.statements(body)?;
                let closure = S::node(
                    "closure_expression",
                    vec![
                        S::node("closure_parameters", vec![tok("|"), tok("|")]).at("parameters"),
                        block(lowered).at("body"),
                    ],
                );
                let value = call(S::leaf("identifier", "Some"), vec![closure]);
                arms[current].push(statement(S::node(
                    "assignment_expression",
                    vec![self_field(&field).at("left"), tok("="), value.at("right")],
                )));
            }
            Statement::Evaluate { value } if matches!(value.kind, K::Yield { .. }) => {
                let K::Yield { value } = &value.kind else {
                    unreachable!("checked above");
                };
                let yielded = lowerer.expression(value)?;
                let next = alloc_arm(arms);
                arms[current].push(state_assign(next));
                arms[current].push(statement(S::node(
                    "return_expression",
                    vec![
                        tok("return"),
                        call(S::leaf("identifier", "Some"), vec![yielded]),
                    ],
                )));
                current = next;
            }
            Statement::Return { .. } => {
                // Go through state 0 so stored defer guards run before None.
                arms[current].push(state_assign(0));
                arms[current].push(continue_stmt());
                current = alloc_arm(arms);
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                let condition = lowerer.expression(condition)?;
                let join = alloc_arm(arms);
                let then_entry = compile_generator_block(lowerer, then_body, join, arms, loops)?;
                let else_entry = if else_body.is_empty() {
                    join
                } else {
                    compile_generator_block(lowerer, else_body, join, arms, loops)?
                };
                arms[current].push(statement(if_expr(
                    condition,
                    branch_block(then_entry),
                    Some(branch_block(else_entry)),
                )));
                current = join;
            }
            Statement::While {
                condition,
                body,
                label,
            } => {
                let cond_state = alloc_arm(arms);
                let after = alloc_arm(arms);
                arms[current].push(state_assign(cond_state));
                arms[current].push(continue_stmt());
                loops.push((label.clone(), after, cond_state));
                let body_entry = compile_generator_block(lowerer, body, cond_state, arms, loops)?;
                loops.pop();
                let condition = lowerer.expression(condition)?;
                arms[cond_state].push(statement(if_expr(
                    condition,
                    branch_block(body_entry),
                    Some(branch_block(after)),
                )));
                current = after;
            }
            Statement::Break { label } => {
                let target = find_loop(loops, label, true)?;
                arms[current].push(state_assign(target));
                arms[current].push(continue_stmt());
            }
            Statement::Continue { label } => {
                let target = find_loop(loops, label, false)?;
                arms[current].push(state_assign(target));
                arms[current].push(continue_stmt());
            }
            _ => {
                let lowered = lowerer.statement(stmt)?;
                arms[current].push(lowered);
            }
        }
    }
    arms[current].push(state_assign(cont));
    arms[current].push(continue_stmt());
    lowerer.pop_scope();
    Ok(entry)
}

impl Lowerer<'_> {
    /// Lowers a generator function to a state-machine struct, its `Iterator`
    /// implementation, and the constructor function of the same name.
    pub(crate) fn generator_items(
        &mut self,
        f: &Function,
        public: bool,
        name: &str,
    ) -> Result<Vec<S>> {
        if self
            .program
            .function_meta
            .get(&f.name)
            .is_some_and(|m| !m.type_parameters.is_empty())
        {
            bail!("generic generator functions are not supported by the crate lowering");
        }
        let yielded = self.generator_yielded(f)?;
        let yielded_ty = self.ty(yielded)?;
        self.generator_fields.clear();
        self.generator_fields_used.clear();
        self.generator_fields_used.insert("state".to_string());
        self.generator_optional_fields.clear();
        self.generator_defer_fields.clear();
        self.generator_bindings.clear();
        let mut param_scope = HashMap::new();
        let mut param_bindings = HashMap::new();
        let mut param_fields: HashMap<String, (String, bool)> = HashMap::new();
        for p in &f.parameters {
            let field = self.add_generator_field(&p.name, p.value_type)?;
            let optional = self.generator_optional_fields.contains(&field);
            param_scope.insert(p.name.clone(), p.value_type);
            param_bindings.insert(p.name.clone(), field.clone());
            param_fields.insert(field, (p.name.clone(), optional));
        }
        self.scopes = vec![param_scope];
        self.generator_bindings = vec![param_bindings];
        self.generator_mode = true;
        self.current_declared_throws = None;
        self.current_returns_result = false;
        self.promoted.clear();
        self.receiver = None;
        let mut arms: Vec<Vec<S>> = vec![vec![]];
        let mut loops = vec![];
        let entry_state = compile_generator_block(self, &f.body, 0, &mut arms, &mut loops)?;
        self.generator_mode = false;
        let fields = std::mem::take(&mut self.generator_fields);
        let defer_fields = std::mem::take(&mut self.generator_defer_fields);
        let optional_fields = std::mem::take(&mut self.generator_optional_fields);
        self.generator_bindings.clear();
        self.scopes.clear();
        let done = statement(S::node(
            "return_expression",
            vec![tok("return"), S::leaf("identifier", "None")],
        ));
        let mut done_arm = defer_cleanup(&defer_fields);
        done_arm.push(done);
        arms[0] = done_arm;

        let iterator_name = format!("{name}Iter");
        let state_ty = S::leaf("primitive_type", "u32");
        let mut field_nodes = vec![S::node(
            "field_declaration",
            vec![
                S::leaf("field_identifier", "state").at("name"),
                tok(":"),
                state_ty.at("type"),
            ],
        )];
        for (field, ty) in &fields {
            let ty_node = if optional_fields.contains(field) {
                option_type(self.ty(*ty)?)
            } else {
                self.ty(*ty)?
            };
            field_nodes.push(S::node(
                "field_declaration",
                vec![
                    S::leaf("field_identifier", field.clone()).at("name"),
                    tok(":"),
                    ty_node.at("type"),
                ],
            ));
        }
        for field in &defer_fields {
            field_nodes.push(S::node(
                "field_declaration",
                vec![
                    S::leaf("field_identifier", field.clone()).at("name"),
                    tok(":"),
                    option_type(fn_pointer_type()).at("type"),
                ],
            ));
        }
        let mut field_list = vec![tok("{")];
        for (index, node) in field_nodes.into_iter().enumerate() {
            if index > 0 {
                field_list.push(tok(","));
            }
            field_list.push(node);
        }
        field_list.push(tok("}"));
        let struct_item = S::node(
            "struct_item",
            vec![
                tok("struct"),
                S::leaf("type_identifier", iterator_name.clone()).at("name"),
                S::node("field_declaration_list", field_list).at("body"),
            ],
        );

        let mut match_arms = vec![];
        for (index, body) in arms.into_iter().enumerate() {
            match_arms.push(match_arm(
                S::leaf("integer_literal", index.to_string()),
                block(body),
            ));
        }
        match_arms.push(match_arm(
            tok("_"),
            block(vec![statement(S::node(
                "return_expression",
                vec![tok("return"), S::leaf("identifier", "None")],
            ))]),
        ));
        let match_expr = match_expression(state_field(), match_arms);
        let loop_expr = S::node(
            "loop_expression",
            vec![tok("loop"), block(vec![statement(match_expr)]).at("body")],
        );
        let next_body = block(vec![statement(loop_expr)]);
        let type_item = S::node(
            "type_item",
            vec![
                tok("type"),
                S::leaf("type_identifier", "Item").at("name"),
                tok("="),
                yielded_ty.clone().at("type"),
                tok(";"),
            ],
        );
        let self_parameter = S::node(
            "self_parameter",
            vec![
                tok("&"),
                S::leaf("mutable_specifier", "mut"),
                S::leaf("self", "self"),
            ],
        );
        let next_item = S::node(
            "function_item",
            vec![
                tok("fn"),
                S::leaf("identifier", "next").at("name"),
                S::node("parameters", vec![tok("("), self_parameter, tok(")")]).at("parameters"),
                tok("->"),
                option_type(scoped_type(&["Self", "Item"])).at("return_type"),
                next_body.at("body"),
            ],
        );
        let impl_item = S::node(
            "impl_item",
            vec![
                tok("impl"),
                S::leaf("type_identifier", "Iterator").at("trait"),
                tok("for"),
                S::leaf("type_identifier", iterator_name.clone()).at("type"),
                S::node(
                    "declaration_list",
                    vec![tok("{"), type_item, next_item, tok("}")],
                )
                .at("body"),
            ],
        );

        let return_ty = if matches!(
            f.return_type,
            ValueType::Aggregate(id) | ValueType::Reference(id)
                if matches!(self.definition(id)?, T::Generator { .. })
        ) {
            self.ty(f.return_type)?
        } else {
            boxed_iterator(yielded_ty.clone())
        };
        let mut constructor_children = vec![];
        if let Some(visibility) = self.function_visibility(f, public)? {
            constructor_children.push(visibility);
        }
        constructor_children.push(tok("fn"));
        constructor_children.push(S::leaf("identifier", name).at("name"));
        let mut parameters = vec![tok("(")];
        for (index, p) in f.parameters.iter().enumerate() {
            if index > 0 {
                parameters.push(tok(","));
            }
            parameters.push(S::node(
                "parameter",
                vec![
                    S::leaf("mutable_specifier", "mut"),
                    self.names.ident(&p.name)?.at("pattern"),
                    tok(":"),
                    self.ty(p.value_type)?.at("type"),
                ],
            ));
        }
        parameters.push(tok(")"));
        constructor_children.push(S::node("parameters", parameters).at("parameters"));
        constructor_children.push(tok("->"));
        constructor_children.push(return_ty.at("return_type"));
        let mut initializers = vec![S::node(
            "field_initializer",
            vec![
                S::leaf("field_identifier", "state").at("field"),
                tok(":"),
                S::leaf("integer_literal", entry_state.to_string()).at("value"),
            ],
        )];
        for (field, ty) in &fields {
            let value = if let Some((source, optional)) = param_fields.get(field) {
                let value = ident(&self.names.identifier(source)?);
                if *optional {
                    call(S::leaf("identifier", "Some"), vec![value])
                } else {
                    value
                }
            } else if optional_fields.contains(field) {
                S::leaf("identifier", "None")
            } else {
                self.zero(*ty)?
            };
            initializers.push(S::node(
                "field_initializer",
                vec![
                    S::leaf("field_identifier", field.clone()).at("field"),
                    tok(":"),
                    value.at("value"),
                ],
            ));
        }
        for field in &defer_fields {
            initializers.push(S::node(
                "field_initializer",
                vec![
                    S::leaf("field_identifier", field.clone()).at("field"),
                    tok(":"),
                    S::leaf("identifier", "None").at("value"),
                ],
            ));
        }
        let mut init_list = vec![tok("{")];
        for (index, init) in initializers.into_iter().enumerate() {
            if index > 0 {
                init_list.push(tok(","));
            }
            init_list.push(init);
        }
        init_list.push(tok("}"));
        let structure = S::node(
            "struct_expression",
            vec![
                S::leaf("type_identifier", iterator_name.clone()).at("name"),
                S::node("field_initializer_list", init_list).at("body"),
            ],
        );
        let initial = call(scoped(&["Box", "new"]), vec![structure]);
        let mut constructor_body = vec![];
        if let Some(startup) = self.startup_call() {
            constructor_body.push(startup);
        }
        constructor_body.push(initial);
        constructor_children.push(block(constructor_body).at("body"));
        let constructor = S::node("function_item", constructor_children);
        let mut items = vec![struct_item, impl_item];
        if !defer_fields.is_empty() {
            let cleanup = defer_cleanup(&defer_fields);
            let drop_fn = S::node(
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
                    block(cleanup).at("body"),
                ],
            );
            let drop_impl = S::node(
                "impl_item",
                vec![
                    tok("impl"),
                    S::leaf("type_identifier", "Drop").at("trait"),
                    tok("for"),
                    S::leaf("type_identifier", iterator_name).at("type"),
                    S::node("declaration_list", vec![tok("{"), drop_fn, tok("}")]).at("body"),
                ],
            );
            items.push(drop_impl);
        }
        items.push(constructor);
        Ok(items)
    }
}
