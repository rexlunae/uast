use crate::lowerer::{Lowerer, function_name, method_function_name};
use crate::node_support::{children, error, text};
use crate::{Error, GoType, LoweredExpression};
use tree_sitter::Node;
use uast_core::Span;
use uast_semantic::{
    BinaryOp, CaptureKind, Declaration, DeclarationKind, Expression, ExpressionKind as K, Function,
    Literal, Parameter, Projection, Statement, ValueType,
};

impl Lowerer<'_> {
    pub(crate) fn lower_call(&mut self, node: Node<'_>) -> Result<LoweredExpression, Error> {
        let function = node
            .child_by_field_name("function")
            .ok_or_else(|| error(node, "call without a function"))?;
        let arguments_node = node
            .child_by_field_name("arguments")
            .ok_or_else(|| error(node, "call without arguments"))?;
        if function.kind() == "identifier" {
            let name = text(function, self.source).to_string();
            if is_builtin(&name) {
                return self.lower_builtin(&name, arguments_node, node);
            }
            let type_name = crate::type_parser::predeclared_or_named(&name);
            let is_type = matches!(type_name, GoType::Named(_))
                && (self.package.structs.contains_key(&name)
                    || self.package.interfaces.contains_key(&name)
                    || self.package.aliases.contains_key(&name));
            if !matches!(type_name, GoType::Named(_)) || is_type {
                let argument_nodes = call_arguments(arguments_node);
                if argument_nodes.len() != 1 {
                    return Err(error(node, "a conversion takes one operand"));
                }
                return self.convert_to(type_name, argument_nodes[0], node);
            }
            if let Some(GoType::Func {
                parameters,
                results,
            }) = self.lookup(&name)
            {
                let callee = self.lower_identifier(function)?;
                return self.lower_call_value(callee, &parameters, &results, arguments_node, node);
            }
            let Some(signature) = self.package.functions.get(&name).cloned() else {
                return Err(error(function, format!("unknown function {name:?}")));
            };
            let mut out = Vec::new();
            let mut arguments = Vec::new();
            let argument_nodes = call_arguments(arguments_node);
            for (index, argument) in argument_nodes.iter().enumerate() {
                let expected = signature
                    .parameters
                    .get(index)
                    .map(|(_, ty)| ty.clone())
                    .ok_or_else(|| error(*argument, "too many function arguments"))?;
                let lowered = self.lower_expr(*argument)?;
                let lowered = self.coerce(lowered, &expected, *argument)?;
                out.extend(lowered.prelude);
                arguments.push(lowered.value);
            }
            let value = Expression::new(
                K::Call {
                    function: function_name(&name),
                    arguments,
                },
                Self::span(node),
            );
            let result_go = results_go_type(&signature.results);
            return Ok(LoweredExpression::with_prelude(out, value, result_go));
        }
        if function.kind() == "selector_expression" {
            let operand = function
                .child_by_field_name("operand")
                .ok_or_else(|| error(function, "selector call without an operand"))?;
            let field = function
                .child_by_field_name("field")
                .map(|field| text(field, self.source).to_string())
                .ok_or_else(|| error(function, "selector call without a field"))?;
            if operand.kind() == "identifier" {
                let package_name = text(operand, self.source);
                if self.lookup(package_name).is_none()
                    && let Some(path) = self.imports.get(package_name).cloned()
                {
                    return self.lower_package_call(&path, &field, arguments_node, node);
                }
            }
            return self.lower_method_call(operand, &field, arguments_node, node);
        }
        if function.kind() == "func_literal" {
            let callee = self.lower_func_literal_value(function)?;
            let GoType::Func {
                parameters,
                results,
            } = callee.ty.clone()
            else {
                return Err(error(function, "function literal has no callable type"));
            };
            return self.lower_call_value(callee, &parameters, &results, arguments_node, node);
        }
        let callee = self.lower_expr(function)?;
        let GoType::Func {
            parameters,
            results,
        } = self.resolve_alias(&callee.ty)
        else {
            return Err(error(function, "callee is not a function"));
        };
        self.lower_call_value(callee, &parameters, &results, arguments_node, node)
    }

    fn lower_call_value(
        &mut self,
        callee: LoweredExpression,
        parameters: &[GoType],
        results: &[GoType],
        arguments_node: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let mut out = callee.prelude;
        let argument_nodes = call_arguments(arguments_node);
        if argument_nodes.len() != parameters.len() {
            return Err(error(arguments_node, "call argument count mismatch"));
        }
        let mut arguments = Vec::new();
        for (argument, expected) in argument_nodes.iter().zip(parameters) {
            let lowered = self.lower_expr(*argument)?;
            let lowered = self.coerce(lowered, expected, *argument)?;
            out.extend(lowered.prelude);
            arguments.push(lowered.value);
        }
        let value = Expression::new(
            K::CallValue {
                callee: Box::new(callee.value),
                arguments,
            },
            Self::span(node),
        );
        Ok(LoweredExpression::with_prelude(
            out,
            value,
            results_go_type_slice(results),
        ))
    }
}

fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "len"
            | "cap"
            | "append"
            | "make"
            | "new"
            | "delete"
            | "copy"
            | "panic"
            | "recover"
            | "print"
            | "println"
    )
}

pub(crate) fn call_arguments(arguments: Node<'_>) -> Vec<Node<'_>> {
    children(arguments)
}

pub(crate) fn results_go_type(results: &[(String, GoType)]) -> GoType {
    match results.len() {
        0 => GoType::Void,
        1 => results[0].1.clone(),
        _ => GoType::Tuple(results.iter().map(|(_, ty)| ty.clone()).collect()),
    }
}

pub(crate) fn results_go_type_slice(results: &[GoType]) -> GoType {
    match results.len() {
        0 => GoType::Void,
        1 => results[0].clone(),
        _ => GoType::Tuple(results.to_vec()),
    }
}

impl Lowerer<'_> {
    fn lower_builtin(
        &mut self,
        name: &str,
        arguments: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let raw = children(arguments);
        match name {
            "len" | "cap" => {
                if raw.len() != 1 {
                    return Err(error(node, format!("{name} takes one argument")));
                }
                let lowered = self.lower_expr(unwrap_variadic(raw[0]))?;
                let ty = lowered.ty.clone();
                let value = self.length_expression(lowered.value, &ty, node)?;
                Ok(LoweredExpression::with_prelude(
                    lowered.prelude,
                    value,
                    GoType::Int64,
                ))
            }
            "append" => self.lower_append(&raw, node),
            "make" => self.lower_make(arguments, node),
            "delete" => {
                if raw.len() != 2 {
                    return Err(error(node, "delete takes a map and a key"));
                }
                let map = self.lower_expr(raw[0])?;
                let GoType::Map(key_go, _) = self.resolve_alias(&map.ty) else {
                    return Err(error(raw[0], "delete needs a map"));
                };
                let key = self.lower_expr(raw[1])?;
                let key = self.coerce(key, &key_go, raw[1])?;
                let mut prelude = map.prelude;
                prelude.extend(key.prelude);
                prelude.push(Statement::ContainerRemove {
                    container: map.value,
                    key: key.value,
                });
                Ok(LoweredExpression::with_prelude(
                    prelude,
                    Expression::new(K::Literal(Literal::Unit), Self::span(node)),
                    GoType::Void,
                ))
            }
            "new" => Err(crate::node_support::unsupported(
                node,
                "the new builtin; use a pointer to a local instead",
            )),
            "copy" | "panic" | "recover" => Err(crate::node_support::unsupported(
                node,
                format!("the {name} builtin").as_str(),
            )),
            "print" | "println" => Err(error(
                node,
                format!("the {name} builtin is supported only as a statement"),
            )),
            other => Err(error(node, format!("unknown builtin {other:?}"))),
        }
    }

    fn lower_append(
        &mut self,
        raw: &[Node<'_>],
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        if raw.is_empty() {
            return Err(error(node, "append needs a slice"));
        }
        let list = self.lower_expr(unwrap_variadic(raw[0]))?;
        let resolved = self.resolve_alias(&list.ty);
        let GoType::Slice(element) = resolved else {
            return Err(error(raw[0], "append needs a slice"));
        };
        let element = (*element).clone();
        let mut prelude = list.prelude;
        for argument in &raw[1..] {
            if argument.kind() == "variadic_argument" {
                let inner = children(*argument)
                    .into_iter()
                    .next()
                    .ok_or_else(|| error(*argument, "empty variadic argument"))?;
                let spread = self.lower_expr(inner)?;
                prelude.extend(spread.prelude);
                let name = self.fresh_name("each");
                prelude.push(Statement::ForEach {
                    name: name.clone(),
                    iterable: spread.value,
                    body: vec![Statement::Push {
                        list: list.value.clone(),
                        value: Expression::new(K::Name(name), Self::span(*argument)),
                    }],
                    label: None,
                });
            } else {
                let lowered = self.lower_expr(*argument)?;
                let lowered = self.coerce(lowered, &element, *argument)?;
                prelude.extend(lowered.prelude);
                prelude.push(Statement::Push {
                    list: list.value.clone(),
                    value: lowered.value,
                });
            }
        }
        Ok(LoweredExpression::with_prelude(
            prelude, list.value, list.ty,
        ))
    }

    fn lower_make(
        &mut self,
        arguments: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let parts = children(arguments);
        let Some(type_node) = parts.first().copied() else {
            return Err(error(node, "make without a type"));
        };
        let target =
            crate::type_parser::parse_type(type_node, self.source, &self.package.constant_ints)?;
        let resolved = self.resolve_alias(&target);
        match resolved {
            GoType::Slice(element) => {
                if parts.len() == 1 {
                    let slice_vt = self.value_type(&target, node)?;
                    let value = Expression::new(
                        K::Sequence {
                            value_type: slice_vt,
                            elements: Vec::new(),
                        },
                        Self::span(node),
                    );
                    return Ok(LoweredExpression::new(value, target));
                }
                let count_node = parts[1];
                let count = self.lower_expr(count_node)?;
                let count = self.coerce(count, &GoType::Int64, count_node)?;
                let helper = self.make_slice_helper(&element, node)?;
                let value = Expression::new(
                    K::Call {
                        function: helper,
                        arguments: vec![count.value],
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::with_prelude(
                    count.prelude,
                    value,
                    target,
                ))
            }
            GoType::Map(_, _) => {
                let map_vt = self.value_type(&target, node)?;
                let value = Expression::new(
                    K::TypedMap {
                        value_type: map_vt,
                        entries: Vec::new(),
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::new(value, target))
            }
            GoType::Chan(_) => {
                let (base, reference) = self.channel_value_types(&target, node)?;
                let value = Expression::new(
                    K::Share {
                        value: Box::new(Expression::new(
                            K::ChannelNew { value_type: base },
                            Self::span(node),
                        )),
                        value_type: reference,
                    },
                    Self::span(node),
                );
                Ok(LoweredExpression::new(value, target))
            }
            other => Err(error(node, format!("make of {other:?} is not supported"))),
        }
    }

    fn make_slice_helper(&mut self, element: &GoType, node: Node<'_>) -> Result<String, Error> {
        let element_vt = self.value_type(element, node)?;
        let slice_go = GoType::Slice(Box::new(element.clone()));
        let slice_vt = self.value_type(&slice_go, node)?;
        let i64_vt = self.types.value_type(&GoType::Int64).map_err(Error::new)?;
        let zero_element = self.zero_expression(element.clone(), element_vt)?;
        let helper_name = self.fresh_name("make_slice");
        let list_name = self.fresh_name("list");
        let index_name = self.fresh_name("index");
        let one = Expression::new(
            K::Literal(Literal::Fixed {
                value: "1".into(),
                bits: 64,
                signedness: uast_semantic::Signedness::Signed,
            }),
            Span::EMPTY,
        );
        self.program.functions.push(Function {
            name: helper_name.clone(),
            parameters: vec![Parameter::new("count", i64_vt, Span::EMPTY)],
            return_type: slice_vt,
            body: vec![
                Statement::Let {
                    name: list_name.clone(),
                    value_type: Some(slice_vt),
                    value: Expression::new(
                        K::Sequence {
                            value_type: slice_vt,
                            elements: Vec::new(),
                        },
                        Span::EMPTY,
                    ),
                    span: Span::EMPTY,
                },
                Statement::Let {
                    name: index_name.clone(),
                    value_type: Some(i64_vt),
                    value: Expression::new(
                        K::Literal(Literal::Fixed {
                            value: "0".into(),
                            bits: 64,
                            signedness: uast_semantic::Signedness::Signed,
                        }),
                        Span::EMPTY,
                    ),
                    span: Span::EMPTY,
                },
                Statement::While {
                    condition: Expression::new(
                        K::Binary {
                            op: BinaryOp::Less,
                            left: Box::new(Expression::new(
                                K::Name(index_name.clone()),
                                Span::EMPTY,
                            )),
                            right: Box::new(Expression::new(K::Name("count".into()), Span::EMPTY)),
                        },
                        Span::EMPTY,
                    ),
                    body: vec![
                        Statement::Push {
                            list: Expression::new(K::Name(list_name.clone()), Span::EMPTY),
                            value: zero_element,
                        },
                        Statement::Assign {
                            name: index_name.clone(),
                            value: Expression::new(
                                K::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(Expression::new(
                                        K::Name(index_name),
                                        Span::EMPTY,
                                    )),
                                    right: Box::new(one),
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                    ],
                    label: None,
                },
                Statement::Return {
                    value: Expression::new(K::Name(list_name), Span::EMPTY),
                },
            ],
            span: Span::EMPTY,
        });
        Ok(helper_name)
    }
}

fn unwrap_variadic(node: Node<'_>) -> Node<'_> {
    if node.kind() == "variadic_argument" {
        children(node).into_iter().next().unwrap_or(node)
    } else {
        node
    }
}

impl Lowerer<'_> {
    fn lower_method_call(
        &mut self,
        operand_node: Node<'_>,
        method_name: &str,
        arguments_node: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let receiver = self.lower_expr(operand_node)?;
        let resolved = self.resolve_alias(&receiver.ty);
        if let GoType::Named(name) = &resolved
            && let Some(sync_type) = crate::SyncType::from_go_name(name)
        {
            return self.lower_sync_method(sync_type, receiver, method_name, arguments_node, node);
        }
        if receiver.ty == GoType::Error
            || resolved == GoType::String
            || receiver.ty == GoType::String
        {
            if method_name == "Error" && children(arguments_node).is_empty() {
                return Ok(LoweredExpression::with_prelude(
                    receiver.prelude,
                    receiver.value,
                    GoType::String,
                ));
            }
            return Err(error(
                node,
                format!("no method {method_name:?} on a string"),
            ));
        }
        if let GoType::Named(name) = &resolved
            && self.types.interface_id(name).is_some()
        {
            let interface = self
                .package
                .interfaces
                .get(name)
                .cloned()
                .ok_or_else(|| error(node, "unknown interface"))?;
            let method = interface
                .methods
                .iter()
                .find(|method| method.name == method_name)
                .ok_or_else(|| {
                    error(
                        node,
                        format!("interface {name:?} has no method {method_name:?}"),
                    )
                })?;
            let mut out = receiver.prelude;
            let mut arguments = vec![receiver.value];
            let argument_nodes = call_arguments(arguments_node);
            if argument_nodes.len() != method.signature.parameters.len() {
                return Err(error(node, "method argument count mismatch"));
            }
            for (argument, (_, expected)) in argument_nodes.iter().zip(&method.signature.parameters)
            {
                let lowered = self.lower_expr(*argument)?;
                let lowered = self.coerce(lowered, expected, *argument)?;
                out.extend(lowered.prelude);
                arguments.push(lowered.value);
            }
            let function = format!("__uast_iface_{name}__{method_name}");
            let value = Expression::new(
                K::Call {
                    function,
                    arguments,
                },
                Self::span(node),
            );
            let result = results_go_type(&method.signature.results);
            return Ok(LoweredExpression::with_prelude(out, value, result));
        }
        let (struct_name, pointer_receiver) = match &resolved {
            GoType::Named(name) => (name.clone(), false),
            GoType::Pointer(inner) => match inner.as_ref() {
                GoType::Named(name) => (name.clone(), true),
                _ => return Err(error(node, "method call on unsupported receiver")),
            },
            _ => return Err(error(node, format!("method call on {resolved:?}"))),
        };
        let Some(method) = self
            .package
            .methods
            .get(&struct_name)
            .and_then(|methods| methods.get(method_name))
            .cloned()
        else {
            return Err(error(
                node,
                format!("no method {method_name:?} on type {struct_name:?}"),
            ));
        };
        let borrow_vt = self
            .types
            .borrow_value_type(&GoType::Named(struct_name.clone()), method.receiver_pointer)
            .map_err(|message| error(node, message))?;
        let (mut prelude, mut place) = self.place_for_lowered(receiver, node)?;
        if pointer_receiver {
            place.path.push(Projection::Target);
        }
        let receiver_value = Expression::new(
            K::Borrow {
                place,
                value_type: borrow_vt,
            },
            Self::span(operand_node),
        );
        let argument_nodes = call_arguments(arguments_node);
        if argument_nodes.len() != method.signature.parameters.len() {
            return Err(error(node, "method argument count mismatch"));
        }
        let mut arguments = vec![receiver_value];
        for (argument, (_, expected)) in argument_nodes.iter().zip(&method.signature.parameters) {
            let lowered = self.lower_expr(*argument)?;
            let lowered = self.coerce(lowered, expected, *argument)?;
            prelude.extend(lowered.prelude);
            arguments.push(lowered.value);
        }
        let value = Expression::new(
            K::Call {
                function: method_function_name(&struct_name, method_name),
                arguments,
            },
            Self::span(node),
        );
        let result = results_go_type(&method.signature.results);
        Ok(LoweredExpression::with_prelude(prelude, value, result))
    }
}

impl Lowerer<'_> {
    fn lower_sync_method(
        &mut self,
        sync_type: crate::SyncType,
        receiver: LoweredExpression,
        method_name: &str,
        arguments_node: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        use crate::SyncType;
        let argument_nodes = call_arguments(arguments_node);
        let expected = match (sync_type, method_name) {
            (SyncType::Mutex | SyncType::RwMutex, "Lock" | "Unlock") => 0,
            (SyncType::RwMutex, "RLock" | "RUnlock") => 0,
            (SyncType::Mutex | SyncType::RwMutex, "TryLock") => 0,
            (SyncType::WaitGroup, "Add") => 1,
            (SyncType::WaitGroup, "Done" | "Wait") => 0,
            (_, other) => {
                return Err(error(node, format!("unsupported sync method {other:?}")));
            }
        };
        if argument_nodes.len() != expected {
            return Err(error(node, "sync method argument count mismatch"));
        }
        let mut prelude = receiver.prelude;
        for argument in argument_nodes {
            let lowered = self.lower_expr(argument)?;
            prelude.extend(lowered.prelude);
            prelude.push(Statement::Evaluate {
                value: lowered.value,
            });
        }
        let (value, result) = if method_name == "TryLock" {
            (
                Expression::new(K::Literal(Literal::Boolean(true)), Self::span(node)),
                GoType::Bool,
            )
        } else {
            (
                Expression::new(K::Literal(Literal::Unit), Self::span(node)),
                GoType::Void,
            )
        };
        Ok(LoweredExpression::with_prelude(prelude, value, result))
    }
}

impl Lowerer<'_> {
    pub(crate) fn lower_package_value(
        &mut self,
        path: &str,
        field: &str,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        match (path, field) {
            ("math", "Pi") => Ok(LoweredExpression::new(
                Expression::new(
                    K::Literal(Literal::Float("3.141592653589793".into())),
                    Self::span(node),
                ),
                GoType::Float64,
            )),
            ("math", "E") => Ok(LoweredExpression::new(
                Expression::new(
                    K::Literal(Literal::Float("2.718281828459045".into())),
                    Self::span(node),
                ),
                GoType::Float64,
            )),
            ("io", "EOF") => Ok(LoweredExpression::new(
                Expression::new(K::Literal(Literal::String("EOF".into())), Self::span(node)),
                GoType::Error,
            )),
            _ => Err(crate::node_support::unsupported(
                node,
                &format!("package value {path}.{field}"),
            )),
        }
    }

    fn lower_package_call(
        &mut self,
        path: &str,
        member: &str,
        arguments_node: Node<'_>,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let argument_nodes = call_arguments(arguments_node);
        match (path, member) {
            ("fmt", "Errorf") => {
                let formatted = self.format_arguments(&argument_nodes, false, node)?;
                Ok(LoweredExpression::with_prelude(
                    formatted.prelude,
                    formatted.value,
                    GoType::Error,
                ))
            }
            ("fmt", "Sprintf") => self.format_arguments(&argument_nodes, false, node),
            ("errors", "New") => {
                if argument_nodes.len() != 1 {
                    return Err(error(node, "errors.New takes one string"));
                }
                let message = self.lower_expr(argument_nodes[0])?;
                let message = self.coerce(message, &GoType::String, argument_nodes[0])?;
                Ok(LoweredExpression::with_prelude(
                    message.prelude,
                    message.value,
                    GoType::Error,
                ))
            }
            ("strings", _) => self.lower_strings_call(member, &argument_nodes, node),
            ("bytes", _) => self.lower_bytes_call(member, &argument_nodes, node),
            ("sort", _) => self.lower_sort_call(member, &argument_nodes, node),
            ("math", _) => self.lower_math_call(member, &argument_nodes, node),
            ("fmt", "Println" | "Print" | "Printf") => {
                Err(error(node, "fmt printing is supported only as a statement"))
            }
            _ => Err(crate::node_support::unsupported(
                node,
                &format!("standard library call {path}.{member}"),
            )),
        }
    }

    pub(crate) fn intrinsic_call(
        &mut self,
        intrinsic: crate::intrinsic::GoIntrinsic,
        lowered: Vec<LoweredExpression>,
        parameter_types: Vec<GoType>,
        result: GoType,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        if lowered.len() != parameter_types.len() {
            return Err(error(
                node,
                format!(
                    "{} takes {} arguments",
                    intrinsic.symbol(),
                    parameter_types.len()
                ),
            ));
        }
        let mut out = Vec::new();
        let mut arguments = Vec::new();
        let mut semantic_parameters = Vec::new();
        for (index, (argument, expected)) in
            lowered.into_iter().zip(parameter_types.iter()).enumerate()
        {
            let argument = self.coerce(argument, expected, node)?;
            out.extend(argument.prelude);
            let value_type = self.value_type(expected, node)?;
            semantic_parameters.push(Parameter::new(format!("a{index}"), value_type, Span::EMPTY));
            arguments.push(argument.value);
        }
        let result_type = if result == GoType::Void {
            ValueType::Unit
        } else {
            self.value_type(&result, node)?
        };
        let symbol = intrinsic.symbol();
        if let Some(existing) = self
            .program
            .declarations
            .iter()
            .find(|declaration| declaration.name == symbol)
        {
            if existing.return_type != result_type
                || existing.parameters.len() != semantic_parameters.len()
                || existing
                    .parameters
                    .iter()
                    .zip(&semantic_parameters)
                    .any(|(a, b)| a.value_type != b.value_type)
            {
                return Err(error(
                    node,
                    format!("intrinsic {symbol} called with conflicting types"),
                ));
            }
        } else {
            self.program.declarations.push(Declaration {
                name: symbol.to_string(),
                parameters: semantic_parameters,
                return_type: result_type,
                span: Span::EMPTY,
                kind: DeclarationKind::Function,
            });
        }
        let value = Expression::new(
            K::Call {
                function: symbol.to_string(),
                arguments,
            },
            Self::span(node),
        );
        Ok(LoweredExpression::with_prelude(out, value, result))
    }
}

impl Lowerer<'_> {
    fn lower_stdlib_arguments(
        &mut self,
        nodes: &[Node<'_>],
        expected: usize,
        node: Node<'_>,
    ) -> Result<Vec<LoweredExpression>, Error> {
        if nodes.len() != expected {
            return Err(error(
                node,
                format!("expected {expected} arguments, found {}", nodes.len()),
            ));
        }
        let mut lowered = Vec::new();
        for argument in nodes {
            lowered.push(self.lower_expr(*argument)?);
        }
        Ok(lowered)
    }

    fn lower_strings_call(
        &mut self,
        member: &str,
        arguments: &[Node<'_>],
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        use crate::intrinsic::GoIntrinsic as I;
        let string_list = GoType::Slice(Box::new(GoType::String));
        let (intrinsic, parameters, result) = match member {
            "ToUpper" => (I::StringToUpper, vec![GoType::String], GoType::String),
            "ToLower" => (I::StringToLower, vec![GoType::String], GoType::String),
            "TrimSpace" => (I::StringTrimSpace, vec![GoType::String], GoType::String),
            "Contains" => (
                I::StringContains,
                vec![GoType::String, GoType::String],
                GoType::Bool,
            ),
            "HasPrefix" => (
                I::StringHasPrefix,
                vec![GoType::String, GoType::String],
                GoType::Bool,
            ),
            "HasSuffix" => (
                I::StringHasSuffix,
                vec![GoType::String, GoType::String],
                GoType::Bool,
            ),
            "Index" => (
                I::StringIndex,
                vec![GoType::String, GoType::String],
                GoType::Int64,
            ),
            "Count" => (
                I::StringCount,
                vec![GoType::String, GoType::String],
                GoType::Int64,
            ),
            "Repeat" => (
                I::StringRepeat,
                vec![GoType::String, GoType::Int64],
                GoType::String,
            ),
            "ReplaceAll" => (
                I::StringReplaceAll,
                vec![GoType::String, GoType::String, GoType::String],
                GoType::String,
            ),
            "Join" => (
                I::StringJoin,
                vec![string_list.clone(), GoType::String],
                GoType::String,
            ),
            "Split" => (
                I::StringSplit,
                vec![GoType::String, GoType::String],
                string_list,
            ),
            other => {
                return Err(crate::node_support::unsupported(
                    node,
                    &format!("strings.{other}"),
                ));
            }
        };
        let count = parameters.len();
        let lowered = self.lower_stdlib_arguments(arguments, count, node)?;
        self.intrinsic_call(intrinsic, lowered, parameters, result, node)
    }

    fn lower_bytes_call(
        &mut self,
        member: &str,
        arguments: &[Node<'_>],
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        use crate::intrinsic::GoIntrinsic as I;
        let bytes = GoType::Slice(Box::new(GoType::Uint8));
        let (intrinsic, parameters, result) = match member {
            "Contains" => (
                I::BytesContains,
                vec![bytes.clone(), bytes.clone()],
                GoType::Bool,
            ),
            "Equal" => (
                I::BytesEqual,
                vec![bytes.clone(), bytes.clone()],
                GoType::Bool,
            ),
            "ToUpper" => (I::BytesToUpper, vec![bytes.clone()], bytes.clone()),
            "ToLower" => (I::BytesToLower, vec![bytes.clone()], bytes),
            other => {
                return Err(crate::node_support::unsupported(
                    node,
                    &format!("bytes.{other}"),
                ));
            }
        };
        let count = parameters.len();
        let lowered = self.lower_stdlib_arguments(arguments, count, node)?;
        self.intrinsic_call(intrinsic, lowered, parameters, result, node)
    }

    fn lower_sort_call(
        &mut self,
        member: &str,
        arguments: &[Node<'_>],
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        use crate::intrinsic::GoIntrinsic as I;
        let (intrinsic, element) = match member {
            "Ints" => (I::SortInts, GoType::Int64),
            "Strings" => (I::SortStrings, GoType::String),
            "Float64s" => (I::SortFloat64s, GoType::Float64),
            other => {
                return Err(crate::node_support::unsupported(
                    node,
                    &format!("sort.{other}"),
                ));
            }
        };
        let parameters = vec![GoType::Slice(Box::new(element))];
        let lowered = self.lower_stdlib_arguments(arguments, 1, node)?;
        self.intrinsic_call(intrinsic, lowered, parameters, GoType::Void, node)
    }

    fn lower_math_call(
        &mut self,
        member: &str,
        arguments: &[Node<'_>],
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        use crate::intrinsic::GoIntrinsic as I;
        let (intrinsic, arity) = match member {
            "Sqrt" => (I::MathSqrt, 1),
            "Abs" => (I::MathAbs, 1),
            "Sin" => (I::MathSin, 1),
            "Cos" => (I::MathCos, 1),
            "Tan" => (I::MathTan, 1),
            "Floor" => (I::MathFloor, 1),
            "Ceil" => (I::MathCeil, 1),
            "Round" => (I::MathRound, 1),
            "Log" => (I::MathLog, 1),
            "Exp" => (I::MathExp, 1),
            "Pow" => (I::MathPow, 2),
            "Max" => (I::MathMax, 2),
            "Min" => (I::MathMin, 2),
            other => {
                return Err(crate::node_support::unsupported(
                    node,
                    &format!("math.{other}"),
                ));
            }
        };
        let parameters = vec![GoType::Float64; arity];
        let lowered = self.lower_stdlib_arguments(arguments, arity, node)?;
        self.intrinsic_call(intrinsic, lowered, parameters, GoType::Float64, node)
    }
}

impl Lowerer<'_> {
    fn value_to_string(
        &mut self,
        lowered: LoweredExpression,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        use crate::intrinsic::GoIntrinsic as I;
        let resolved = self.resolve_alias(&lowered.ty);
        match resolved {
            GoType::String | GoType::Error => Ok(lowered),
            GoType::Bool => self.intrinsic_call(
                I::ToStringBool,
                vec![lowered],
                vec![GoType::Bool],
                GoType::String,
                node,
            ),
            GoType::Int8 | GoType::Int16 | GoType::Int32 | GoType::Int64 => self.intrinsic_call(
                I::ToStringI64,
                vec![lowered],
                vec![GoType::Int64],
                GoType::String,
                node,
            ),
            GoType::Uint8 | GoType::Uint16 | GoType::Uint32 | GoType::Uint64 | GoType::Uintptr => {
                let converted =
                    LoweredExpression::with_prelude(lowered.prelude, lowered.value, GoType::Int64);
                self.intrinsic_call(
                    I::ToStringI64,
                    vec![converted],
                    vec![GoType::Int64],
                    GoType::String,
                    node,
                )
            }
            GoType::Float32 | GoType::Float64 => self.intrinsic_call(
                I::ToStringF64,
                vec![lowered],
                vec![GoType::Float64],
                GoType::String,
                node,
            ),
            GoType::Slice(element) if *element == GoType::Uint8 => self.intrinsic_call(
                I::StringFromBytes,
                vec![lowered],
                vec![GoType::Slice(Box::new(GoType::Uint8))],
                GoType::String,
                node,
            ),
            other => Err(error(node, format!("cannot format a {other:?} with %v"))),
        }
    }

    fn format_arguments(
        &mut self,
        arguments: &[Node<'_>],
        trim_newline: bool,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let Some(format_node) = arguments.first().copied() else {
            return Err(error(node, "formatting needs a format string"));
        };
        if !matches!(
            format_node.kind(),
            "interpreted_string_literal" | "raw_string_literal"
        ) {
            return Err(crate::node_support::unsupported(
                format_node,
                "a non-constant format string",
            ));
        }
        let mut format = crate::literals::string_literal(format_node, self.source)?;
        if trim_newline && format.ends_with('\n') {
            format.pop();
        }
        let value_nodes = &arguments[1..];
        let mut prelude = Vec::new();
        let mut current: Option<Expression> = None;
        let mut literal = String::new();
        let mut consumed = 0usize;
        let mut chars = format.chars().peekable();
        let append_literal = |current: &mut Option<Expression>, literal: &mut String| {
            if literal.is_empty() {
                return;
            }
            let piece = Expression::new(
                K::Literal(Literal::String(std::mem::take(literal))),
                Self::span(node),
            );
            *current = Some(match current.take() {
                None => piece,
                Some(previous) => Expression::new(
                    K::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(previous),
                        right: Box::new(piece),
                    },
                    Self::span(node),
                ),
            });
        };
        while let Some(c) = chars.next() {
            if c != '%' {
                literal.push(c);
                continue;
            }
            let Some(verb) = chars.next() else {
                return Err(error(format_node, "format string ends with %"));
            };
            if verb == '%' {
                literal.push('%');
                continue;
            }
            append_literal(&mut current, &mut literal);
            let Some(value_node) = value_nodes.get(consumed).copied() else {
                return Err(error(format_node, "too few format arguments"));
            };
            consumed += 1;
            let lowered = self.lower_expr(value_node)?;
            let piece = match verb {
                'd' | 'i' => {
                    let resolved = self.resolve_alias(&lowered.ty);
                    if !resolved.is_integer() {
                        return Err(error(value_node, "%d expects an integer"));
                    }
                    let lowered = self.coerce(lowered, &GoType::Int64, value_node)?;
                    self.intrinsic_call(
                        crate::intrinsic::GoIntrinsic::ToStringI64,
                        vec![lowered],
                        vec![GoType::Int64],
                        GoType::String,
                        value_node,
                    )?
                }
                't' => {
                    let lowered = self.coerce(lowered, &GoType::Bool, value_node)?;
                    self.intrinsic_call(
                        crate::intrinsic::GoIntrinsic::ToStringBool,
                        vec![lowered],
                        vec![GoType::Bool],
                        GoType::String,
                        value_node,
                    )?
                }
                'f' | 'g' => {
                    let resolved = self.resolve_alias(&lowered.ty);
                    if !resolved.is_float() {
                        return Err(error(value_node, "%f expects a float"));
                    }
                    let lowered = self.coerce(lowered, &GoType::Float64, value_node)?;
                    self.intrinsic_call(
                        crate::intrinsic::GoIntrinsic::ToStringF64,
                        vec![lowered],
                        vec![GoType::Float64],
                        GoType::String,
                        value_node,
                    )?
                }
                's' | 'v' => self.value_to_string(lowered, value_node)?,
                other => {
                    return Err(error(
                        format_node,
                        format!("unsupported format verb %{other}"),
                    ));
                }
            };
            prelude.extend(piece.prelude);
            current = Some(match current.take() {
                None => piece.value,
                Some(previous) => Expression::new(
                    K::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(previous),
                        right: Box::new(piece.value),
                    },
                    Self::span(node),
                ),
            });
        }
        append_literal(&mut current, &mut literal);
        if consumed != value_nodes.len() {
            return Err(error(node, "too many format arguments"));
        }
        let value = current.unwrap_or_else(|| {
            Expression::new(K::Literal(Literal::String(String::new())), Self::span(node))
        });
        Ok(LoweredExpression::with_prelude(
            prelude,
            value,
            GoType::String,
        ))
    }
}

impl Lowerer<'_> {
    pub(crate) fn lower_print_call_statement(
        &mut self,
        node: Node<'_>,
    ) -> Result<Option<Vec<Statement>>, Error> {
        if node.kind() != "call_expression" {
            return Ok(None);
        }
        let Some(function) = node.child_by_field_name("function") else {
            return Ok(None);
        };
        let Some(arguments_node) = node.child_by_field_name("arguments") else {
            return Ok(None);
        };
        let argument_nodes = call_arguments(arguments_node);
        if function.kind() == "identifier" {
            let name = text(function, self.source);
            if name == "println" || name == "print" {
                let mut out = Vec::new();
                let mut values = Vec::new();
                for argument in &argument_nodes {
                    let lowered = self.lower_expr(unwrap_variadic(*argument))?;
                    out.extend(lowered.prelude);
                    values.push(lowered.value);
                }
                out.push(Statement::Print { values });
                return Ok(Some(out));
            }
            return Ok(None);
        }
        if function.kind() != "selector_expression" {
            return Ok(None);
        }
        let Some(operand) = function.child_by_field_name("operand") else {
            return Ok(None);
        };
        let Some(field) = function.child_by_field_name("field") else {
            return Ok(None);
        };
        if operand.kind() != "identifier" {
            return Ok(None);
        }
        let package = text(operand, self.source);
        if self.lookup(package).is_some() {
            return Ok(None);
        }
        let Some(path) = self.imports.get(package).cloned() else {
            return Ok(None);
        };
        if path != "fmt" {
            return Ok(None);
        }
        let member = text(field, self.source);
        match member {
            "Println" | "Print" => {
                let mut out = Vec::new();
                let mut values = Vec::new();
                for argument in &argument_nodes {
                    let lowered = self.lower_expr(unwrap_variadic(*argument))?;
                    out.extend(lowered.prelude);
                    values.push(lowered.value);
                }
                out.push(Statement::Print { values });
                Ok(Some(out))
            }
            "Printf" => {
                let formatted = self.format_arguments(&argument_nodes, true, node)?;
                let mut out = formatted.prelude;
                out.push(Statement::Print {
                    values: vec![formatted.value],
                });
                Ok(Some(out))
            }
            "Fprintln" | "Fprint" | "Fprintf" => Err(crate::node_support::unsupported(
                node,
                "fmt printing to an explicit writer",
            )),
            _ => Ok(None),
        }
    }

    pub(crate) fn lower_func_literal_value(
        &mut self,
        node: Node<'_>,
    ) -> Result<LoweredExpression, Error> {
        let signature = crate::parameter_parser::parse_signature(
            node,
            self.source,
            &self.package.constant_ints,
        )?;
        let body = node
            .child_by_field_name("body")
            .ok_or_else(|| error(node, "function literal without a body"))?;
        let parameter_names: Vec<String> = signature
            .parameters
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        let captures = self.collect_captures(body, &parameter_names);
        if !captures.is_empty() {
            return Err(crate::node_support::unsupported(
                node,
                "a function literal capturing local variables as a value",
            ));
        }
        let helper_name = self.fresh_name("func_value");
        let mut parameters = Vec::new();
        for (name, ty) in &signature.parameters {
            parameters.push(Parameter::new(
                name.clone(),
                self.value_type(ty, node)?,
                Span::EMPTY,
            ));
        }
        let result_types: Vec<GoType> =
            signature.results.iter().map(|(_, ty)| ty.clone()).collect();
        let return_type = self
            .types
            .result_value_type(&result_types)
            .map_err(|message| error(node, message))?;
        let previous_results = std::mem::replace(&mut self.results, result_types);
        let previous_named = std::mem::take(&mut self.named_results);
        let previous_receiver = self.receiver_var.take();
        self.push_scope();
        for (name, ty) in &signature.parameters {
            self.declare(name, ty.clone());
        }
        let body_statements = self.lower_block(body)?;
        self.pop_scope();
        self.results = previous_results;
        self.named_results = previous_named;
        self.receiver_var = previous_receiver;
        self.program.functions.push(Function {
            name: helper_name.clone(),
            parameters,
            return_type,
            body: body_statements,
            span: Self::span(node),
        });
        let func_go = GoType::Func {
            parameters: signature.parameter_types(),
            results: signature.result_types(),
        };
        let (parameters_vt, result_vt) = self
            .types
            .signature_types(&signature)
            .map_err(|message| error(node, message))?;
        let fn_vt = self
            .types
            .function_value_type(parameters_vt, result_vt, CaptureKind::None);
        let value = Expression::new(
            K::Closure {
                function: helper_name,
                value_type: fn_vt,
                captures: Vec::new(),
            },
            Self::span(node),
        );
        Ok(LoweredExpression::new(value, func_go))
    }
}
