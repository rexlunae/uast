use super::*;
use uast_core::Span;
use uast_semantic::{FunctionMeta, TypeParameter, Variance};

impl Context<'_> {
    /// Lowers a function declaration's body into a program function and its
    /// metadata.
    pub(super) fn lower_function(&mut self, declaration: &swc_ecma_ast::FnDecl) -> R<()> {
        let raw = declaration.ident.sym.to_string();
        let name = self.renames.get(&raw).cloned().unwrap_or(raw);
        let type_params: Vec<String> = declaration
            .function
            .type_params
            .as_ref()
            .map(|params| {
                params
                    .params
                    .iter()
                    .map(|param| param.name.sym.to_string())
                    .collect()
            })
            .unwrap_or_default();
        let (param_types, return_type, throws) = self
            .signatures
            .get(&name)
            .cloned()
            .unwrap_or_else(|| (Vec::new(), ValueType::Unit, None));
        self.type_params = type_params.clone();
        let mut parameters = Vec::new();
        for (index, param) in declaration.function.params.iter().enumerate() {
            let swc_ecma_ast::Pat::Ident(identifier) = &param.pat else {
                return Err(self.unsupported(
                    param.span,
                    "parameter",
                    "destructured parameter is not statically lowered",
                ));
            };
            let ty = param_types
                .get(index)
                .copied()
                .unwrap_or(ValueType::Dynamic);
            parameters.push(Parameter::new(identifier.id.sym.as_ref(), ty, Span::EMPTY));
        }
        self.current_return = return_type;
        self.current_throws = throws;
        self.push_scope();
        for parameter in &parameters {
            self.declare(&parameter.name, parameter.value_type);
        }
        let mut body = Vec::new();
        if let Some(function_body) = &declaration.function.body {
            self.lower_statements(&function_body.stmts, &mut body)?;
        }
        self.pop_scope();
        self.current_throws = None;
        self.type_params.clear();
        self.functions.push(Function {
            name: name.clone(),
            parameters,
            return_type,
            body,
            span: Span::EMPTY,
        });
        if !type_params.is_empty() || declaration.function.is_async || throws.is_some() {
            let effects = uast_semantic::FunctionEffects {
                is_async: declaration.function.is_async,
                throws,
                ..uast_semantic::FunctionEffects::default()
            };
            let meta = FunctionMeta {
                type_parameters: type_params
                    .into_iter()
                    .map(|param| TypeParameter {
                        name: param,
                        bounds: Vec::new(),
                        variance: Variance::Invariant,
                    })
                    .collect(),
                effects,
                ..FunctionMeta::default()
            };
            self.function_metas.insert(name, meta);
        }
        Ok(())
    }
}
