//! Renaming a global and the references that reach it.

use crate::global_renamer_mode::GlobalRenamerMode;
use crate::names::{each_mut, each_statement, expressions_mut};
use crate::{
    Declaration, Expression, ExpressionKind, Function, Global, Literal, Parameter, Pattern, Place,
    Program, Projection, Statement, TypeDefinition, ValueType,
};
use std::collections::{HashMap, HashSet};

/// Renames the free references to one global, leaving a local binding of the
/// same name and every reference it shadows alone.
struct GlobalRenamer<'a> {
    mode: GlobalRenamerMode,
    from: &'a str,
    to: &'a str,
    /// Closure target functions whose capture of `from` binds a local that
    /// shadows the global, so the target body's references stay `from`.
    capture_locals: &'a HashSet<String>,
    /// In [`GlobalRenamerMode::Probe`], the leading capture parameters already
    /// planned for closure target functions.
    leading_captures: Option<&'a HashMap<String, Vec<Parameter>>>,
    /// In [`GlobalRenamerMode::Probe`], the parameter count of each defined
    /// function including its leading capture parameters.
    function_param_counts: Option<&'a HashMap<String, usize>>,
    /// The program's type definitions, for reading a closure's callable type.
    types: &'a [TypeDefinition],
    /// Whether `from` is bound in each open scope. Any binding hides the global.
    scopes: Vec<bool>,
    /// The type of each name bound in each open scope, when known.
    type_scopes: Vec<HashMap<String, Option<ValueType>>>,
    /// In [`GlobalRenamerMode::Collect`], closure target functions reached by
    /// a shadowing capture of `from`.
    collected: HashSet<String>,
    /// In [`GlobalRenamerMode::Probe`], candidate leading capture parameters
    /// for lexical closure targets that need them.
    proposed: HashMap<String, Vec<Parameter>>,
    /// In [`GlobalRenamerMode::Probe`], closure targets proposed with conflicting
    /// capture shapes.
    conflicts: HashSet<String>,
}

impl<'a> GlobalRenamer<'a> {
    fn new(from: &'a str, to: &'a str, capture_locals: &'a HashSet<String>) -> Self {
        Self {
            mode: GlobalRenamerMode::Rename,
            from,
            to,
            capture_locals,
            leading_captures: None,
            function_param_counts: None,
            types: &[],
            scopes: Vec::new(),
            type_scopes: Vec::new(),
            collected: HashSet::new(),
            proposed: HashMap::new(),
            conflicts: HashSet::new(),
        }
    }

    fn collect(from: &'a str, capture_locals: &'a HashSet<String>) -> Self {
        Self {
            mode: GlobalRenamerMode::Collect,
            from,
            to: from,
            capture_locals,
            leading_captures: None,
            function_param_counts: None,
            types: &[],
            scopes: Vec::new(),
            type_scopes: Vec::new(),
            collected: HashSet::new(),
            proposed: HashMap::new(),
            conflicts: HashSet::new(),
        }
    }

    fn probe(
        from: &'a str,
        capture_locals: &'a HashSet<String>,
        leading_captures: &'a HashMap<String, Vec<Parameter>>,
        function_param_counts: &'a HashMap<String, usize>,
        types: &'a [TypeDefinition],
    ) -> Self {
        Self {
            mode: GlobalRenamerMode::Probe,
            from,
            to: from,
            capture_locals,
            leading_captures: Some(leading_captures),
            function_param_counts: Some(function_param_counts),
            types,
            scopes: Vec::new(),
            type_scopes: Vec::new(),
            collected: HashSet::new(),
            proposed: HashMap::new(),
            conflicts: HashSet::new(),
        }
    }

    fn collected(self) -> HashSet<String> {
        self.collected
    }

    fn probe_results(self) -> (HashMap<String, Vec<Parameter>>, HashSet<String>) {
        (self.proposed, self.conflicts)
    }

    fn shadowed(&self) -> bool {
        self.scopes.iter().any(|&bound| bound)
    }

    fn push(&mut self, binds_from: bool) {
        self.scopes.push(binds_from);
        self.type_scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
        self.type_scopes.pop();
    }

