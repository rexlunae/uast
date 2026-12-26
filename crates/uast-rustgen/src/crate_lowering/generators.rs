//! Generator functions lowered to lazy `Iterator` state machines.
use super::lowerer::{ident, if_expr, match_arm, match_expression, option_type};
use super::*;
use uast_semantic::{Function, TypeDefinition as T};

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

    fn generator_fields(&mut self, f: &Function) -> Result<Vec<(String, ValueType)>> {
        let mut fields = vec![];
        let mut seen = HashMap::new();
        let mut param_scope = HashMap::new();
        for p in &f.parameters {
            seen.insert(p.name.clone(), p.value_type);
            param_scope.insert(p.name.clone(), p.value_type);
            fields.push((p.name.clone(), p.value_type));
        }
        self.scopes = vec![param_scope];
        self.collect_generator_lets(&f.body, &mut fields, &mut seen)?;
        self.scopes.clear();
        Ok(fields)
    }

    fn collect_generator_lets(
        &mut self,
        stmts: &[Statement],
        fields: &mut Vec<(String, ValueType)>,
        seen: &mut HashMap<String, ValueType>,
    ) -> Result<()> {
        self.scopes.push(HashMap::new());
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
                        None => self.type_of(value)?,
                    };
                    if let Some(previous) = seen.get(name) {
                        if *previous != ty {
                            bail!("generator local `{name}` is bound with two different types");
                        }
                    } else {
                        seen.insert(name.clone(), ty);
                        fields.push((name.clone(), ty));
                    }
                    self.scopes
                        .last_mut()
                        .context("scope")?
                        .insert(name.clone(), ty);
                }
                Statement::If {
                    then_body,
                    else_body,
                    ..
                } => {
                    self.collect_generator_lets(then_body, fields, seen)?;
                    self.collect_generator_lets(else_body, fields, seen)?;
                }
                Statement::While { body, .. } => {
                    self.collect_generator_lets(body, fields, seen)?;
                }
                _ => {}
            }
        }
        self.scopes.pop();
        Ok(())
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
    let entry = alloc_arm(arms);
    let mut current = entry;
    for stmt in stmts {
        match stmt {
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
                arms[current].push(state_assign(0));
                arms[current].push(statement(S::node(
                    "return_expression",
                    vec![tok("return"), S::leaf("identifier", "None")],
                )));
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
        let fields = self.generator_fields(f)?;
        let mut field_map = HashMap::new();
        for (field, ty) in &fields {
            field_map.insert(field.clone(), *ty);
        }
        self.scopes = vec![field_map];
        self.generator_mode = true;
        self.current_declared_throws = None;
        self.current_returns_result = false;
        self.promoted.clear();
        self.receiver = None;
        let done = statement(S::node(
            "return_expression",
            vec![tok("return"), S::leaf("identifier", "None")],
        ));
        let mut arms: Vec<Vec<S>> = vec![vec![done]];
        let mut loops = vec![];
        let entry_state = compile_generator_block(self, &f.body, 0, &mut arms, &mut loops)?;
        self.generator_mode = false;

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
            field_nodes.push(S::node(
                "field_declaration",
                vec![
                    S::leaf("field_identifier", self.names.identifier(field)?).at("name"),
                    tok(":"),
                    self.ty(*ty)?.at("type"),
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
        let mut param_names = HashSet::new();
        for (index, p) in f.parameters.iter().enumerate() {
            if index > 0 {
                parameters.push(tok(","));
            }
            param_names.insert(p.name.clone());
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
            let value = if param_names.contains(field) {
                ident(&self.names.identifier(field)?)
            } else {
                self.zero(*ty)?
            };
            initializers.push(S::node(
                "field_initializer",
                vec![
                    S::leaf("field_identifier", self.names.identifier(field)?).at("field"),
                    tok(":"),
                    value.at("value"),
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
                S::leaf("type_identifier", iterator_name).at("name"),
                S::node("field_initializer_list", init_list).at("body"),
            ],
        );
        let initial = call(scoped(&["Box", "new"]), vec![structure]);
        constructor_children.push(block(vec![initial]).at("body"));
        let constructor = S::node("function_item", constructor_children);
        Ok(vec![struct_item, impl_item, constructor])
    }
}
