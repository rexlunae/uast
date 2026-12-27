use super::*;
use std::collections::HashMap;
use uast_semantic::{ExpressionKind, Function, Handler, Literal, MatchArm, Program, Statement};

/// Lowers one module's items and functions.
pub(super) struct Lowering {
    pub(super) functions: Vec<Function>,
    counter: usize,
    /// The `this` binding of the function being lowered, innermost last; an
    /// arrow function leaves it as it is and a method binds a parameter.
    pub(super) this_stack: Vec<Option<String>>,
    /// Prototype methods assigned to a constructor function, by the
    /// constructor's name, already lowered as program functions.
    pub(super) prototypes: HashMap<String, Vec<(String, String)>>,
}

impl Lowering {
    pub(super) fn new() -> Self {
        Self {
            functions: Vec::new(),
            counter: 0,
            this_stack: vec![],
            prototypes: HashMap::new(),
        }
    }

    pub(super) fn fresh(&mut self, base: &str) -> String {
        let clean: String = base
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let id = self.counter;
        self.counter += 1;
        format!("__js_{id}_{clean}")
    }

    pub(super) fn module(mut self, module: &swc_ecma_ast::Module) -> R<Program> {
        self.scan_prototypes(module)?;
        let mut body = Vec::new();
        for item in &module.body {
            if let swc_ecma_ast::ModuleItem::ModuleDecl(declaration) = item {
                self.lower_module_decl(declaration, &mut body)?;
            }
        }
        let statements: Vec<swc_ecma_ast::Stmt> = module
            .body
            .iter()
            .filter_map(|item| match item {
                swc_ecma_ast::ModuleItem::Stmt(stmt) => Some(stmt.clone()),
                _ => None,
            })
            .collect();
        let lowered = self.lower_block(&statements, true)?;
        body.extend(lowered);
        Ok(Program {
            functions: self.functions,
            body,
            ..Program::default()
        })
    }

    /// Finds `Ctor.prototype.method = function (...) { ... }` assignments
    /// at the top level so the constructor becomes a class with those
    /// methods.
    fn scan_prototypes(&mut self, module: &swc_ecma_ast::Module) -> R<()> {
        for item in &module.body {
            let swc_ecma_ast::ModuleItem::Stmt(swc_ecma_ast::Stmt::Expr(statement)) = item else {
                continue;
            };
            let swc_ecma_ast::Expr::Assign(assignment) = &*statement.expr else {
                continue;
            };
            if assignment.op != swc_ecma_ast::AssignOp::Assign {
                continue;
            }
            let swc_ecma_ast::AssignTarget::Simple(swc_ecma_ast::SimpleAssignTarget::Member(
                member,
            )) = &assignment.left
            else {
                continue;
            };
            let swc_ecma_ast::MemberProp::Ident(method) = &member.prop else {
                continue;
            };
            let swc_ecma_ast::Expr::Member(prototype) = &*member.obj else {
                continue;
            };
            let swc_ecma_ast::MemberProp::Ident(prototype_name) = &prototype.prop else {
                continue;
            };
            if prototype_name.sym.as_ref() != "prototype" {
                continue;
            }
            let swc_ecma_ast::Expr::Ident(constructor) = &*prototype.obj else {
                continue;
            };
            if let Some(function) = classes::method_function(&assignment.right) {
                let program_fn = self.method_function(method.sym.as_ref(), &function)?;
                self.prototypes
                    .entry(constructor.sym.to_string())
                    .or_default()
                    .push((method.sym.to_string(), program_fn));
            }
        }
        Ok(())
    }