    fn scope(&mut self, body: &mut [Statement]) {
        self.push(false);
        self.block(body);
        self.pop();
    }

    fn bind(&mut self, name: &str, ty: Option<ValueType>) {
        if name == self.from
            && let Some(scope) = self.scopes.last_mut()
        {
            *scope = true;
        }
        if let Some(scope) = self.type_scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    fn lookup_type(&self, name: &str) -> Option<ValueType> {
        for scope in self.type_scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return *ty;
            }
        }
        None
    }

    fn expression_type(&self, expression: &Expression) -> Option<ValueType> {
        match &expression.kind {
            ExpressionKind::Literal(literal) => Some(match literal {
                Literal::Integer(_) => ValueType::Integer,
                Literal::Float(_) => ValueType::Float,
                Literal::Boolean(_) => ValueType::Boolean,
                Literal::String(_) => ValueType::String,
                Literal::Bytes(_) => ValueType::Bytes,
                Literal::Unit => ValueType::Unit,
                Literal::Fixed {
                    bits, signedness, ..
                } => ValueType::Fixed {
                    bits: *bits,
                    signedness: *signedness,
                },
                Literal::Char(_) => ValueType::Char,
                Literal::Decimal {
                    precision, scale, ..
                } => ValueType::Decimal {
                    precision: *precision,
                    scale: *scale,
                },
            }),
            ExpressionKind::Name(name) => self.lookup_type(name),
            ExpressionKind::Convert { to, .. } => Some(*to),
            ExpressionKind::Unary { operand, .. } => self.expression_type(operand),
            ExpressionKind::Binary { left, right, .. } => {
                let left = self.expression_type(left)?;
                let right = self.expression_type(right)?;
                (left == right).then_some(left)
            }
            ExpressionKind::Conditional {
                then_value,
                else_value,
                ..
            } => {
                let then_type = self.expression_type(then_value)?;
                let else_type = self.expression_type(else_value)?;
                (then_type == else_type).then_some(then_type)
            }
            _ => None,
        }
    }

    fn same_capture_params(existing: &[Parameter], proposed: &[Parameter]) -> bool {
        existing.len() == proposed.len()
            && existing.iter().zip(proposed).all(|(existing, proposed)| {
                existing.name == proposed.name && existing.value_type == proposed.value_type
            })
    }

    fn closure_param_count(&self, value_type: ValueType) -> Option<usize> {
        match value_type {
            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                match self.types.get(id.0 as usize) {
                    Some(TypeDefinition::Function { parameters, .. }) => Some(parameters.len()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn propose_captures(
        &mut self,
        function: &str,
        value_type: ValueType,
        captures: &[crate::Capture],
        span: uast_core::Span,
    ) {
        let Some(fn_params) = self.closure_param_count(value_type) else {
            return;
        };
        let effective_len = self
            .function_param_counts
            .and_then(|counts| counts.get(function))
            .copied();
        if effective_len != Some(fn_params) {
            return;
        }
        let Some(params) = captures
            .iter()
            .map(|capture| {
                self.lookup_type(&capture.name)
                    .map(|ty| Parameter::new(capture.name.clone(), ty, span))
            })
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        match self.proposed.get(function) {
            None => {
                self.proposed.insert(function.to_string(), params);
            }
            Some(existing) if Self::same_capture_params(existing, &params) => {}
            Some(_) => {
                self.conflicts.insert(function.to_string());
            }
        }
    }

    fn rename_name(&self, name: &mut String) {
        if self.mode == GlobalRenamerMode::Rename && !self.shadowed() && name == self.from {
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
        let mode = self.mode;
        let from = self.from;
        let to = self.to;
        let shadowed = self.shadowed();
        each_mut(expression, &mut |part| {
            let span = part.span;
            match &mut part.kind {
                ExpressionKind::Name(name)
                | ExpressionKind::Bound { name }
                | ExpressionKind::Assign { name, .. } => {
                    if mode == GlobalRenamerMode::Rename && !shadowed && name == from {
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
                    if mode == GlobalRenamerMode::Rename && !shadowed && place.root == from {
                        place.root = to.to_string();
                    }
                }
                ExpressionKind::Closure {
                    function,
                    value_type,
                    captures,
                } => match mode {
                    GlobalRenamerMode::Collect => {
                        if shadowed && captures.iter().any(|capture| capture.name == from) {
                            self.collected.insert(function.clone());
                        }
                    }
                    GlobalRenamerMode::Probe => {
                        if shadowed && captures.iter().any(|capture| capture.name == from) {
                            self.propose_captures(function, *value_type, captures, span);
                        }
                    }
                    GlobalRenamerMode::Rename => {
                        for capture in captures {
                            if !shadowed && capture.name == from {
                                capture.name = to.to_string();
                            }
                        }
                    }
                },
                ExpressionKind::Namespace { body } => self.scope(body),
                _ => {}
            }
        });
    }

    fn parameters(&mut self, parameters: &mut [Parameter]) {
        for parameter in parameters {
            if let Some(default) = &mut parameter.default {
                self.expression(default);
            }
            self.bind(&parameter.name, Some(parameter.value_type));
        }
    }

    fn function(&mut self, function: &mut Function) {
        let capture_binds = self.capture_locals.contains(&function.name);
        self.push(capture_binds);
        let leading = self
            .leading_captures
            .and_then(|captures| captures.get(&function.name))
            .cloned()
            .unwrap_or_default();
        for parameter in leading {
            self.bind(&parameter.name, Some(parameter.value_type));
        }
        self.parameters(&mut function.parameters);
        self.block(&mut function.body);
        self.pop();
    }

    fn program(&mut self, program: &mut Program) {
        self.push(false);
        if let Some(scope) = self.type_scopes.last_mut() {
            for global in &program.globals {
                scope.insert(global.name.clone(), Some(global.value_type));
            }
        }
        for function in &mut program.functions {
            self.function(function);
        }
        self.scope(&mut program.body);
        for global in &mut program.globals {
            self.expression(&mut global.value);
        }
        for declaration in &mut program.declarations {
            self.push(false);
            self.parameters(&mut declaration.parameters);
            self.pop();
        }
        for definition in &mut program.types {
            if let TypeDefinition::Interface { methods, .. } = definition {
                for method in methods {
                    self.push(false);
                    self.parameters(&mut method.parameters);
                    self.pop();
                }
            }
        }
        self.pop();
    }

    fn probe_parts(
        &mut self,
        functions: &mut [Function],
        body: &mut [Statement],
        globals: &mut [Global],
        declarations: &mut [Declaration],
    ) {
        self.push(false);
        if let Some(scope) = self.type_scopes.last_mut() {
            for global in globals.iter() {
                scope.insert(global.name.clone(), Some(global.value_type));
            }
        }
        for function in functions {
            self.function(function);
        }
        self.scope(body);
        for global in globals.iter_mut() {
            self.expression(&mut global.value);
        }
        for declaration in declarations.iter_mut() {
            self.push(false);
            self.parameters(&mut declaration.parameters);
            self.pop();
        }
        self.pop();
    }

    fn block(&mut self, body: &mut [Statement]) {
        for statement in body {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::Let {
                name,
                value_type,
                value,
                ..
            } => {
                self.expression(value);
                let ty = (*value_type).or_else(|| self.expression_type(value));
                self.bind(name, ty);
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
                self.push(false);
                self.bind(name, None);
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
                    self.push(false);
                    if let Some(name) = &handler.name {
                        let name = name.clone();
                        self.bind(&name, None);
                    }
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
                    self.push(false);
                    if let Some(name) = &handler.name {
                        let name = name.clone();
                        self.bind(&name, None);
                    }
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
                    self.push(false);
                    if let Some(binding) = &arm.binding {
                        let binding = binding.clone();
                        self.bind(&binding, None);
                    }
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
            Pattern::Binding(name) => self.bind(name, None),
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
        self.normalize_closure_captures(from);
        let capture_locals = self.closure_capture_locals(from);
        let mut renamer = GlobalRenamer::new(from, to, &capture_locals);
        renamer.program(self);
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

    /// Normalizes lexical captures into explicit leading parameters for closure
    /// targets whose capture of `from` binds a local that shadows the global.
    /// Iterated to a fixed point so nested closures see the capture parameters
    /// their enclosing target gained.
    fn normalize_closure_captures(&mut self, from: &str) {
        let no_captures: HashSet<String> = HashSet::new();
        let mut leading: HashMap<String, Vec<Parameter>> = HashMap::new();
        loop {
            let counts: HashMap<String, usize> = self
                .functions
                .iter()
                .map(|function| {
                    let added = leading.get(&function.name).map_or(0, Vec::len);
                    (function.name.clone(), function.parameters.len() + added)
                })
                .collect();
            let mut renamer =
                GlobalRenamer::probe(from, &no_captures, &leading, &counts, &self.types);
            renamer.probe_parts(
                &mut self.functions,
                &mut self.body,
                &mut self.globals,
                &mut self.declarations,
            );
            let (proposed, conflicts) = renamer.probe_results();
            let mut next = leading.clone();
            for (name, params) in proposed {
                if conflicts.contains(&name) {
                    continue;
                }
                next.entry(name).or_insert(params);
            }
            if next == leading {
                break;
            }
            leading = next;
        }
        for function in &mut self.functions {
            if let Some(mut params) = leading.remove(&function.name) {
                params.append(&mut function.parameters);
                function.parameters = params;
            }
        }
    }

    /// Closure target functions whose capture of `from` binds a local that
    /// shadows the global, found to a fixed point so nested closures inherit
    /// their enclosing target's capture bindings.
    fn closure_capture_locals(&mut self, from: &str) -> HashSet<String> {
        let mut locals: HashSet<String> = HashSet::new();
        loop {
            let mut renamer = GlobalRenamer::collect(from, &locals);
            renamer.program(self);
            let found = renamer.collected();
            if found == locals {
                return locals;
            }
            locals = found;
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
    use crate::{
        BinaryOp, CallingConvention, Capture, CaptureKind, CaptureMode, Global, Literal,
        Signedness, TypeId, ValueType,
    };
    use uast_core::Span;

    const I32: ValueType = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    const FN_TYPE: ValueType = ValueType::Aggregate(TypeId(0));

    fn name(text: &str) -> Expression {
        Expression::new(ExpressionKind::Name(text.into()), Span::EMPTY)
    }

    fn literal_i32(value: i32) -> Expression {
        Expression::new(
            ExpressionKind::Literal(Literal::Fixed {
                value: value.to_string(),
                bits: 32,
                signedness: Signedness::Signed,
            }),
            Span::EMPTY,
        )
    }

    fn global_x() -> Global {
        Global {
            name: "x".into(),
            value_type: I32,
            value: literal_i32(100),
            span: Span::EMPTY,
            constant: false,
        }
    }

    fn function_type() -> TypeDefinition {
        TypeDefinition::Function {
            parameters: vec![I32],
            return_type: I32,
            capture: CaptureKind::Immutable,
            calling_convention: CallingConvention::Default,
            variadic: false,
        }
    }

    fn add(left: &str, right: &str) -> Expression {
        Expression::new(
            ExpressionKind::Binary {
                op: BinaryOp::Add,
                left: Box::new(name(left)),
                right: Box::new(name(right)),
            },
            Span::EMPTY,
        )
    }

    fn function(name: &str, parameters: Vec<Parameter>, body: Vec<Statement>) -> Function {
        Function {
            name: name.into(),
            parameters,
            return_type: I32,
            body,
            span: Span::EMPTY,
        }
    }

    fn bind(name: &str, value: Expression) -> Statement {
        Statement::Let {
            name: name.into(),
            value_type: Some(I32),
            value,
            span: Span::EMPTY,
        }
    }

    fn closure(target: &str, captures: &[(&str, CaptureMode)]) -> Expression {
        Expression::new(
            ExpressionKind::Closure {
                function: target.into(),
                value_type: FN_TYPE,
                captures: captures
                    .iter()
                    .map(|(name, mode)| Capture {
                        name: (*name).into(),
                        mode: *mode,
                    })
                    .collect(),
            },
            Span::EMPTY,
        )
    }

    fn call(callee: &str, argument: i32) -> Expression {
        Expression::new(
            ExpressionKind::CallValue {
                callee: Box::new(name(callee)),
                arguments: vec![literal_i32(argument)],
            },
            Span::EMPTY,
        )
    }

    fn closure_captures(expression: &Expression) -> &[Capture] {
        let ExpressionKind::Closure { captures, .. } = &expression.kind else {
            panic!("expected closure");
        };
        captures
    }

    fn returned_binary_left(statement: &Statement) -> String {
        let Statement::Return { value } = statement else {
            panic!("expected return");
        };
        let ExpressionKind::Binary { left, .. } = &value.kind else {
            panic!("expected binary");
        };
        let ExpressionKind::Name(name) = &left.kind else {
            panic!("expected name");
        };
        name.clone()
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

    #[test]
    fn rename_global_leaves_closure_capture_shadowing_it() {
        let mut program = Program {
            types: vec![function_type()],
            globals: vec![global_x()],
            functions: vec![
                function(
                    "add_x",
                    vec![Parameter::new("y", I32, Span::EMPTY)],
                    vec![Statement::Return {
                        value: add("x", "y"),
                    }],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind("x", literal_i32(15)),
                        bind("clos", closure("add_x", &[("x", CaptureMode::ByValue)])),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("x", "x__0");

        assert_eq!(program.globals[0].name, "x__0");
        let parameters: Vec<&str> = program.functions[0]
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(parameters, ["x", "y"]);
        assert_eq!(returned_binary_left(&program.functions[0].body[0]), "x");
        let Statement::Let { value, .. } = &program.functions[1].body[1] else {
            panic!("expected closure binding");
        };
        assert_eq!(closure_captures(value)[0].name, "x");
    }

    #[test]
    fn rename_global_keeps_nested_closure_capture_shadowing_it() {
        let mut program = Program {
            types: vec![function_type()],
            globals: vec![global_x()],
            functions: vec![
                function(
                    "inner",
                    vec![Parameter::new("y", I32, Span::EMPTY)],
                    vec![Statement::Return {
                        value: add("x", "y"),
                    }],
                ),
                function(
                    "outer",
                    vec![Parameter::new("z", I32, Span::EMPTY)],
                    vec![
                        bind(
                            "inner_clos",
                            closure("inner", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("inner_clos")),
                                    arguments: vec![name("z")],
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind("x", literal_i32(15)),
                        bind(
                            "outer_clos",
                            closure("outer", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: call("outer_clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("x", "x__0");

        assert_eq!(program.globals[0].name, "x__0");
        for function in &program.functions[..=1] {
            let parameters: Vec<&str> = function
                .parameters
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect();
            assert_eq!(
                parameters[0], "x",
                "{} needs its capture parameter",
                function.name
            );
        }
        assert_eq!(returned_binary_left(&program.functions[0].body[0]), "x");
        let Statement::Let { value, .. } = &program.functions[1].body[0] else {
            panic!("expected nested closure binding");
        };
        assert_eq!(closure_captures(value)[0].name, "x");
    }

    #[test]
    fn rename_global_renames_closure_capture_of_global_itself() {
        let mut program = Program {
            types: vec![function_type()],
            globals: vec![global_x()],
            functions: vec![
                function(
                    "add_x",
                    vec![Parameter::new("y", I32, Span::EMPTY)],
                    vec![Statement::Return {
                        value: add("x", "y"),
                    }],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind("clos", closure("add_x", &[("x", CaptureMode::ByValue)])),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("x", "x__0");

        assert_eq!(program.globals[0].name, "x__0");
        let parameters: Vec<&str> = program.functions[0]
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(parameters, ["y"]);
        assert_eq!(returned_binary_left(&program.functions[0].body[0]), "x__0");
        let Statement::Let { value, .. } = &program.functions[1].body[0] else {
            panic!("expected closure binding");
        };
        assert_eq!(closure_captures(value)[0].name, "x__0");
    }
}
