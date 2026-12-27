use super::*;
use swc_ecma_ast::{Decl, ModuleDecl, ModuleItem, TsFnParam, TsTypeElement};
use uast_semantic::{Hold, InterfaceMethod, TypeDefinition, TypeId};

impl Context<'_> {
    /// Collects imports, interfaces, type aliases and function signatures so
    /// any declaration may refer to any other.
    pub(super) fn collect_module(&mut self, module: &swc_ecma_ast::Module) -> R<()> {
        for item in &module.body {
            if let ModuleItem::ModuleDecl(ModuleDecl::Import(import)) = item {
                for specifier in &import.specifiers {
                    if let swc_ecma_ast::ImportSpecifier::Named(named) = specifier {
                        if named.is_type_only {
                            continue;
                        }
                        let local = named.local.sym.to_string();
                        let imported = match &named.imported {
                            Some(swc_ecma_ast::ModuleExportName::Ident(ident)) => {
                                ident.sym.to_string()
                            }
                            Some(swc_ecma_ast::ModuleExportName::Str(text)) => {
                                text.value.to_string_lossy().into_owned()
                            }
                            None => local.clone(),
                        };
                        self.imports.insert(local, imported);
                    }
                }
            }
        }
        for item in &module.body {
            let declaration = match item {
                ModuleItem::Stmt(swc_ecma_ast::Stmt::Decl(declaration)) => Some(declaration),
                ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&export.decl),
                _ => None,
            };
            if let Some(Decl::TsInterface(interface)) = declaration {
                self.collect_interface(interface)?;
            }
        }
        for item in &module.body {
            let declaration = match item {
                ModuleItem::Stmt(swc_ecma_ast::Stmt::Decl(declaration)) => Some(declaration),
                ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&export.decl),
                _ => None,
            };
            if let Some(Decl::TsTypeAlias(alias)) = declaration {
                self.collect_alias(alias)?;
            }
        }
        for item in &module.body {
            let declaration = match item {
                ModuleItem::Stmt(swc_ecma_ast::Stmt::Decl(declaration)) => Some(declaration),
                ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&export.decl),
                _ => None,
            };
            if let Some(Decl::Fn(function)) = declaration {
                self.collect_function(function)?;
            }
        }
        Ok(())
    }

    fn collect_interface(&mut self, interface: &swc_ecma_ast::TsInterfaceDecl) -> R<()> {
        let name = interface.id.sym.to_string();
        if !interface.extends.is_empty() {
            return Err(self.unsupported(
                interface.span,
                "interface extends",
                "interface inheritance is not statically lowered",
            ));
        }
        let interface_id = TypeId(self.types.len() as u32);
        let access_id = TypeId(self.types.len() as u32 + 1);
        let mut methods = Vec::new();
        for element in &interface.body.body {
            let TsTypeElement::TsMethodSignature(method) = element else {
                continue;
            };
            let method_name = match &*method.key {
                swc_ecma_ast::Expr::Ident(ident) => ident.sym.to_string(),
                swc_ecma_ast::Expr::Lit(swc_ecma_ast::Lit::Str(text)) => {
                    text.value.to_string_lossy().into_owned()
                }
                _ => {
                    return Err(self.unsupported(
                        method.span,
                        "computed method",
                        "computed interface method name is not lowered",
                    ));
                }
            };
            let mut parameters = vec![Parameter::new(
                "self",
                ValueType::Reference(access_id),
                Span::EMPTY,
            )];
            for parameter in &method.params {
                let TsFnParam::Ident(identifier) = parameter else {
                    return Err(self.unsupported(
                        method.span,
                        "parameter",
                        "destructured interface parameter is not lowered",
                    ));
                };
                let annotation = identifier.type_ann.as_ref().ok_or_else(|| {
                    self.unsupported(
                        method.span,
                        "unannotated parameter",
                        "interface parameter has no annotation",
                    )
                })?;
                let ty = self.resolve_type(&annotation.type_ann)?;
                parameters.push(Parameter::new(identifier.id.sym.as_ref(), ty, Span::EMPTY));
            }
            let return_type = match &method.type_ann {
                Some(annotation) => self.resolve_type(&annotation.type_ann)?,
                None => ValueType::Unit,
            };
            methods.push(InterfaceMethod {
                name: method_name.clone(),
                function: format!("{name}__{method_name}__call"),
                parameters,
                return_type,
            });
        }
        self.types.push(TypeDefinition::Interface {
            name: name.clone(),
            methods,
            span: Span::EMPTY,
        });
        self.types.push(TypeDefinition::Access {
            target: ValueType::Aggregate(interface_id),
            hold: Hold::Borrowed { mutable: false },
            nullable: false,
        });
        self.aliases.insert(name, ValueType::Reference(access_id));
        Ok(())
    }
}
