use crate::lowerer::{Lowerer, function_name, method_function_name};
use crate::node_support::{children, error, text};
use crate::{Error, FunctionSignature, GoType};
use tree_sitter::Node;
use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Function, FunctionMeta, Linkage, Literal, Parameter,
    Signedness, Statement, ValueType, Visibility,
};

impl Lowerer<'_> {
    pub(crate) fn lower_declarations(&mut self) -> Result<(), Error> {
        for child in children(self.root) {
            match child.kind() {
                "function_declaration" => self.lower_function_declaration(child)?,
                "method_declaration" => self.lower_method_declaration(child)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn lower_function_declaration(&mut self, node: Node<'_>) -> Result<(), Error> {
        let Some(name_node) = node.child_by_field_name("name") else {
            return Err(error(node, "function declaration without a name"));
        };
        let go_name = text(name_node, self.source).to_string();
        let Some(signature) = self.package.functions.get(&go_name).cloned() else {
            return Err(error(node, "function is missing from the package index"));
        };
        let Some(body) = node.child_by_field_name("body") else {
            return Ok(());
        };
        let name = function_name(&go_name);
        let mut parameters = Vec::new();
        for (parameter_name, ty) in &signature.parameters {
            let value_type = self.value_type(ty, node)?;
            parameters.push(Parameter::new(
                parameter_name.clone(),
                value_type,
                Span::EMPTY,
            ));
        }
        let result_types: Vec<GoType> =
            signature.results.iter().map(|(_, ty)| ty.clone()).collect();
        let return_type = self
            .types
            .result_value_type(&result_types)
            .map_err(Error::new)?;
        let previous_results = std::mem::replace(&mut self.results, result_types);
        let previous_named = std::mem::take(&mut self.named_results);
        let previous_receiver = self.receiver_var.take();
        self.push_scope();
        for parameter in &parameters {
            self.declare(
                &parameter.name,
                signature_parameter_type(&signature, parameter),
            );
        }
        let body_statements = self.lower_block(body)?;
        self.pop_scope();
        self.results = previous_results;
        self.named_results = previous_named;
        self.receiver_var = previous_receiver;
        let meta = FunctionMeta {
            linkage: Linkage::External,
            visibility: go_visibility(&go_name),
            ..Default::default()
        };
        self.program.function_meta.insert(name.clone(), meta);
        self.program.functions.push(Function {
            name: name.clone(),
            parameters,
            return_type,
            body: body_statements,
            span: Self::span(node),
        });
        if go_name == "main" && self.package.package_name == "main" {
            self.add_entry_wrapper();
        }
        Ok(())
    }

    fn lower_method_declaration(&mut self, node: Node<'_>) -> Result<(), Error> {
        let receiver = node
            .child_by_field_name("receiver")
            .ok_or_else(|| error(node, "method without a receiver"))?;
        let receivers = crate::parameter_parser::parse_parameter_list(
            receiver,
            self.source,
            &self.package.constant_ints,
        )?;
        let Some((receiver_name, receiver_type_node)) = receivers.into_iter().next() else {
            return Err(error(receiver, "method receiver is empty"));
        };
        let (receiver_type, receiver_pointer) = match receiver_type_node {
            GoType::Named(name) => (name, false),
            GoType::Pointer(inner) => match *inner {
                GoType::Named(name) => (name, true),
                _ => return Err(error(receiver, "unsupported method receiver")),
            },
            _ => return Err(error(receiver, "unsupported method receiver")),
        };
        let name_node = node
            .child_by_field_name("name")
            .ok_or_else(|| error(node, "method without a name"))?;
        let method_name = text(name_node, self.source).to_string();
        let method = self
            .package
            .methods
            .get(&receiver_type)
            .and_then(|methods| methods.get(&method_name))
            .cloned()
            .ok_or_else(|| error(node, "method is missing from the package index"))?;
        let Some(body) = node.child_by_field_name("body") else {
            return Ok(());
        };
        let function_name = method_function_name(&receiver_type, &method_name);
        let receiver_go = GoType::Named(receiver_type.clone());
        let receiver_value = self
            .types
            .borrow_value_type(&receiver_go, receiver_pointer)
            .map_err(|message| error(node, message))?;
        let mut parameters = vec![Parameter::new(
            receiver_name.clone(),
            receiver_value,
            Span::EMPTY,
        )];
        for (parameter_name, ty) in &method.signature.parameters {
            let value_type = self.value_type(ty, node)?;
            parameters.push(Parameter::new(
                parameter_name.clone(),
                value_type,
                Span::EMPTY,
            ));
        }
        let result_types: Vec<GoType> = method
            .signature
            .results
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect();
        let return_type = self
            .types
            .result_value_type(&result_types)
            .map_err(Error::new)?;
        let previous_results = std::mem::replace(&mut self.results, result_types);
        let previous_named = std::mem::take(&mut self.named_results);
        let previous_receiver = self.receiver_var.replace(receiver_name.clone());
        self.push_scope();
        self.declare(&receiver_name, receiver_go);
        for (parameter_name, ty) in &method.signature.parameters {
            self.declare(parameter_name, ty.clone());
        }
        let body_statements = self.lower_block(body)?;
        self.pop_scope();
        self.results = previous_results;
        self.named_results = previous_named;
        self.receiver_var = previous_receiver;
        let meta = FunctionMeta {
            linkage: Linkage::External,
            visibility: go_visibility(&method_name),
            ..Default::default()
        };
        self.program
            .function_meta
            .insert(function_name.clone(), meta);
        self.program.functions.push(Function {
            name: function_name,
            parameters,
            return_type,
            body: body_statements,
            span: Self::span(node),
        });
        Ok(())
    }

    fn add_entry_wrapper(&mut self) {
        let name = "__go_entry".to_string();
        let i32_type = ValueType::Fixed {
            bits: 32,
            signedness: Signedness::Signed,
        };
        let call = Expression::new(
            K::Call {
                function: "__go_main".to_string(),
                arguments: Vec::new(),
            },
            Span::EMPTY,
        );
        let zero = Expression::new(
            K::Literal(Literal::Fixed {
                value: "0".to_string(),
                bits: 32,
                signedness: Signedness::Signed,
            }),
            Span::EMPTY,
        );
        let meta = FunctionMeta {
            linkage: Linkage::External,
            visibility: Visibility::Private,
            ..Default::default()
        };
        self.program.function_meta.insert(name.clone(), meta);
        self.program.functions.push(Function {
            name: name.clone(),
            parameters: Vec::new(),
            return_type: i32_type,
            body: vec![
                Statement::Evaluate { value: call },
                Statement::Return { value: zero },
            ],
            span: Span::EMPTY,
        });
        self.entry = Some(name);
    }
}

fn signature_parameter_type(signature: &FunctionSignature, parameter: &Parameter) -> GoType {
    signature
        .parameters
        .iter()
        .find(|(name, _)| *name == parameter.name)
        .map(|(_, ty)| ty.clone())
        .unwrap_or(GoType::Unknown)
}

fn go_visibility(name: &str) -> Visibility {
    if name.chars().next().is_some_and(|c| c.is_uppercase()) {
        Visibility::Public
    } else {
        Visibility::Private
    }
}
