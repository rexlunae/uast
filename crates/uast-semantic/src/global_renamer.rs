//! Renaming a global and the references that reach it.

use crate::global_renamer_mode::GlobalRenamerMode;
use crate::names::{each, each_mut, each_statement, expressions, expressions_mut};
use crate::{
    BinaryOp, Capture, CaptureKind, CaptureMode, Declaration, Expression, ExpressionKind, Function,
    Global, Literal, Parameter, Pattern, Place, Program, Projection, Statement, TypeDefinition,
    TypeId, ValueType,
};
use std::collections::{HashMap, HashSet};

/// One closure use of a function in [`GlobalRenamerMode::Probe`]: the callable
/// type's parameter count, the capture parameters it supplies when every
/// capture's type is known, whether every capture mode can be lifted by value,
/// and the callable's capture kind so a single-use closure may move an owned
/// capture while a reusable one keeps it copyable.
type ClosureUse = (
    Option<usize>,
    Option<Vec<Parameter>>,
    bool,
    Option<CaptureKind>,
);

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
    /// In [`GlobalRenamerMode::Probe`], the parameters each defined function
    /// currently has.
    function_parameters: Option<&'a HashMap<String, Vec<Parameter>>>,
    /// The return type of each defined function, for typing call expressions.
    function_returns: Option<&'a HashMap<String, ValueType>>,
    /// The program's type definitions, for reading a closure's callable type.
    types: &'a [TypeDefinition],
    /// Whether `from` is bound in each open scope. Any binding hides the global.
    scopes: Vec<bool>,
    /// The type of each name bound in each open scope, when known.
    type_scopes: Vec<HashMap<String, Option<ValueType>>>,
    /// In [`GlobalRenamerMode::Collect`], closure target functions reached by
    /// a shadowing capture of `from`.
    collected: HashSet<String>,
    /// In [`GlobalRenamerMode::Probe`], closure targets whose existing leading
    /// parameters already supply every capture they need.
    satisfied: HashSet<String>,
    /// In [`GlobalRenamerMode::Probe`], candidate leading capture parameters
    /// for lexical closure targets that need them.
    proposed: HashMap<String, Vec<Parameter>>,
    /// In [`GlobalRenamerMode::Probe`], closure targets proposed with conflicting
    /// capture shapes.
    conflicts: HashSet<String>,
    /// In [`GlobalRenamerMode::Probe`], every closure use of each function.
    closure_uses: HashMap<String, Vec<ClosureUse>>,
    /// In [`GlobalRenamerMode::Probe`], functions used other than as closures.
    other_uses: HashSet<String>,
    /// In [`GlobalRenamerMode::Probe`], closure targets whose capture of `from`
    /// binds a local that shadows the global and so needs lifting.
    candidates: HashSet<String>,
}

impl<'a> GlobalRenamer<'a> {
    fn new(
        from: &'a str,
        to: &'a str,
        capture_locals: &'a HashSet<String>,
        function_returns: &'a HashMap<String, ValueType>,
    ) -> Self {
        Self {
            mode: GlobalRenamerMode::Rename,
            from,
            to,
            capture_locals,
            leading_captures: None,
            function_parameters: None,
            function_returns: Some(function_returns),
            types: &[],
            scopes: Vec::new(),
            type_scopes: Vec::new(),
            collected: HashSet::new(),
            satisfied: HashSet::new(),
            proposed: HashMap::new(),
            conflicts: HashSet::new(),
            closure_uses: HashMap::new(),
            other_uses: HashSet::new(),
            candidates: HashSet::new(),
        }
    }

    fn collect(
        from: &'a str,
        capture_locals: &'a HashSet<String>,
        function_returns: &'a HashMap<String, ValueType>,
    ) -> Self {
        Self {
            mode: GlobalRenamerMode::Collect,
            from,
            to: from,
            capture_locals,
            leading_captures: None,
            function_parameters: None,
            function_returns: Some(function_returns),
            types: &[],
            scopes: Vec::new(),
            type_scopes: Vec::new(),
            collected: HashSet::new(),
            satisfied: HashSet::new(),
            proposed: HashMap::new(),
            conflicts: HashSet::new(),
            closure_uses: HashMap::new(),
            other_uses: HashSet::new(),
            candidates: HashSet::new(),
        }
    }