    fn lower_module_decl(
        &mut self,
        declaration: &swc_ecma_ast::ModuleDecl,
        out: &mut Vec<Statement>,
    ) -> R<()> {
        use swc_ecma_ast::ModuleDecl;
        match declaration {
            ModuleDecl::Import(import) => {
                if import.type_only {
                    return Ok(());
                }
                let source = import.src.value.to_string_lossy().into_owned();
                let temp = self.fresh("import");
                out.push(Statement::Let {
                    name: temp.clone(),
                    value_type: None,
                    value: expr(ExpressionKind::Import { module: source }),
                    span: Span::EMPTY,
                });
                for specifier in &import.specifiers {
                    use swc_ecma_ast::ImportSpecifier;
                    match specifier {
                        ImportSpecifier::Named(named) => {
                            if named.is_type_only {
                                continue;
                            }
                            let local = named.local.sym.to_string();
                            let imported = named
                                .imported
                                .as_ref()
                                .map(module_export_name)
                                .unwrap_or_else(|| local.clone());
                            out.push(Statement::Let {
                                name: local,
                                value_type: None,
                                value: field(name(&temp), &imported),
                                span: Span::EMPTY,
                            });
                        }
                        ImportSpecifier::Default(default) => {
                            out.push(Statement::Let {
                                name: default.local.sym.to_string(),
                                value_type: None,
                                value: field(name(&temp), "default"),
                                span: Span::EMPTY,
                            });
                        }
                        ImportSpecifier::Namespace(namespace) => {
                            out.push(Statement::Let {
                                name: namespace.local.sym.to_string(),
                                value_type: None,
                                value: name(&temp),
                                span: Span::EMPTY,
                            });
                        }
                    }
                }
            }
            ModuleDecl::ExportDecl(export) => {
                let statements = self.lower_decl(&export.decl)?;
                out.extend(statements);
            }
            ModuleDecl::ExportDefaultExpr(export) => {
                out.push(Statement::Let {
                    name: "default".into(),
                    value_type: None,
                    value: self.expression(&export.expr)?,
                    span: Span::EMPTY,
                });
            }
            ModuleDecl::ExportDefaultDecl(export) => {
                use swc_ecma_ast::DefaultDecl;
                match &export.decl {
                    DefaultDecl::Fn(function) => {
                        let local = function
                            .ident
                            .as_ref()
                            .map(|ident| ident.sym.to_string())
                            .unwrap_or_else(|| self.fresh("default_fn"));
                        let lowered = self.function_lower(&local, &function.function)?;
                        out.push(Statement::Let {
                            name: "default".into(),
                            value_type: None,
                            value: expr(ExpressionKind::Function { name: lowered }),
                            span: Span::EMPTY,
                        });
                    }
                    DefaultDecl::Class(class) => {
                        let local = class
                            .ident
                            .as_ref()
                            .map(|ident| ident.sym.to_string())
                            .unwrap_or_else(|| self.fresh("default_class"));
                        let value = self.lower_class(&class.class, &local)?;
                        out.push(Statement::Let {
                            name: "default".into(),
                            value_type: None,
                            value,
                            span: Span::EMPTY,
                        });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn lower_decl(&mut self, declaration: &swc_ecma_ast::Decl) -> R<Vec<Statement>> {
        use swc_ecma_ast::Decl;
        match declaration {
            Decl::Fn(function) => {
                let local = function.ident.sym.to_string();
                let value = self.function_binding(&local, &function.function)?;
                Ok(vec![Statement::Let {
                    name: local,
                    value_type: None,
                    value,
                    span: Span::EMPTY,
                }])
            }
            Decl::Class(class) => {
                let local = class.ident.sym.to_string();
                let value = self.lower_class(&class.class, &local)?;
                Ok(vec![Statement::Let {
                    name: local,
                    value_type: None,
                    value,
                    span: Span::EMPTY,
                }])
            }
            Decl::Var(variable) => self.lower_var(variable),
            _ => Ok(vec![]),
        }
    }

    fn lower_var(&mut self, variable: &swc_ecma_ast::VarDecl) -> R<Vec<Statement>> {
        let mut out = Vec::new();
        for declarator in &variable.decls {
            let swc_ecma_ast::Pat::Ident(identifier) = &declarator.name else {
                return Err(JavaScriptLowerError::unsupported(
                    "destructuring",
                    "destructuring declarations are not lowered yet",
                ));
            };
            let value = match &declarator.init {
                Some(init) => self.expression(init)?,
                None => unit(),
            };
            out.push(Statement::Let {
                name: identifier.id.sym.to_string(),
                value_type: None,
                value,
                span: Span::EMPTY,
            });
        }
        Ok(out)
    }

    /// Lowers a block's statements, emitting bindings for function and class
    /// declarations before the statements that run (JavaScript hoists them).
    pub(super) fn lower_block(
        &mut self,
        statements: &[swc_ecma_ast::Stmt],
        _module_level: bool,
    ) -> R<Vec<Statement>> {
        let mut out = Vec::new();
        for statement in statements {
            match statement {
                swc_ecma_ast::Stmt::Decl(swc_ecma_ast::Decl::Fn(function)) => {
                    let local = function.ident.sym.to_string();
                    let value = self.function_binding(&local, &function.function)?;
                    out.push(Statement::Let {
                        name: local,
                        value_type: None,
                        value,
                        span: Span::EMPTY,
                    });
                }
                swc_ecma_ast::Stmt::Decl(swc_ecma_ast::Decl::Class(class)) => {
                    let local = class.ident.sym.to_string();
                    let value = self.lower_class(&class.class, &local)?;
                    out.push(Statement::Let {
                        name: local,
                        value_type: None,
                        value,
                        span: Span::EMPTY,
                    });
                }
                _ => {}
            }
        }
        for statement in statements {
            match statement {
                swc_ecma_ast::Stmt::Decl(swc_ecma_ast::Decl::Fn(_))
                | swc_ecma_ast::Stmt::Decl(swc_ecma_ast::Decl::Class(_)) => {}
                swc_ecma_ast::Stmt::Expr(expr_stmt)
                    if self.is_prototype_assignment(&expr_stmt.expr) => {}
                _ => self.statement(statement, &mut out)?,
            }
        }
        Ok(out)
    }

    fn is_prototype_assignment(&self, expression: &swc_ecma_ast::Expr) -> bool {
        let swc_ecma_ast::Expr::Assign(assignment) = expression else {
            return false;
        };
        let swc_ecma_ast::AssignTarget::Simple(swc_ecma_ast::SimpleAssignTarget::Member(member)) =
            &assignment.left
        else {
            return false;
        };
        let swc_ecma_ast::Expr::Member(prototype) = &*member.obj else {
            return false;
        };
        let swc_ecma_ast::MemberProp::Ident(name) = &prototype.prop else {
            return false;
        };
        if name.sym.as_ref() != "prototype" {
            return false;
        }
        let swc_ecma_ast::Expr::Ident(constructor) = &*prototype.obj else {
            return false;
        };
        self.prototypes.contains_key(constructor.sym.as_ref())
    }

    fn statement(&mut self, statement: &swc_ecma_ast::Stmt, out: &mut Vec<Statement>) -> R<()> {
        use swc_ecma_ast::Stmt;
        match statement {
            Stmt::Empty(_) => {}
            Stmt::Block(block) => {
                let lowered = self.lower_block(&block.stmts, false)?;
                out.extend(lowered);
            }
            Stmt::Decl(declaration) => {
                out.extend(self.lower_decl(declaration)?);
            }
            Stmt::Expr(statement) => self.expression_statement(&statement.expr, out)?,
            Stmt::Return(ret) => {
                let value = match &ret.arg {
                    Some(arg) => self.expression(arg)?,
                    None => unit(),
                };
                out.push(Statement::Return { value });
            }
            Stmt::If(branch) => out.push(self.lower_if(branch)?),
            Stmt::While(loop_stmt) => {
                let condition = self.expression(&loop_stmt.test)?;
                let body = self.statement_body(&loop_stmt.body)?;
                out.push(Statement::While {
                    condition,
                    body,
                    label: None,
                });
            }
            Stmt::DoWhile(loop_stmt) => {
                let condition = self.expression(&loop_stmt.test)?;
                let mut body = self.statement_body(&loop_stmt.body)?;
                body.push(Statement::Evaluate { value: condition });
                out.push(Statement::While {
                    condition: boolean(true),
                    body,
                    label: None,
                });
            }
            Stmt::For(loop_stmt) => {
                if let Some(init) = &loop_stmt.init {
                    match init {
                        swc_ecma_ast::VarDeclOrExpr::VarDecl(variable) => {
                            out.extend(self.lower_var(variable)?);
                        }
                        swc_ecma_ast::VarDeclOrExpr::Expr(expression) => {
                            self.expression_statement(expression, out)?;
                        }
                    }
                }
                let condition = match &loop_stmt.test {
                    Some(test) => self.expression(test)?,
                    None => boolean(true),
                };
                let mut body = self.statement_body(&loop_stmt.body)?;
                if let Some(update) = &loop_stmt.update {
                    self.expression_statement(update, &mut body)?;
                }
                out.push(Statement::While {
                    condition,
                    body,
                    label: None,
                });
            }
            Stmt::ForOf(loop_stmt) => {
                let variable = for_head_name(&loop_stmt.left)?;
                let iterable = self.expression(&loop_stmt.right)?;
                let body = self.statement_body(&loop_stmt.body)?;
                out.push(Statement::ForEach {
                    name: variable,
                    iterable,
                    body,
                    label: None,
                });
            }
            Stmt::ForIn(loop_stmt) => {
                let variable = for_head_name(&loop_stmt.left)?;
                let iterable = self.expression(&loop_stmt.right)?;
                let body = self.statement_body(&loop_stmt.body)?;
                out.push(Statement::ForEach {
                    name: variable,
                    iterable,
                    body,
                    label: None,
                });
            }
            Stmt::Switch(switch) => out.push(self.lower_switch(switch)?),
            Stmt::Try(try_stmt) => {
                let body = self.lower_block(&try_stmt.block.stmts, false)?;
                let mut handlers = Vec::new();
                if let Some(handler) = &try_stmt.handler {
                    let name = match &handler.param {
                        Some(swc_ecma_ast::Pat::Ident(identifier)) => {
                            Some(identifier.id.sym.to_string())
                        }
                        _ => None,
                    };
                    handlers.push(Handler {
                        matches: None,
                        name,
                        body: self.lower_block(&handler.body.stmts, false)?,
                    });
                }
                let finally_body = match &try_stmt.finalizer {
                    Some(finalizer) => self.lower_block(&finalizer.stmts, false)?,
                    None => vec![],
                };
                out.push(Statement::Try {
                    body,
                    handlers,
                    else_body: vec![],
                    finally_body,
                });
            }
            Stmt::Throw(throw_stmt) => {
                out.push(Statement::Raise {
                    value: Some(self.expression(&throw_stmt.arg)?),
                });
            }
            Stmt::Break(_) => out.push(Statement::Break { label: None }),
            Stmt::Continue(_) => out.push(Statement::Continue { label: None }),
            Stmt::Labeled(labeled) => self.statement(&labeled.body, out)?,
            _ => {
                return Err(JavaScriptLowerError::unsupported(
                    "statement",
                    format!("statement is not lowered: {statement:?}"),
                ));
            }
        }
        Ok(())
    }

    fn lower_if(&mut self, branch: &swc_ecma_ast::IfStmt) -> R<Statement> {
        let condition = self.expression(&branch.test)?;
        let then_body = self.statement_body(&branch.cons)?;
        let else_body = match &branch.alt {
            Some(alternative) => self.statement_body(alternative)?,
            None => vec![],
        };
        Ok(Statement::If {
            condition,
            then_body,
            else_body,
        })
    }

    fn statement_body(&mut self, statement: &swc_ecma_ast::Stmt) -> R<Vec<Statement>> {
        match statement {
            swc_ecma_ast::Stmt::Block(block) => self.lower_block(&block.stmts, false),
            other => {
                let mut out = Vec::new();
                self.statement(other, &mut out)?;
                Ok(out)
            }
        }
    }

    fn lower_switch(&mut self, switch: &swc_ecma_ast::SwitchStmt) -> R<Statement> {
        let scrutinee = self.expression(&switch.discriminant)?;
        let mut arms = Vec::new();
        for case in &switch.cases {
            let pattern = match &case.test {
                Some(test) => match &**test {
                    swc_ecma_ast::Expr::Lit(swc_ecma_ast::Lit::Str(text)) => {
                        uast_semantic::Pattern::Literal(Literal::String(
                            text.value.to_string_lossy().into_owned(),
                        ))
                    }
                    swc_ecma_ast::Expr::Lit(swc_ecma_ast::Lit::Num(number)) => {
                        uast_semantic::Pattern::Literal(Literal::Float(format!(
                            "{:?}",
                            number.value
                        )))
                    }
                    swc_ecma_ast::Expr::Lit(swc_ecma_ast::Lit::Bool(boolean)) => {
                        uast_semantic::Pattern::Literal(Literal::Boolean(boolean.value))
                    }
                    _ => uast_semantic::Pattern::Wildcard,
                },
                None => uast_semantic::Pattern::Wildcard,
            };
            let mut body = Vec::new();
            let statements: Vec<swc_ecma_ast::Stmt> = case
                .cons
                .iter()
                .filter(|statement| !matches!(statement, swc_ecma_ast::Stmt::Break(_)))
                .cloned()
                .collect();
            body.extend(self.lower_block(&statements, false)?);
            arms.push(MatchArm {
                pattern,
                guard: None,
                body,
            });
        }
        Ok(Statement::Match { scrutinee, arms })
    }

    /// Lowers an expression statement, turning assignments to variables,
    /// properties and updates into the statements that carry them out.
    fn expression_statement(
        &mut self,
        expression: &swc_ecma_ast::Expr,
        out: &mut Vec<Statement>,
    ) -> R<()> {
        use swc_ecma_ast::Expr;
        match expression {
            Expr::Assign(assignment) => {
                if assignment.op == swc_ecma_ast::AssignOp::Assign {
                    match &assignment.left {
                        swc_ecma_ast::AssignTarget::Simple(
                            swc_ecma_ast::SimpleAssignTarget::Ident(identifier),
                        ) => {
                            let value = self.expression(&assignment.right)?;
                            out.push(Statement::Assign {
                                name: identifier.id.sym.to_string(),
                                value,
                                span: Span::EMPTY,
                            });
                            return Ok(());
                        }
                        _ => {
                            let set = self.assignment_value(assignment)?;
                            out.push(Statement::Evaluate { value: set });
                            return Ok(());
                        }
                    }
                }
                let value = self.expression(expression)?;
                out.push(Statement::Evaluate { value });
            }
            Expr::Update(update) => {
                let value = self.update_value(update)?;
                out.push(Statement::Evaluate { value });
            }
            _ => out.push(Statement::Evaluate {
                value: self.expression(expression)?,
            }),
        }
        Ok(())
    }
}

fn for_head_name(head: &swc_ecma_ast::ForHead) -> R<String> {
    match head {
        swc_ecma_ast::ForHead::VarDecl(variable) => {
            if let Some(declarator) = variable.decls.first()
                && let swc_ecma_ast::Pat::Ident(identifier) = &declarator.name
            {
                return Ok(identifier.id.sym.to_string());
            }
        }
        swc_ecma_ast::ForHead::Pat(pat) => {
            if let swc_ecma_ast::Pat::Ident(identifier) = &**pat {
                return Ok(identifier.id.sym.to_string());
            }
        }
        swc_ecma_ast::ForHead::UsingDecl(_) => {}
    }
    Err(JavaScriptLowerError::unsupported(
        "for head",
        "for-in/for-of with a destructuring target is not lowered",
    ))
}

fn module_export_name(name: &swc_ecma_ast::ModuleExportName) -> String {
    match name {
        swc_ecma_ast::ModuleExportName::Ident(ident) => ident.sym.to_string(),
        swc_ecma_ast::ModuleExportName::Str(text) => text.value.to_string_lossy().into_owned(),
    }
}
