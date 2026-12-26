//! Renaming a global and the references that reach it.

use crate::names::{each_mut, each_statement, expressions_mut};
use crate::{
    Expression, ExpressionKind, Function, Parameter, Pattern, Place, Program, Projection,
    Statement, TypeDefinition,
};
use std::collections::HashSet;

/// Renames the free references to one global, leaving a local binding of the
/// same name and every reference it shadows alone.
struct GlobalRenamer<'a> {
    from: &'a str,
    to: &'a str,
    /// Whether `from` is bound in each open scope. Any binding hides the global.
    scopes: Vec<bool>,
}

impl<'a> GlobalRenamer<'a> {
    fn new(from: &'a str, to: &'a str) -> Self {
        Self {
            from,
            to,
            scopes: Vec::new(),
        }
    }

    fn shadowed(&self) -> bool {
        self.scopes.iter().any(|&bound| bound)
    }

    fn push(&mut self, binds_from: bool) {
        self.scopes.push(binds_from);
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn scope(&mut self, body: &mut [Statement]) {
        self.push(false);
        self.block(body);
        self.pop();
    }

    fn bind(&mut self, name: &str) {
        if name == self.from
            && let Some(scope) = self.scopes.last_mut()
        {
            *scope = true;
        }
    }

    fn rename_name(&self, name: &mut String) {
        if !self.shadowed() && name == self.from {
            *name = self.to.to_string();
        }
    }

    fn place(&mut self, place: &mut Place) {
        self.rename_name(&mut place.root);
        for step in &mut place.path {
            if let Projection::Index(index) = step {
                self.expression(index);
            }
        }
    }

    fn expression(&mut self, expression: &mut Expression) {
        let from = self.from;
        let to = self.to;
        let shadowed = self.shadowed();
        each_mut(expression, &mut |part| match &mut part.kind {
            ExpressionKind::Name(name)
            | ExpressionKind::Bound { name }
            | ExpressionKind::Assign { name, .. } => {
                if !shadowed && name == from {
                    *name = to.to_string();
                }
            }
            ExpressionKind::Address(place)
            | ExpressionKind::Resize { place, .. }
            | ExpressionKind::Measure { place, .. }
            | ExpressionKind::Count { place, .. }
            | ExpressionKind::Duplicate { place, .. }
            | ExpressionKind::Move { place }
            | ExpressionKind::Borrow { place, .. } => {
                if !shadowed && place.root == from {
                    place.root = to.to_string();
                }
            }
            ExpressionKind::Closure { captures, .. } => {
                for capture in captures {
                    if !shadowed && capture.name == from {
                        capture.name = to.to_string();
                    }
                }
            }
            ExpressionKind::Namespace { body } => self.scope(body),
            _ => {}
        });
    }

    fn parameters(&mut self, parameters: &mut [Parameter]) {
        for parameter in parameters {
            if let Some(default) = &mut parameter.default {
                self.expression(default);
            }
            self.bind(&parameter.name);
        }
    }

    fn function(&mut self, function: &mut Function) {
        self.push(false);
        self.parameters(&mut function.parameters);
        self.block(&mut function.body);
        self.pop();
    }

    fn block(&mut self, body: &mut [Statement]) {
        for statement in body {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::Let { name, value, .. } => {
                self.expression(value);
                self.bind(name);
            }
            Statement::Assign { name, value, .. } => {
                self.rename_name(name);
                self.expression(value);
            }
            Statement::Set { place, value, .. } => {
                self.place(place);
                self.expression(value);
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                self.expression(condition);
                self.scope(then_body);
                self.scope(else_body);
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expression(condition);
                self.scope(body);
            }
            Statement::ForEach {
                name,
                iterable,
                body,
                ..
            } => {
                self.expression(iterable);
                self.push(name == self.from);
                self.block(body);
                self.pop();
            }
            Statement::Match { scrutinee, arms } => {
                self.expression(scrutinee);
                for arm in arms {
                    self.push(false);
                    self.pattern(&arm.pattern);
                    if let Some(guard) = &mut arm.guard {
                        self.expression(guard);
                    }
                    self.block(&mut arm.body);
                    self.pop();
                }
            }
            Statement::Defer { body } => self.scope(body),
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                self.scope(body);
                for handler in handlers {
                    if let Some(matches) = &mut handler.matches {
                        self.expression(matches);
                    }
                    self.push(handler.name.as_deref() == Some(self.from));
                    self.block(&mut handler.body);
                    self.pop();
                }
                self.scope(else_body);
                self.scope(finally_body);
            }
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => {
                self.scope(body);
                for handler in handlers {
                    self.push(handler.name.as_deref() == Some(self.from));
                    self.block(&mut handler.body);
                    self.pop();
                }
                self.scope(finally_body);
            }
            Statement::Select { arms, default_body } => {
                for arm in arms {
                    self.expression(&mut arm.channel);
                    if let Some(send_value) = &mut arm.send_value {
                        self.expression(send_value);
                    }
                    self.push(arm.binding.as_deref() == Some(self.from));
                    self.block(&mut arm.body);
                    self.pop();
                }
                if let Some(default_body) = default_body {
                    self.scope(default_body);
                }
            }
            Statement::Unbind { name } => self.rename_name(name),
            _ => {
                for expression in expressions_mut(statement) {
                    self.expression(expression);
                }
            }
        }
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Binding(name) => self.bind(name),
            Pattern::Variant { bindings, .. } => {
                for (_, binding) in bindings {
                    self.pattern(binding);
                }
            }
            Pattern::Some(inner) => self.pattern(inner),
            Pattern::Tuple(patterns) | Pattern::Or(patterns) => {
                for pattern in patterns {
                    self.pattern(pattern);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } | Pattern::None => {}
        }
    }
}