    fn probe(
        from: &'a str,
        capture_locals: &'a HashSet<String>,
        leading_captures: &'a HashMap<String, Vec<Parameter>>,
        function_parameters: &'a HashMap<String, Vec<Parameter>>,
        function_returns: &'a HashMap<String, ValueType>,
        types: &'a [TypeDefinition],
    ) -> Self {
        Self {
            mode: GlobalRenamerMode::Probe,
            from,
            to: from,
            capture_locals,
            leading_captures: Some(leading_captures),
            function_parameters: Some(function_parameters),
            function_returns: Some(function_returns),
            types,
            scopes: Vec::new(),
            type_scopes: Vec::new(),
            collected: HashSet::new(),
            satisfied: HashSet::new(),
            proposed: HashMap::new(),
            conflicts: HashSet::new(),
            closure_uses: HashMap::new(),
            other_uses: HashSet::new(),
            candidates: HashSet::new(),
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
            ExpressionKind::Call { function, .. } => self
                .function_returns
                .and_then(|returns| returns.get(function).copied()),
            ExpressionKind::CallAddress { return_type, .. } => Some(*return_type),
            ExpressionKind::CallValue { callee, .. } => {
                let callee = self.expression_type(callee)?;
                match callee {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match self.types.get(id.0 as usize) {
                            Some(TypeDefinition::Function { return_type, .. }) => {
                                Some(*return_type)
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            ExpressionKind::Convert { to, .. } => Some(*to),
            ExpressionKind::Unary { operand, .. } => self.expression_type(operand),
            ExpressionKind::Binary { op, left, right } => {
                if matches!(
                    op,
                    BinaryOp::Equal
                        | BinaryOp::NotEqual
                        | BinaryOp::Less
                        | BinaryOp::LessEqual
                        | BinaryOp::Greater
                        | BinaryOp::GreaterEqual
                ) {
                    let left = self.expression_type(left);
                    let right = self.expression_type(right);
                    if let (Some(left), Some(right)) = (left, right)
                        && left == right
                        && matches!(
                            left,
                            ValueType::Vector { .. } | ValueType::FloatVector { .. }
                        )
                    {
                        return Some(left);
                    }
                    return Some(ValueType::Boolean);
                }
                if matches!(
                    op,
                    BinaryOp::And
                        | BinaryOp::Or
                        | BinaryOp::In
                        | BinaryOp::NotIn
                        | BinaryOp::Is
                        | BinaryOp::IsNot
                ) {
                    return Some(ValueType::Boolean);
                }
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

    fn closure_capture_kind(&self, value_type: ValueType) -> Option<CaptureKind> {
        match value_type {
            ValueType::Aggregate(id) | ValueType::Reference(id) => {
                match self.types.get(id.0 as usize) {
                    Some(TypeDefinition::Function { capture, .. }) => Some(*capture),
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
        captures: &[Capture],
        span: uast_core::Span,
    ) {
        let Some(fn_params) = self.closure_param_count(value_type) else {
            return;
        };
        let Some(existing) = self
            .function_parameters
            .and_then(|parameters| parameters.get(function))
        else {
            return;
        };
        let planned = self
            .leading_captures
            .and_then(|captures| captures.get(function))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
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
        let mut final_params = planned.to_vec();
        final_params.extend(existing.iter().cloned());
        if final_params.len() == params.len() + fn_params
            && Self::same_capture_params(&final_params[..params.len()], &params)
        {
            self.satisfied.insert(function.to_string());
            return;
        }
        if final_params.len() != fn_params {
            return;
        }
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

    fn closure_use(
        &self,
        value_type: ValueType,
        captures: &[Capture],
        span: uast_core::Span,
    ) -> ClosureUse {
        let param_count = self.closure_param_count(value_type);
        let capture_kind = self.closure_capture_kind(value_type);
        let params = captures
            .iter()
            .map(|capture| {
                self.lookup_type(&capture.name)
                    .map(|ty| Parameter::new(capture.name.clone(), ty, span))
            })
            .collect::<Option<Vec<_>>>();
        let liftable_modes = captures
            .iter()
            .all(|capture| matches!(capture.mode, CaptureMode::ByValue | CaptureMode::ByShared));
        (param_count, params, liftable_modes, capture_kind)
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
                        let use_info = self.closure_use(*value_type, captures, span);
                        self.closure_uses
                            .entry(function.clone())
                            .or_default()
                            .push(use_info);
                        if shadowed && captures.iter().any(|capture| capture.name == from) {
                            self.candidates.insert(function.clone());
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
                ExpressionKind::Call { function, .. } => {
                    if mode == GlobalRenamerMode::Probe {
                        self.other_uses.insert(function.clone());
                    }
                }
                ExpressionKind::FunctionAddress { name } => {
                    if mode == GlobalRenamerMode::Probe {
                        self.other_uses.insert(name.clone());
                    }
                }
                ExpressionKind::Function { name } => {
                    if mode == GlobalRenamerMode::Probe {
                        self.other_uses.insert(name.clone());
                    }
                }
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
    /// [`Claims::constants`](crate::Claims::constants) move with it. When a
    /// closure target cannot be lifted without changing another use of it,
    /// losing a write to a captured variable, or moving an owned capture that
    /// a reusable closure must be able to use on more than one call, the
    /// rename is declined and the program stays as it is. Returns whether the
    /// global was renamed.
    pub fn rename_global(&mut self, from: &str, to: &str) -> bool {
        self.rename_global_protecting(from, to, &HashSet::new())
    }

    /// [`Program::rename_global`], declining to lift a closure target named in
    /// `protected` so that its declared signature stays as the program states
    /// it, as an export or an entry point requires.
    pub fn rename_global_protecting(
        &mut self,
        from: &str,
        to: &str,
        protected: &HashSet<String>,
    ) -> bool {
        if from == to {
            return true;
        }
        if !self.normalize_closure_captures(from, protected) {
            return false;
        }
        let capture_locals = self.closure_capture_locals(from);
        let function_returns: HashMap<String, ValueType> = self
            .functions
            .iter()
            .map(|function| (function.name.clone(), function.return_type))
            .collect();
        let mut renamer = GlobalRenamer::new(from, to, &capture_locals, &function_returns);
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
        true
    }

    /// Normalizes lexical captures into explicit leading parameters for closure
    /// targets whose capture of `from` binds a local that shadows the global.
    /// Mutable callables that write a capture keep lexical lowering, since
    /// moving their captures to parameters would give every call a fresh copy
    /// and lose mutations. A read-only mutable body lifts like any other.
    /// Iterated to a fixed point so nested closures see the capture parameters
    /// their enclosing target gained. Returns `false`, leaving the program
    /// unchanged, when any target cannot be lifted safely.
    fn normalize_closure_captures(&mut self, from: &str, protected: &HashSet<String>) -> bool {
        let no_captures: HashSet<String> = HashSet::new();
        let mut leading: HashMap<String, Vec<Parameter>> = HashMap::new();
        let mut conflicts: HashSet<String> = HashSet::new();
        let mut closure_uses: HashMap<String, Vec<ClosureUse>>;
        let mut other_uses: HashSet<String>;
        let mut candidates: HashSet<String>;
        let mut satisfied: HashSet<String>;
        let function_parameters: HashMap<String, Vec<Parameter>> = self
            .functions
            .iter()
            .map(|function| (function.name.clone(), function.parameters.clone()))
            .collect();
        let function_returns: HashMap<String, ValueType> = self
            .functions
            .iter()
            .map(|function| (function.name.clone(), function.return_type))
            .collect();
        loop {
            let mut renamer = GlobalRenamer::probe(
                from,
                &no_captures,
                &leading,
                &function_parameters,
                &function_returns,
                &self.types,
            );
            renamer.probe_parts(
                &mut self.functions,
                &mut self.body,
                &mut self.globals,
                &mut self.declarations,
            );
            for definition in &self.types {
                if let TypeDefinition::Interface { methods, .. } = definition {
                    for method in methods {
                        let mut parameters = method.parameters.clone();
                        renamer.push(false);
                        renamer.parameters(&mut parameters);
                        renamer.pop();
                    }
                }
            }
            closure_uses = std::mem::take(&mut renamer.closure_uses);
            other_uses = std::mem::take(&mut renamer.other_uses);
            candidates = std::mem::take(&mut renamer.candidates);
            satisfied = std::mem::take(&mut renamer.satisfied);
            let (proposed, found_conflicts) = renamer.probe_results();
            conflicts.extend(found_conflicts);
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
        if !conflicts.is_empty()
            || candidates
                .iter()
                .any(|name| !leading.contains_key(name) && !satisfied.contains(name))
        {
            return false;
        }
        for (name, params) in &leading {
            let Some(function) = self
                .functions
                .iter()
                .find(|function| &function.name == name)
            else {
                return false;
            };
            if !liftable_target(
                self,
                function,
                params,
                &closure_uses,
                &other_uses,
                &candidates,
                protected,
            ) {
                return false;
            }
        }
        for name in &candidates {
            if leading.contains_key(name) {
                continue;
            }
            let Some(function) = self
                .functions
                .iter()
                .find(|function| &function.name == name)
            else {
                return false;
            };
            let Some(params) = closure_uses
                .get(name)
                .and_then(|uses| uses.first())
                .and_then(|(_, params, _, _)| params.clone())
            else {
                return false;
            };
            if !liftable_target(
                self,
                function,
                &params,
                &closure_uses,
                &other_uses,
                &candidates,
                protected,
            ) {
                return false;
            }
        }
        for function in &mut self.functions {
            if let Some(mut params) = leading.remove(&function.name) {
                params.append(&mut function.parameters);
                function.parameters = params;
            }
        }
        true
    }

    /// Closure target functions whose capture of `from` binds a local that
    /// shadows the global, found to a fixed point so nested closures inherit
    /// their enclosing target's capture bindings.
    fn closure_capture_locals(&mut self, from: &str) -> HashSet<String> {
        let function_returns: HashMap<String, ValueType> = self
            .functions
            .iter()
            .map(|function| (function.name.clone(), function.return_type))
            .collect();
        let mut locals: HashSet<String> = HashSet::new();
        loop {
            let mut renamer = GlobalRenamer::collect(from, &locals, &function_returns);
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
    /// interface methods' function names and parameters, and the variables,
    /// patterns, handlers and select arms of its bodies.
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
                    names.insert(method.function.clone());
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

/// Whether `function` can gain `params` as leading capture parameters without
/// changing what any use of it does.
fn liftable_target(
    program: &Program,
    function: &Function,
    params: &[Parameter],
    closure_uses: &HashMap<String, Vec<ClosureUse>>,
    other_uses: &HashSet<String>,
    candidates: &HashSet<String>,
    protected: &HashSet<String>,
) -> bool {
    let name = function.name.as_str();
    let already_lifted = function.parameters.len() >= params.len()
        && GlobalRenamer::same_capture_params(&function.parameters[..params.len()], params);
    // An already-lifted target already carries the capture parameters, so
    // renaming the global does not change its declared signature. Export and
    // entry protection then has nothing to preserve.
    if !candidates.contains(name)
        || (!already_lifted && (protected.contains(name) || program.claims.exported.contains(name)))
        || other_uses.contains(name)
        || program
            .declarations
            .iter()
            .any(|declaration| declaration.name == name)
        || program.members.iter().any(|member| member.function == name)
        || program.implementations.iter().any(|implementation| {
            implementation
                .functions
                .iter()
                .any(|function| function == name)
        })
        || program.claims.targets.contains_key(name)
        || program.claims.locals.contains_key(name)
    {
        return false;
    }
    if !already_lifted
        && params.iter().any(|param| {
            function
                .parameters
                .iter()
                .any(|existing| existing.name == param.name)
        })
    {
        return false;
    }
    let explicit_len = if already_lifted {
        function.parameters.len() - params.len()
    } else {
        function.parameters.len()
    };
    let Some(uses) = closure_uses.get(name) else {
        return false;
    };
    if uses.is_empty() {
        return false;
    }
    let captures: HashSet<&str> = params.iter().map(|param| param.name.as_str()).collect();
    let body_writes_capture = writes_capture(&function.body, &captures);
    let mut every_use_consumes_once = true;
    for (param_count, capture_params, liftable_modes, capture_kind) in uses {
        if !*liftable_modes || *param_count != Some(explicit_len) {
            return false;
        }
        let Some(capture_params) = capture_params else {
            return false;
        };
        if !GlobalRenamer::same_capture_params(capture_params, params) {
            return false;
        }
        if *capture_kind != Some(CaptureKind::Once) {
            every_use_consumes_once = false;
        }
        // A mutable callable that writes a capture keeps its state in the
        // closure itself. Lifting moves each capture to a leading parameter,
        // so every call would start from a fresh copy and lose the previous
        // call's writes. A body that only reads its captures loses no state
        // when lifted.
        if !already_lifted && *capture_kind == Some(CaptureKind::Mutable) && body_writes_capture {
            return false;
        }
    }
    // Lifting moves each capture to a parameter, whose destruction order Rust
    // fixes by parameter order rather than the order a closure drops the same
    // captures in. A non-copy capture that holds an owner can observe that
    // order, so it keeps its lexical capture; a reusable closure cannot move
    // any non-copy capture it calls more than once.
    if !already_lifted
        && params.iter().any(|param| {
            !copyable_capture(&program.types, param.value_type)
                && (!every_use_consumes_once || program.holds_owner(param.value_type))
        })
    {
        return false;
    }
    !body_writes_capture
}

/// Whether a lifted capture of `ty` is copied into the closure wrapper on
/// every call. A moved owned value such as `String` or `Vec` would make a
/// reusable (`Fn`/`FnMut`) closure unable to run its wrapper more than once; a
/// single-use (`FnOnce`) closure may still move such a capture because its
/// wrapper runs only once.
fn copyable_capture(types: &[TypeDefinition], ty: ValueType) -> bool {
    copyable_capture_with(types, ty, &mut HashSet::new())
}

/// The recursive walk behind [`copyable_capture`]: a fixed array is copyable
/// when its element type is, reading the array definition from `types`.
fn copyable_capture_with(
    types: &[TypeDefinition],
    ty: ValueType,
    arrays: &mut HashSet<TypeId>,
) -> bool {
    match ty {
        ValueType::Fixed { .. }
        | ValueType::Vector { .. }
        | ValueType::Boolean
        | ValueType::Pointer
        | ValueType::Unit
        | ValueType::Float
        | ValueType::Float32
        | ValueType::Char
        | ValueType::Never => true,
        ValueType::Aggregate(id) => {
            if !arrays.insert(id) {
                return false;
            }
            let copyable = match types.get(id.0 as usize) {
                Some(TypeDefinition::Array { element, .. }) => {
                    copyable_capture_with(types, *element, arrays)
                }
                _ => false,
            };
            arrays.remove(&id);
            copyable
        }
        _ => false,
    }
}

/// Whether `body` writes any variable named in `captures`.
fn writes_capture(body: &[Statement], captures: &HashSet<&str>) -> bool {
    let mut written = false;
    each_statement(body, &mut |statement| {
        if written {
            return;
        }
        written = match statement {
            Statement::Assign { name, .. }
            | Statement::Unbind { name }
            | Statement::Let { name, .. } => captures.contains(name.as_str()),
            Statement::Set { place, .. } => captures.contains(place.root.as_str()),
            _ => false,
        };
        if written {
            return;
        }
        for expression in expressions(statement) {
            each(expression, &mut |part| {
                if written {
                    return;
                }
                written = match &part.kind {
                    ExpressionKind::Assign { name, .. } | ExpressionKind::Bound { name } => {
                        captures.contains(name.as_str())
                    }
                    ExpressionKind::Resize { place, .. }
                    | ExpressionKind::Address(place)
                    | ExpressionKind::Borrow { place, .. }
                    | ExpressionKind::Move { place } => captures.contains(place.root.as_str()),
                    ExpressionKind::Namespace { .. } | ExpressionKind::Class { .. } => true,
                    _ => false,
                };
            });
        }
    });
    written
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
        BinaryOp, CallingConvention, Capture, CaptureKind, CaptureMode, Field, Global, GlobalInit,
        GlobalMeta, Hold, InterfaceMethod, Literal, Member, MemberRole, Signedness, TypeId,
        ValueType,
    };
    use uast_core::Span;

    const I32: ValueType = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };
    const U32X4: ValueType = ValueType::Vector {
        lanes: 4,
        bits: 32,
        signedness: Signedness::Unsigned,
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

    fn index(value: Expression, at: i32) -> Expression {
        Expression::new(
            ExpressionKind::Index {
                value: Box::new(value),
                index: Box::new(literal_i32(at)),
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

    fn bind_as(name: &str, value_type: Option<ValueType>, value: Expression) -> Statement {
        Statement::Let {
            name: name.into(),
            value_type,
            value,
            span: Span::EMPTY,
        }
    }

    fn boolean(value: bool) -> Expression {
        Expression::new(
            ExpressionKind::Literal(Literal::Boolean(value)),
            Span::EMPTY,
        )
    }

    fn less(left: &str, right: &str) -> Expression {
        Expression::new(
            ExpressionKind::Binary {
                op: BinaryOp::Less,
                left: Box::new(name(left)),
                right: Box::new(name(right)),
            },
            Span::EMPTY,
        )
    }

    #[test]
    fn rename_global_skips_lifting_written_capture() {
        let mut program = Program {
            types: vec![function_type()],
            globals: vec![global_x()],
            functions: vec![
                function(
                    "bump_x",
                    vec![Parameter::new("y", I32, Span::EMPTY)],
                    vec![
                        Statement::Assign {
                            name: "x".into(),
                            value: add("x", "y"),
                            span: Span::EMPTY,
                        },
                        Statement::Return { value: name("x") },
                    ],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind_as("x", Some(I32), literal_i32(15)),
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure("bump_x", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("x", "x__0");

        assert_eq!(program.globals[0].name, "x");
        let parameters: Vec<&str> = program.functions[0]
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(parameters, ["y"]);
        let Statement::Let { value, .. } = &program.functions[1].body[1] else {
            panic!("expected closure binding");
        };
        assert_eq!(closure_captures(value)[0].name, "x");
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_lifts_read_only_mutable_closure_capture() {
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Mutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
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
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure("add_x", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        assert!(
            program.rename_global("x", "x__0"),
            "a read-only mutable closure loses no captured state when lifted"
        );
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
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_skips_lifting_capture_written_through_resize_index() {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let inner_run = ValueType::Aggregate(TypeId(1));
        let inner_owner = ValueType::Reference(TypeId(2));
        let vs = ValueType::Reference(TypeId(3));
        let touch_index = Expression::new(
            ExpressionKind::Call {
                function: "touch".into(),
                arguments: vec![Expression::new(
                    ExpressionKind::Address(Place {
                        root: "x".into(),
                        path: Vec::new(),
                    }),
                    Span::EMPTY,
                )],
            },
            Span::EMPTY,
        );
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: vec![vs, I32],
                    return_type: I32,
                    capture: CaptureKind::Mutable,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Run {
                    element: I32,
                    terminated: false,
                    utf8: false,
                },
                TypeDefinition::Access {
                    target: inner_run,
                    hold: Hold::Owned,
                    nullable: false,
                },
                TypeDefinition::List {
                    element: inner_owner,
                },
            ],
            globals: vec![global_x()],
            functions: vec![
                function(
                    "touch",
                    vec![Parameter::new("p", ValueType::Pointer, Span::EMPTY)],
                    vec![
                        Statement::Store {
                            address: name("p"),
                            value: literal_i32(42),
                            order: Some(uast_core::ByteOrder::Little),
                        },
                        Statement::Return {
                            value: literal_i32(0),
                        },
                    ],
                ),
                function(
                    "add_x",
                    vec![
                        Parameter::new("vs", vs, Span::EMPTY),
                        Parameter::new("y", I32, Span::EMPTY),
                    ],
                    vec![
                        Statement::Evaluate {
                            value: Expression::new(
                                ExpressionKind::Resize {
                                    place: Place {
                                        root: "vs".into(),
                                        path: vec![Projection::Index(touch_index)],
                                    },
                                    count: Box::new(literal_i32(1)),
                                    value: Box::new(literal_i32(0)),
                                },
                                Span::EMPTY,
                            ),
                        },
                        Statement::Return {
                            value: add("x", "y"),
                        },
                    ],
                ),
                function(
                    "run",
                    vec![Parameter::new("vs", vs, Span::EMPTY)],
                    vec![
                        bind("x", literal_i32(15)),
                        bind_as(
                            "clos",
                            Some(fn_type),
                            closure("add_x", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Evaluate {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("clos")),
                                    arguments: vec![name("vs"), literal_i32(5)],
                                },
                                Span::EMPTY,
                            ),
                        },
                        Statement::Return {
                            value: literal_i32(0),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
        assert!(
            !program.rename_global("x", "x__0"),
            "a capture written through a Resize place index must not be lifted"
        );
        assert_eq!(program.globals[0].name, "x");
        let parameters: Vec<&str> = program.functions[1]
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(parameters, ["vs", "y"]);
        let Statement::Let { value, .. } = &program.functions[2].body[1] else {
            panic!("expected closure binding");
        };
        assert_eq!(closure_captures(value)[0].name, "x");
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_skips_lifting_target_used_by_direct_call() {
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
                    "direct",
                    vec![],
                    vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Call {
                                function: "add_x".into(),
                                arguments: vec![literal_i32(5)],
                            },
                            Span::EMPTY,
                        ),
                    }],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind_as("x", Some(I32), literal_i32(15)),
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure("add_x", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("x", "x__0");

        assert_eq!(program.globals[0].name, "x");
        assert_eq!(program.functions[0].parameters.len(), 1);
        let Statement::Return { value } = &program.functions[1].body[0] else {
            panic!("expected return");
        };
        let ExpressionKind::Call { arguments, .. } = &value.kind else {
            panic!("expected call");
        };
        assert_eq!(arguments.len(), 1);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_skips_lifting_target_with_incompatible_closure() {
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
                        bind_as("x", Some(I32), literal_i32(15)),
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure("add_x", &[("x", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
                function(
                    "other",
                    vec![],
                    vec![
                        bind_as("clos", Some(FN_TYPE), closure("add_x", &[])),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("x", "x__0");

        assert_eq!(program.globals[0].name, "x");
        assert_eq!(program.functions[0].parameters.len(), 1);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    fn owned_string_capture_program(capture: CaptureKind, calls: usize) -> Program {
        let string_literal = |text: &str| {
            Expression::new(
                ExpressionKind::Literal(Literal::String(text.into())),
                Span::EMPTY,
            )
        };
        let mut run_body = vec![
            Statement::Let {
                name: "text".into(),
                value_type: None,
                value: Expression::new(
                    ExpressionKind::Call {
                        function: "make_text".into(),
                        arguments: Vec::new(),
                    },
                    Span::EMPTY,
                ),
                span: Span::EMPTY,
            },
            Statement::Let {
                name: "clos".into(),
                value_type: Some(FN_TYPE),
                value: closure("compare_text", &[("text", CaptureMode::ByValue)]),
                span: Span::EMPTY,
            },
        ];
        for index in 0..calls {
            run_body.push(Statement::Let {
                name: format!("same_{index}"),
                value_type: Some(ValueType::Boolean),
                value: Expression::new(
                    ExpressionKind::CallValue {
                        callee: Box::new(name("clos")),
                        arguments: vec![string_literal("local")],
                    },
                    Span::EMPTY,
                ),
                span: Span::EMPTY,
            });
        }
        run_body.push(Statement::Return {
            value: name("same_0"),
        });
        Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![ValueType::String],
                return_type: ValueType::Boolean,
                capture,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "text".into(),
                value_type: ValueType::String,
                value: string_literal("global"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "make_text".into(),
                    parameters: Vec::new(),
                    return_type: ValueType::String,
                    body: vec![Statement::Return {
                        value: string_literal("local"),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "compare_text".into(),
                    parameters: vec![Parameter::new("other", ValueType::String, Span::EMPTY)],
                    return_type: ValueType::Boolean,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Equal,
                                left: Box::new(name("text")),
                                right: Box::new(name("other")),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: ValueType::Boolean,
                    body: run_body,
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        }
    }

    #[test]
    fn rename_global_skips_lifting_owned_string_capture() {
        let mut program = owned_string_capture_program(CaptureKind::Immutable, 1);

        assert!(
            !program.rename_global("text", "text__0"),
            "an owned String capture must not be lifted into a reusable closure wrapper"
        );
        assert_eq!(program.globals[0].name, "text");
        let compare = program
            .functions
            .iter()
            .find(|function| function.name == "compare_text")
            .expect("compare_text exists");
        assert_eq!(compare.parameters.len(), 1);
        assert_eq!(compare.parameters[0].name, "other");
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_skips_lifting_reusable_string_capture_called_twice() {
        let mut program = owned_string_capture_program(CaptureKind::Immutable, 2);

        assert!(
            !program.rename_global("text", "text__0"),
            "a reusable closure called more than once must not move its owned String capture"
        );
        assert_eq!(program.globals[0].name, "text");
        let compare = program
            .functions
            .iter()
            .find(|function| function.name == "compare_text")
            .expect("compare_text exists");
        assert_eq!(compare.parameters.len(), 1);
        assert_eq!(compare.parameters[0].name, "other");
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_lifts_single_use_string_capture() {
        let mut program = owned_string_capture_program(CaptureKind::Once, 1);

        assert!(
            program.rename_global("text", "text__0"),
            "a single-use closure may move its owned String capture into the target"
        );
        assert_eq!(program.globals[0].name, "text__0");
        let compare = program
            .functions
            .iter()
            .find(|function| function.name == "compare_text")
            .expect("compare_text exists");
        assert_eq!(compare.parameters.len(), 2);
        assert_eq!(compare.parameters[0].name, "text");
        assert_eq!(compare.parameters[0].value_type, ValueType::String);
        assert_eq!(compare.parameters[1].name, "other");
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_keeps_owned_finalizer_captures_lexical() {
        let tag = ValueType::Aggregate(TypeId(1));
        let writing = ValueType::Reference(TypeId(2));
        let fn_type = ValueType::Aggregate(TypeId(0));
        let closures = |captures: &[(&str, CaptureMode)]| {
            Expression::new(
                ExpressionKind::Closure {
                    function: "total".into(),
                    value_type: fn_type,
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
        };
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Once,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Record {
                    name: "tag".into(),
                    fields: vec![Field {
                        name: "id".into(),
                        value_type: I32,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: tag,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
            ],
            globals: vec![
                Global {
                    name: "first".into(),
                    value_type: I32,
                    value: literal_i32(100),
                    span: Span::EMPTY,
                    constant: false,
                },
                Global {
                    name: "second".into(),
                    value_type: I32,
                    value: literal_i32(200),
                    span: Span::EMPTY,
                    constant: false,
                },
            ],
            members: vec![Member {
                of: TypeId(1),
                name: "end".into(),
                function: "tag_end".into(),
                role: MemberRole::Finalizer,
            }],
            functions: vec![
                Function {
                    name: "tag_end".into(),
                    parameters: vec![Parameter::new("t", writing, Span::EMPTY)],
                    return_type: ValueType::Unit,
                    body: Vec::new(),
                    span: Span::EMPTY,
                },
                Function {
                    name: "total".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: literal_i32(0),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "first".into(),
                            value_type: Some(tag),
                            value: Expression::new(ExpressionKind::Zero(tag), Span::EMPTY),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "second".into(),
                            value_type: Some(tag),
                            value: Expression::new(ExpressionKind::Zero(tag), Span::EMPTY),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: closures(&[
                                ("first", CaptureMode::ByValue),
                                ("second", CaptureMode::ByValue),
                            ]),
                            span: Span::EMPTY,
                        },
                        Statement::Evaluate {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                        Statement::Return {
                            value: literal_i32(0),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        assert!(
            !program.rename_global("first", "first__0"),
            "owned captures whose records have finalizers must stay lexical"
        );
        assert_eq!(program.globals[0].name, "first");
        let total = program
            .functions
            .iter()
            .find(|function| function.name == "total")
            .expect("total exists");
        assert_eq!(total.parameters.len(), 0);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn copyable_capture_accepts_arrays_of_copyable_elements() {
        let types = vec![
            TypeDefinition::Array {
                element: I32,
                length: 2,
            },
            TypeDefinition::Array {
                element: ValueType::Aggregate(TypeId(0)),
                length: 2,
            },
            TypeDefinition::Array {
                element: ValueType::String,
                length: 2,
            },
            TypeDefinition::List { element: I32 },
            TypeDefinition::Array {
                element: ValueType::Reference(TypeId(3)),
                length: 2,
            },
        ];
        assert!(copyable_capture(&types, I32));
        assert!(copyable_capture(&types, ValueType::Aggregate(TypeId(0))));
        assert!(copyable_capture(&types, ValueType::Aggregate(TypeId(1))));
        assert!(!copyable_capture(&types, ValueType::Aggregate(TypeId(2))));
        assert!(!copyable_capture(&types, ValueType::Reference(TypeId(3))));
        assert!(!copyable_capture(&types, ValueType::Aggregate(TypeId(4))));
        assert!(!copyable_capture(&types, ValueType::String));
    }

    #[test]
    fn rename_global_lifts_copyable_array_capture() {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let array_type = ValueType::Aggregate(TypeId(1));
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Immutable,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Array {
                    element: I32,
                    length: 2,
                },
            ],
            globals: vec![Global {
                name: "samples".into(),
                value_type: I32,
                value: literal_i32(7),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "first_sample".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: index(name("samples"), 0),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        bind_as(
                            "samples",
                            Some(array_type),
                            Expression::new(ExpressionKind::Zero(array_type), Span::EMPTY),
                        ),
                        bind_as(
                            "clos",
                            Some(fn_type),
                            closure("first_sample", &[("samples", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };

        assert!(program.rename_global("samples", "samples__0"));
        assert_eq!(program.globals[0].name, "samples__0");
        let first_sample = &program.functions[0];
        assert_eq!(first_sample.parameters.len(), 1);
        assert_eq!(first_sample.parameters[0].name, "samples");
        assert_eq!(first_sample.parameters[0].value_type, array_type);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_lifts_copyable_nested_array_capture() {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let nested_type = ValueType::Aggregate(TypeId(2));
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Immutable,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Array {
                    element: I32,
                    length: 2,
                },
                TypeDefinition::Array {
                    element: ValueType::Aggregate(TypeId(1)),
                    length: 2,
                },
            ],
            globals: vec![Global {
                name: "samples".into(),
                value_type: I32,
                value: literal_i32(7),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "sample".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: index(index(name("samples"), 0), 1),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        bind_as(
                            "samples",
                            Some(nested_type),
                            Expression::new(ExpressionKind::Zero(nested_type), Span::EMPTY),
                        ),
                        bind_as(
                            "clos",
                            Some(fn_type),
                            closure("sample", &[("samples", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };

        assert!(program.rename_global("samples", "samples__0"));
        assert_eq!(program.globals[0].name, "samples__0");
        let sample = &program.functions[0];
        assert_eq!(sample.parameters.len(), 1);
        assert_eq!(sample.parameters[0].name, "samples");
        assert_eq!(sample.parameters[0].value_type, nested_type);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_skips_list_capture() {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let list_type = ValueType::Reference(TypeId(1));
        let list = |value: i32| {
            Expression::new(
                ExpressionKind::Sequence {
                    value_type: list_type,
                    elements: vec![literal_i32(value)],
                },
                Span::EMPTY,
            )
        };
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Immutable,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::List { element: I32 },
            ],
            globals: vec![Global {
                name: "samples".into(),
                value_type: list_type,
                value: list(7),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "sample_count".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Length {
                                value: Box::new(name("samples")),
                                value_type: I32,
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        bind_as("samples", Some(list_type), list(7)),
                        bind_as(
                            "clos",
                            Some(fn_type),
                            closure("sample_count", &[("samples", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "samples".into(),
            GlobalMeta {
                init_order: GlobalInit::Runtime { priority: 0 },
                ..GlobalMeta::default()
            },
        );

        assert!(
            !program.rename_global("samples", "samples__0"),
            "a list reference capture must not be lifted by value"
        );
        assert_eq!(program.globals[0].name, "samples");
        let sample_count = &program.functions[0];
        assert_eq!(sample_count.parameters.len(), 0);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_types_comparison_capture_as_boolean() {
        let mut program = Program {
            types: vec![function_type()],
            globals: vec![Global {
                name: "flag".into(),
                value_type: ValueType::Boolean,
                value: boolean(false),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                function(
                    "use_flag",
                    vec![Parameter::new("y", I32, Span::EMPTY)],
                    vec![Statement::If {
                        condition: name("flag"),
                        then_body: vec![Statement::Return { value: name("y") }],
                        else_body: vec![Statement::Return {
                            value: literal_i32(0),
                        }],
                    }],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind_as("a", Some(I32), literal_i32(3)),
                        bind_as("b", Some(I32), literal_i32(5)),
                        bind_as("flag", None, less("a", "b")),
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure("use_flag", &[("flag", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: call("clos", 1),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        program.rename_global("flag", "flag__0");

        assert_eq!(program.globals[0].name, "flag__0");
        assert_eq!(program.functions[0].parameters.len(), 2);
        assert_eq!(program.functions[0].parameters[0].name, "flag");
        assert_eq!(
            program.functions[0].parameters[0].value_type,
            ValueType::Boolean
        );
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_lifts_second_capture_after_first_lift() {
        let mut program = Program {
            types: vec![function_type()],
            globals: vec![
                global_x(),
                Global {
                    name: "y".into(),
                    value_type: I32,
                    value: literal_i32(200),
                    span: Span::EMPTY,
                    constant: false,
                },
            ],
            functions: vec![
                function(
                    "sum_xy",
                    vec![Parameter::new("z", I32, Span::EMPTY)],
                    vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(add("x", "y")),
                                right: Box::new(name("z")),
                            },
                            Span::EMPTY,
                        ),
                    }],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind_as("x", Some(I32), literal_i32(15)),
                        bind_as("y", Some(I32), literal_i32(7)),
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure(
                                "sum_xy",
                                &[("x", CaptureMode::ByValue), ("y", CaptureMode::ByValue)],
                            ),
                        ),
                        Statement::Return {
                            value: call("clos", 5),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        assert!(program.rename_global("x", "x__0"));
        let global_names = |program: &Program| -> Vec<String> {
            program
                .globals
                .iter()
                .map(|global| global.name.clone())
                .collect()
        };
        assert_eq!(global_names(&program), ["x__0", "y"]);
        let parameter_names = |program: &Program| -> Vec<String> {
            program.functions[0]
                .parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect()
        };
        assert_eq!(parameter_names(&program), ["x", "y", "z"]);

        assert!(
            program.rename_global("y", "y__0"),
            "a second captured local must be renameable after the first capture was lifted"
        );
        assert_eq!(global_names(&program), ["x__0", "y__0"]);
        assert_eq!(parameter_names(&program), ["x", "y", "z"]);
        let Statement::Let { value, .. } = &program.functions[1].body[2] else {
            panic!("expected closure binding");
        };
        let captured: Vec<&str> = closure_captures(value)
            .iter()
            .map(|capture| capture.name.as_str())
            .collect();
        assert_eq!(captured, ["x", "y"]);
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    fn call_result(name: &str) -> Expression {
        Expression::new(
            ExpressionKind::Call {
                function: name.into(),
                arguments: Vec::new(),
            },
            Span::EMPTY,
        )
    }

    fn vector_zero() -> Expression {
        Expression::new(ExpressionKind::Zero(U32X4), Span::EMPTY)
    }

    #[test]
    fn rename_global_types_comparison_with_call_result_as_vector() {
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: Vec::new(),
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "mask".into(),
                value_type: U32X4,
                value: vector_zero(),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "make_vec".into(),
                    parameters: Vec::new(),
                    return_type: U32X4,
                    body: vec![Statement::Return {
                        value: vector_zero(),
                    }],
                    span: Span::EMPTY,
                },
                function(
                    "use_mask",
                    vec![],
                    vec![Statement::Return {
                        value: literal_i32(0),
                    }],
                ),
                function(
                    "run",
                    vec![],
                    vec![
                        bind_as("v", Some(U32X4), vector_zero()),
                        bind_as(
                            "mask",
                            None,
                            Expression::new(
                                ExpressionKind::Binary {
                                    op: BinaryOp::Less,
                                    left: Box::new(call_result("make_vec")),
                                    right: Box::new(name("v")),
                                },
                                Span::EMPTY,
                            ),
                        ),
                        bind_as(
                            "clos",
                            Some(FN_TYPE),
                            closure("use_mask", &[("mask", CaptureMode::ByValue)]),
                        ),
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(name("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                ),
            ],
            ..Program::default()
        };

        assert!(program.rename_global("mask", "mask__0"));
        assert_eq!(program.globals[0].name, "mask__0");
        let use_mask = program
            .functions
            .iter()
            .find(|function| function.name == "use_mask")
            .expect("use_mask exists");
        assert_eq!(use_mask.parameters.len(), 1);
        assert_eq!(use_mask.parameters[0].name, "mask");
        assert_eq!(
            use_mask.parameters[0].value_type, U32X4,
            "a vector comparison through a call result stays a vector"
        );
        assert!(
            program.check().is_ok(),
            "program must check: {:?}",
            program.check()
        );
    }

    #[test]
    fn rename_global_allows_already_lifted_exported_target() {
        for (protected, exported) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut program = Program {
                types: vec![function_type()],
                globals: vec![global_x()],
                functions: vec![
                    function(
                        "add_x",
                        vec![
                            Parameter::new("x", I32, Span::EMPTY),
                            Parameter::new("y", I32, Span::EMPTY),
                        ],
                        vec![Statement::Return {
                            value: add("x", "y"),
                        }],
                    ),
                    function(
                        "run",
                        vec![],
                        vec![
                            bind("x", literal_i32(15)),
                            bind_as(
                                "clos",
                                Some(FN_TYPE),
                                closure("add_x", &[("x", CaptureMode::ByValue)]),
                            ),
                            Statement::Return {
                                value: call("clos", 5),
                            },
                        ],
                    ),
                ],
                ..Program::default()
            };
            if exported {
                program.claims.exported.insert("add_x".into());
            }
            let protected: HashSet<String> = if protected {
                ["add_x".to_string()].into_iter().collect()
            } else {
                HashSet::new()
            };
            assert!(
                program.rename_global_protecting("x", "x__0", &protected),
                "protected={protected:?} exported={exported} already-lifted target must rename"
            );
            assert_eq!(program.globals[0].name, "x__0");
            let parameters: Vec<&str> = program.functions[0]
                .parameters
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect();
            assert_eq!(
                parameters,
                ["x", "y"],
                "an already-lifted target must keep its signature"
            );
            let Statement::Let { value, .. } = &program.functions[1].body[1] else {
                panic!("expected closure binding");
            };
            assert_eq!(closure_captures(value)[0].name, "x");
            assert!(
                program.check().is_ok(),
                "program must check: {:?}",
                program.check()
            );
        }
    }

    #[test]
    fn bound_names_includes_interface_method_function_names() {
        let program = Program {
            types: vec![TypeDefinition::Interface {
                name: "Reader".into(),
                methods: vec![InterfaceMethod {
                    name: "read".into(),
                    function: "helper__0".into(),
                    parameters: vec![Parameter::new("receiver", I32, Span::EMPTY)],
                    return_type: I32,
                }],
                span: Span::EMPTY,
            }],
            functions: vec![function("helper", vec![], vec![])],
            ..Program::default()
        };

        let names = program.bound_names();
        assert!(
            names.contains("helper__0"),
            "bound_names must include interface method function names: {names:?}"
        );

        let mut taken = names;
        let mut candidate = format!("helper__{}", 0);
        let mut suffix = 0usize;
        while !taken.insert(candidate.clone()) {
            suffix += 1;
            candidate = format!("helper__0_{suffix}");
        }
        assert_eq!(
            candidate, "helper__0_1",
            "a unit-qualified name must skip the interface method function name"
        );
    }
}