impl Program {
    /// Gives the global `from` the name `to`, and every free reference to it
    /// the same name. A local binding of `from`, and each reference it hides,
    /// keeps its spelling. The global's metadata key and its entry in
    /// [`Claims::constants`](crate::Claims::constants) move with it.
    pub fn rename_global(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        let mut renamer = GlobalRenamer::new(from, to);
        for function in &mut self.functions {
            renamer.function(function);
        }
        renamer.scope(&mut self.body);
        for global in &mut self.globals {
            renamer.expression(&mut global.value);
        }
        for declaration in &mut self.declarations {
            renamer.push(false);
            renamer.parameters(&mut declaration.parameters);
            renamer.pop();
        }
        for definition in &mut self.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for method in methods {
                    renamer.push(false);
                    renamer.parameters(&mut method.parameters);
                    renamer.pop();
                }
            }
        }
        for global in &mut self.globals {
            if global.name == from {
                global.name = to.to_string();
            }
        }
        if let Some(meta) = self.global_meta.remove(from) {
            self.global_meta.insert(to.to_string(), meta);
        }
        if self.claims.constants.remove(from) {
            self.claims.constants.insert(to.to_string());
        }
    }

    /// Every name the program binds or defines: its functions and their
    /// parameters, its globals, its declarations and their parameters, its
    /// interface methods' parameters, and the variables, patterns, handlers
    /// and select arms of its bodies.
    pub fn bound_names(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        for function in &self.functions {
            names.insert(function.name.clone());
            names.extend(
                function
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.clone()),
            );
            each_statement(&function.body, &mut |statement| {
                collect_bound_names(statement, &mut names);
            });
        }
        each_statement(&self.body, &mut |statement| {
            collect_bound_names(statement, &mut names);
        });
        names.extend(self.globals.iter().map(|global| global.name.clone()));
        for declaration in &self.declarations {
            names.insert(declaration.name.clone());
            names.extend(
                declaration
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.clone()),
            );
        }
        for definition in &self.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for method in methods {
                    names.extend(
                        method
                            .parameters
                            .iter()
                            .map(|parameter| parameter.name.clone()),
                    );
                }
            }
        }
        names
    }
}

fn collect_bound_names(statement: &Statement, names: &mut HashSet<String>) {
    match statement {
        Statement::Let { name, .. }
        | Statement::Assign { name, .. }
        | Statement::Unbind { name } => {
            names.insert(name.clone());
        }
        Statement::ForEach { name, .. } => {
            names.insert(name.clone());
        }
        Statement::Match { arms, .. } => {
            for arm in arms {
                collect_pattern_names(&arm.pattern, names);
            }
        }
        Statement::Try { handlers, .. } => {
            for handler in handlers {
                if let Some(name) = &handler.name {
                    names.insert(name.clone());
                }
            }
        }
        Statement::TypedTry { handlers, .. } => {
            for handler in handlers {
                if let Some(name) = &handler.name {
                    names.insert(name.clone());
                }
            }
        }
        Statement::Select { arms, .. } => {
            for arm in arms {
                if let Some(binding) = &arm.binding {
                    names.insert(binding.clone());
                }
            }
        }
        _ => {}
    }
}

fn collect_pattern_names(pattern: &Pattern, names: &mut HashSet<String>) {
    match pattern {
        Pattern::Binding(name) => {
            names.insert(name.clone());
        }
        Pattern::Variant { bindings, .. } => {
            for (_, binding) in bindings {
                collect_pattern_names(binding, names);
            }
        }
        Pattern::Some(inner) => collect_pattern_names(inner, names),
        Pattern::Tuple(patterns) | Pattern::Or(patterns) => {
            for pattern in patterns {
                collect_pattern_names(pattern, names);
            }
        }
        Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } | Pattern::None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Global, Literal, Signedness, ValueType};
    use uast_core::Span;

    const I32: ValueType = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };

    fn name(text: &str) -> Expression {
        Expression::new(ExpressionKind::Name(text.into()), Span::EMPTY)
    }

    #[test]
    fn rename_global_leaves_shadowing_bindings_alone() {
        let mut program = Program {
            globals: vec![Global {
                name: "counter".into(),
                value_type: I32,
                value: Expression::new(
                    ExpressionKind::Literal(Literal::Fixed {
                        value: "0".into(),
                        bits: 32,
                        signedness: Signedness::Signed,
                    }),
                    Span::EMPTY,
                ),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![Function {
                name: "bump".into(),
                parameters: vec![Parameter::new("counter", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![
                    Statement::Let {
                        name: "counter".into(),
                        value_type: Some(I32),
                        value: name("counter"),
                        span: Span::EMPTY,
                    },
                    Statement::Return {
                        value: name("counter"),
                    },
                ],
                span: Span::EMPTY,
            }],
            body: vec![Statement::Assign {
                name: "counter".into(),
                value: name("counter"),
                span: Span::EMPTY,
            }],
            ..Program::default()
        };

        program.rename_global("counter", "counter__1");

        assert_eq!(program.globals[0].name, "counter__1");
        let Statement::Let { value, .. } = &program.functions[0].body[0] else {
            panic!("expected let");
        };
        assert!(matches!(&value.kind, ExpressionKind::Name(name) if name == "counter"));
        let Statement::Return { value } = &program.functions[0].body[1] else {
            panic!("expected return");
        };
        assert!(matches!(&value.kind, ExpressionKind::Name(name) if name == "counter"));
        let Statement::Assign { name, value, .. } = &program.body[0] else {
            panic!("expected assign");
        };
        assert_eq!(name, "counter__1");
        assert!(matches!(&value.kind, ExpressionKind::Name(name) if name == "counter__1"));
    }
}
