//! Calls: overloads chosen, templates deduced, arguments passed as the
//! called function's parameters take them, and results received.

use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{Expression, ExpressionKind as K, Statement, ValueType};

use super::body::Result;
use super::body::{RESULT, THIS};
use super::conversions::{address_of_binding, name};
use super::{Body, Init, LowerError, Lvalue, Operand};
use crate::sema::{Category, Context, EntityId, EntityKind, Env, FunctionKind, Type, TypeId};
use crate::syntax::{Operator, TypeName};

impl Body<'_, '_> {
    /// The type and category overload resolution sees for an operand.
    pub(crate) fn typed(&mut self, op: &Operand, at: usize) -> Result<(TypeId, Category)> {
        match op {
            Operand::Value(_, t) => Ok((*t, Category::PRValue)),
            Operand::Object(_, t, c) => Ok((*t, *c)),
            // A function's name: the candidates, which the parameter's
            // type chooses among. A template named with its arguments as
            // written is the one function they name, whose type is a
            // pointer to the specialization: `apply(compare<int>)` passes
            // it as the pointer the parameter takes, as `&compare<int>`
            // would.
            Operand::Overload {
                candidates,
                explicit,
                object: None,
                ..
            } => {
                if let Some(explicit) = explicit
                    && let [f] = candidates.as_slice()
                    && let Some(env) = self.p.sema.bind_explicit(*f, &explicit[..])
                    && let Some(t) = self.p.sema.function_type_of(*f, env)
                {
                    let pointer = self.p.sema.intern(Type::Pointer(t));
                    return Ok((pointer, Category::PRValue));
                }
                let t = self
                    .p
                    .sema
                    .intern(Type::Overloaded(Rc::from(candidates.as_slice())));
                Ok((t, Category::PRValue))
            }
            Operand::Overload { .. } => {
                Err(self.unsupported(at, "a function passed as an argument"))
            }
            Operand::Type(_) => Err(LowerError::at(at, "a type where a value is expected")),
            Operand::Braced(_, t) => Ok((*t, Category::PRValue)),
        }
    }

    /// A call of the functions an operand names.
    pub(crate) fn call(
        &mut self,
        callee: Operand,
        args: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let Operand::Overload {
            mut candidates,
            explicit,
            name: unqualified,
            object,
        } = callee
        else {
            // A pointer to a function, or a function it points to.
            if let Some((address, function)) = self.called_address(callee, at)? {
                return self.call_address(address, function, args, at, out);
            }
            return Err(LowerError::at(
                at,
                "a call of something that is not a function",
            ));
        };
        let mut typed = vec![];
        for a in &args {
            typed.push(self.typed(a, at)?);
        }
        if let Some(n) = &unqualified
            && object.is_none()
        {
            for f in self.p.sema.adl(n, &typed, None, None) {
                if !candidates.contains(&f) {
                    candidates.push(f);
                }
            }
        }
        if candidates.is_empty()
            && object.is_none()
            && let Some(n) = &unqualified
            && (n.starts_with("__builtin_")
                || n.starts_with("__c11_atomic_")
                || n.starts_with("__atomic_"))
            && let Some(op) = self.builtin_call(n, args.clone(), at, out)?
        {
            return Ok(op);
        }
        let nulls: Vec<bool> = args
            .iter()
            .map(|a| is_null_pointer_constant(a, &self.p.sema.tokens))
            .collect();
        let chosen =
            self.p
                .sema
                .choose_with_nulls(&candidates, explicit.as_deref(), &typed, &nulls);
        let Ok((f, _, env)) = chosen else {
            // The global `operator new` and `operator delete` are declared
            // in every translation unit, whether or not `<new>` is.
            if let Some(&c) = candidates.first()
                && self.is_allocation_function(c)
            {
                let new = is_new(&self.p.sema.entity(c).name);
                return self.allocation_call(new, args, at, out);
            }
            let spelled = candidates
                .first()
                .map(|c| self.p.sema.qualified_spelling(*c))
                .unwrap_or_default();
            let given: Vec<String> = typed
                .iter()
                .map(|(t, _)| self.p.sema.spelling(*t))
                .collect();
            let given = given.join(", ");
            return Err(LowerError::at(
                at,
                format!(
                    "no `{spelled}` of {} takes these arguments ({given})",
                    candidates.len()
                ),
            ));
        };
        let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone() else {
            return Err(LowerError::at(
                at,
                "a call of something that is not a function",
            ));
        };
        let this = if func.kind == FunctionKind::Method && !func.is_static {
            let (address, class) = match object {
                Some((place, class)) => (self.address(&place), class),
                None => self.implicit_object(f, at)?,
            };
            Some(self.adjusted_this(address, class, f, at)?)
        } else {
            None
        };
        // A call through a qualified name runs the function named; another
        // runs the object's final overrider.
        let dynamic = this.is_some() && unqualified.is_some() && self.is_virtual(f);
        self.invoke(f, env, this, args, dynamic, at, out)
    }

    /// Whether `f` is a static member function.
    fn is_static_function(&self, f: EntityId) -> bool {
        matches!(&self.p.sema.entity(f).kind, EntityKind::Function(func) if func.is_static)
    }
}

/// Whether an operand is an integer literal `0` (a C/C++ null pointer constant).
pub(crate) fn is_null_pointer_constant(op: &Operand, tokens: &[crate::Token]) -> bool {
    matches!(
        op,
        Operand::Value(e, _)
            if matches!(
                &e.kind,
                K::Literal(uast_semantic::Literal::Fixed { value, .. }) if value == "0"
            ) && e.span.end == e.span.start + 1
                && tokens
                    .get(e.span.start as usize)
                    .is_some_and(|t| t.kind == crate::TokenKind::Number)
    )
}

impl Body<'_, '_> {
    /// The address of the object `f`, a member of a class `class` derives
    /// from, runs on.
    pub(crate) fn adjusted_this(
        &mut self,
        address: Expression,
        class: TypeId,
        f: EntityId,
        at: usize,
    ) -> Result<Expression> {
        let Some(owner) = self.p.sema.entity(f).parent else {
            return Ok(address);
        };
        let owner_type = self.p.sema.type_of_entity(owner);
        match self.base_path(class, owner_type) {
            Some(path) => self.base_address(address, path, at),
            None => Ok(address),
        }
    }

    /// A call of `f` chosen for `env`, on the object at `this`; when
    /// `dynamic`, of the final overrider of virtual function `f` in the
    /// object's class.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn invoke(
        &mut self,
        f: EntityId,
        env: Option<Rc<Env>>,
        this: Option<Expression>,
        args: Vec<Operand>,
        dynamic: bool,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.invoke_as(f, env, this, args, dynamic, None, at, out)
    }

    /// A call as `invoke` makes it, of the function named `named` in
    /// place of `f` when given: one taking the arguments `f` takes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn invoke_as(
        &mut self,
        f: EntityId,
        env: Option<Rc<Env>>,
        this: Option<Expression>,
        args: Vec<Operand>,
        dynamic: bool,
        named: Option<String>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        // A special member function defined `= default`, here or in
        // another unit: the one the class has without one written.
        if !dynamic
            && named.is_none()
            && self.p.sema.with_body(f).is_none()
            && let Some((class, kind)) = self.defaulted_special(f)
        {
            let named = self.p.implicit(class, kind);
            return self.invoke_as(f, env, this, args, false, Some(named), at, out);
        }
        // A function declared here and defined in another unit linked
        // with this one is that unit's.
        let defined_here = dynamic || named.is_some() || self.p.sema.with_body(f).is_some();
        // libc++'s `__libcpp_verbose_abort`, defined in its library as a
        // variadic C++ function: it writes its message to standard error,
        // then aborts. Handle it before cross-unit linking so linking
        // `verbose_abort.cpp` does not turn it into an unsupported variadic
        // C++ call.
        if !defined_here && self.p.sema.qualified_spelling(f) == "std::__libcpp_verbose_abort" {
            let call = self.c_library("abort", &[], ValueType::Unit, vec![], at);
            out.push(Statement::Evaluate { value: call });
            let void = self.void_type();
            return Ok(Operand::Value(
                Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
                void,
            ));
        }
        let linked = if defined_here {
            None
        } else {
            self.p.linked_function_with(f, env.as_deref())?
        };
        let has_this = this.is_some();
        // A C function declared and not defined is the host's: the C
        // library, which the evaluator's hooks run. A C++ function declared
        // and not defined here is another file's: it is declared as the
        // system's and merged with its definition when the units are.
        let (def, external, declared_cpp) = match self.p.sema.with_body(f) {
            _ if dynamic => (f, false, false),
            None if named.is_some() => (f, false, false),
            Some(def) => (def, false, false),
            None if linked.is_some() => (f, false, false),
            None if self.is_allocation_function(f) => {
                let new = is_new(&self.p.sema.entity(f).name);
                return self.allocation_call(new, args, at, out);
            }
            None if self.c_linkage(f) || self.c_asm_label(f).is_some() => (f, true, false),
            // A function Rust defines for a cxx bridge: the one lowered
            // from the bridge's file, which whatever runs the program
            // gives the name it is declared under.
            None if self.bridge_target(f).is_some() => (f, true, false),
            None => (f, true, true),
        };
        let env = self.definition_env(f, def, env);
        let callee = Context::new(def, env.clone());
        let EntityKind::Function(func) = self.p.sema.entity(def).kind.clone() else {
            return Err(LowerError::at(
                at,
                "a call of something that is not a function",
            ));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        if ft.variadic && !external {
            return Err(self.unsupported(at, "a call of a variadic function defined in C++"));
        }
        let function = if let Some(named) = named {
            named
        } else if dynamic {
            self.p.dispatcher(f, false)
        } else if let Some(name) = linked.clone() {
            name
        } else if declared_cpp {
            self.unresolved_declaration(f, &ft, &callee, has_this, at)?
        } else if external {
            self.external(def, &ft, &callee, at)?
        } else {
            self.p.function(def, env.clone())?
        };
        let mut arguments = vec![];
        if let Some(this) = this {
            arguments.push(this);
        }
        let returns = match func.kind {
            FunctionKind::Constructor | FunctionKind::Destructor => None,
            _ => {
                let t = self.p.sema.result_type(def, &ft.result, &callee);
                if t == self.p.sema.pending_result() && !dynamic && !external && linked.is_none() {
                    Some(self.p.deduce_result(def, env.clone(), at)?)
                } else {
                    Some(t)
                }
            }
        };
        // A class result is built in a temporary the caller makes.
        let mut result_object = None;
        if let Some(r) = returns
            && self.p.is_class(r)
        {
            let storage = self.p.storage(r, at)?;
            let b = self.temporary();
            out.push(Statement::Let {
                name: b.clone(),
                value_type: Some(storage),
                value: Expression::new(K::Zero(storage), Span::EMPTY),
                span: self.span(at),
            });
            arguments.push(address_of_binding(&b));
            result_object = Some((b, r));
        }
        let expanded = self.expanded_parameters(&ft.parameters, &callee);
        if args.len() > expanded.len() && !ft.variadic {
            return Err(LowerError::at(
                at,
                "more arguments than the function has parameters",
            ));
        }
        let mut args = args.into_iter();
        for (pt, i, _) in expanded {
            let parameter = &ft.parameters[i];
            let a = match args.next() {
                Some(a) => a,
                None => {
                    let default = parameter.default.clone().ok_or_else(|| {
                        LowerError::at(at, "fewer arguments than the function has parameters")
                    })?;
                    self.default_argument(default, callee.clone(), at, out)?
                }
            };
            let e = self.argument(a, pt, at, out)?;
            arguments.push(e);
        }
        // What a C function's `...` takes, each promoted as C promotes it.
        for a in args {
            let t = self.vararg_type(&a, at)?;
            let e = self.argument(a, t, at, out)?;
            arguments.push(e);
        }
        let call = Expression::new(
            K::Call {
                function,
                arguments,
            },
            self.span(at),
        );
        let void = self.void_type();
        let Some(r) = returns else {
            out.push(Statement::Evaluate { value: call });
            return Ok(Operand::Value(
                Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
                void,
            ));
        };
        if let Some((b, t)) = result_object {
            out.push(Statement::Evaluate { value: call });
            self.temporary_made(address_of_binding(&b), t);
            return Ok(Operand::Object(
                Lvalue::Memory(address_of_binding(&b)),
                t,
                Category::PRValue,
            ));
        }
        if self.p.is_void(r) {
            out.push(Statement::Evaluate { value: call });
            return Ok(Operand::Value(
                Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
                void,
            ));
        }
        let c = self.p.sema.canonical(r);
        let t = self.temporary();
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(referee) | Type::RValueReference(referee) => {
                let category = if matches!(self.p.sema.ty(c), Type::LValueReference(_)) {
                    Category::LValue
                } else {
                    Category::XValue
                };
                out.push(Statement::Let {
                    name: t.clone(),
                    value_type: Some(ValueType::Pointer),
                    value: call,
                    span: self.span(at),
                });
                Ok(Operand::Object(Lvalue::Memory(name(&t)), referee, category))
            }
            _ => {
                let vt = self.scalar_of(r, at)?;
                out.push(Statement::Let {
                    name: t.clone(),
                    value_type: Some(vt),
                    value: call,
                    span: self.span(at),
                });
                let bare = self.bare(r);
                Ok(Operand::Value(name(&t), bare))
            }
        }
    }

    /// Declares `f`, a function this unit declares and no unit linked with
    /// it defines, as one the system defines: the signature and name the
    /// unit that defines it would lower, so merging the units reconciles
    /// the declaration with the definition.
    fn unresolved_declaration(
        &mut self,
        f: EntityId,
        ft: &crate::syntax::FunctionType,
        callee: &Context,
        has_this: bool,
        at: usize,
    ) -> Result<String> {
        let key = (self.p.unit, f);
        if let Some(name) = self.p.unresolved_declarations.get(&key) {
            return Ok(name.clone());
        }
        // The linkage key names the function by its spelling and signature,
        // including parameter qualifiers, so merging units can match this
        // declaration with its definition whatever fresh name each gave it.
        let linkage_key = self.p.function_linkage(f);
        let spelling = self.p.sema.qualified_spelling(f);
        let name = self.p.fresh(&spelling);
        if self.p.program.declarations.iter().any(|d| d.name == name) {
            if let Some(linkage_key) = linkage_key {
                self.p
                    .program
                    .declaration_meta
                    .entry(name.clone())
                    .or_default()
                    .linkage_key = Some(linkage_key);
            }
            self.p.unresolved_declarations.insert(key, name.clone());
            return Ok(name);
        }
        let mut parameters = vec![];
        if has_this {
            parameters.push(uast_semantic::Parameter::new(
                THIS,
                ValueType::Pointer,
                Span::EMPTY,
            ));
        }
        let result = self.p.sema.resolve_type(&ft.result, callee);
        let returns_object = self.p.is_class(result);
        if returns_object {
            parameters.push(uast_semantic::Parameter::new(
                RESULT,
                ValueType::Pointer,
                Span::EMPTY,
            ));
        }
        for (i, parameter) in ft.parameters.iter().enumerate() {
            let pt = self.p.sema.resolve_type(&parameter.ty, callee);
            let (_ty, _storage, value_type) = self.parameter_kind(pt, at)?;
            parameters.push(uast_semantic::Parameter::new(
                format!("p{i}"),
                value_type,
                Span::EMPTY,
            ));
        }
        let return_type = if self.p.is_void(result) || returns_object {
            ValueType::Unit
        } else {
            let c = self.p.sema.canonical(result);
            match self.p.sema.ty(c) {
                Type::LValueReference(_) | Type::RValueReference(_) => ValueType::Pointer,
                _ => self.scalar_of(result, at)?,
            }
        };
        let kind = if ft.variadic {
            uast_semantic::DeclarationKind::VariadicFunction
        } else {
            uast_semantic::DeclarationKind::Function
        };
        self.p
            .program
            .declarations
            .push(uast_semantic::Declaration {
                name: name.clone(),
                parameters,
                return_type,
                span: self.span(at),
                kind,
            });
        if let Some(linkage_key) = linkage_key {
            self.p
                .program
                .declaration_meta
                .entry(name.clone())
                .or_default()
                .linkage_key = Some(linkage_key);
        }
        self.p.unresolved_declarations.insert(key, name.clone());
        Ok(name)
    }

    /// The template arguments of `def`, the declaration defining the `f`
    /// chosen for `env`: a template defined in another declaration than
    /// the one chosen, the definition's parameters standing for the same
    /// arguments.
    pub(crate) fn definition_env(
        &mut self,
        f: EntityId,
        def: EntityId,
        env: Option<Rc<Env>>,
    ) -> Option<Rc<Env>> {
        let env = env.or_else(|| self.p.sema.env_of(def));
        if def != f
            && let (Some(chosen), Some(defined)) = (
                self.p.sema.parameters_of(f).map(<[_]>::to_vec),
                self.p.sema.parameters_of(def).map(<[_]>::to_vec),
            )
            && let Some(given) = env.clone()
        {
            let mut e = (*given).clone();
            for (c, d) in chosen.iter().zip(defined.iter()) {
                if let Some(a) = given.get(*c).cloned() {
                    e.bindings.insert(*d, a);
                }
            }
            return Some(Rc::new(e));
        }
        env
    }

    /// Whether `f` is a non-static member function, which an operator's
    /// unqualified lookup inside its class finds but which is called only
    /// on an object.
    fn is_member_function(&self, f: EntityId) -> bool {
        let EntityKind::Function(func) = &self.p.sema.entity(f).kind else {
            return false;
        };
        !func.is_static
            && self
                .p
                .sema
                .entity(f)
                .parent
                .is_some_and(|p| matches!(self.p.sema.entity(p).kind, EntityKind::Record(_)))
    }

    /// Whether `f` is one of the global allocation functions, `operator
    /// new` and `operator delete` and their array forms, which the
    /// library defines outside its headers: `malloc` and `free` run them.
    fn is_allocation_function(&self, f: EntityId) -> bool {
        let entity = self.p.sema.entity(f);
        entity.parent.is_none_or(|p| {
            p == EntityId::UNIT || matches!(self.p.sema.entity(p).kind, EntityKind::Linkage(_))
        }) && matches!(
            Operator::from_function_name(&entity.name),
            Some(Operator::New | Operator::NewArray | Operator::Delete | Operator::DeleteArray)
        )
    }

    /// A call of a global allocation function: its size or pointer
    /// passed to `malloc` or `free`, the other arguments (an alignment, a
    /// size, `nothrow`) computed and left.
    pub(crate) fn allocation_call(
        &mut self,
        new: bool,
        args: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let mut args = args.into_iter();
        let first = args
            .next()
            .ok_or_else(|| LowerError::at(at, "an allocation function called with nothing"))?;
        let size_t = self.builtin(crate::sema::Builtin::UnsignedLong);
        let void = self.void_type();
        let void_pointer = self.p.sema.intern(Type::Pointer(void));
        if new {
            let size = self.value_as(first, size_t, at, out)?;
            let call = self.c_library(
                "malloc",
                &[super::conversions::address_integer()],
                ValueType::Pointer,
                vec![size],
                at,
            );
            let block = self.kept(call, ValueType::Pointer, out);
            Ok(Operand::Value(block, void_pointer))
        } else {
            let pointer = self.value_as(first, void_pointer, at, out)?;
            let call = self.c_library(
                "free",
                &[ValueType::Pointer],
                ValueType::Unit,
                vec![pointer],
                at,
            );
            out.push(Statement::Evaluate { value: call });
            Ok(Operand::Value(
                Expression::new(K::Literal(uast_semantic::Literal::Unit), Span::EMPTY),
                void,
            ))
        }
    }

    /// Whether `f` is declared in an `extern "C"` block or declaration.
    /// The [`BridgeTarget::symbol`](uast_semantic::bridge::BridgeTarget::symbol)
    /// of `f` when it is a function Rust defines for a cxx bridge.
    fn bridge_target(&self, f: EntityId) -> Option<String> {
        self.p
            .sema
            .entity(f)
            .attributes
            .iter()
            .find(|a| a.namespace.as_deref() == Some(crate::parser::BRIDGE_TARGET))
            .map(|a| a.name.to_string())
    }

    fn c_linkage(&self, f: EntityId) -> bool {
        self.p.sema.c_linkage(f)
    }

    /// The unmangled C `asm("...")` symbol label of namespace-scope
    /// declaration `f` or any matching same-signature redeclaration in the
    /// same namespace (as glibc's `<string.h>` and `<wchar.h>` write for their
    /// `extern "C++"` overloads of `strrchr`, `memchr`, etc.).
    fn c_asm_label(&mut self, f: EntityId) -> Option<String> {
        let asm_of = |sema: &crate::sema::Sema, e: EntityId| -> Option<String> {
            let entity = sema.entity(e);
            let at_ns = entity.parent.is_some_and(|p| {
                matches!(
                    sema.entity(p).kind,
                    EntityKind::Namespace { .. } | EntityKind::Unit | EntityKind::Linkage(_)
                )
            });
            if !at_ns {
                return None;
            }
            match &entity.kind {
                EntityKind::Function(func) => func
                    .asm_label
                    .as_deref()
                    .filter(|s| !s.is_empty() && !s.starts_with("_Z") && !s.starts_with('?'))
                    .map(str::to_string),
                _ => None,
            }
        };
        if let Some(label) = asm_of(self.p.sema, f) {
            return Some(label);
        }
        let sig = self.p.sema.signature(f)?;
        for g in self.p.namespace_redeclarations(f) {
            if let Some(label) = asm_of(self.p.sema, g)
                && self.p.sema.signature(g).as_ref() == Some(&sig)
            {
                return Some(label);
            }
        }
        None
    }

    /// The name a call of the C function `f`, of type `ft`, uses: its bridge
    /// target, its explicit C `asm("...")` alias (excluding glibc's internal
    /// `__isoc*` versioned redirects), or its own identifier, declared in the
    /// program once.
    fn external(
        &mut self,
        f: EntityId,
        ft: &crate::syntax::FunctionType,
        callee: &Context,
        at: usize,
    ) -> Result<String> {
        let name = self
            .bridge_target(f)
            .or_else(|| self.c_asm_label(f).filter(|s| !s.starts_with("__isoc")))
            .unwrap_or_else(|| self.p.sema.entity(f).name.to_string());
        if self.p.program.declarations.iter().any(|d| d.name == name) {
            return Ok(name);
        }
        let mut parameters = vec![];
        for (i, parameter) in ft.parameters.iter().enumerate() {
            let pt = self.p.sema.resolve_type(&parameter.ty, callee);
            let value_type = self.passed_as(pt, at)?;
            parameters.push(uast_semantic::Parameter::new(
                format!("p{i}"),
                value_type,
                Span::EMPTY,
            ));
        }
        let result = self.p.sema.resolve_type(&ft.result, callee);
        let return_type = if self.p.is_void(result) {
            ValueType::Unit
        } else if self.p.is_class(result) {
            return Err(self.unsupported(at, "a C function returning a structure"));
        } else {
            self.passed_as(result, at)?
        };
        let kind = if ft.variadic {
            uast_semantic::DeclarationKind::VariadicFunction
        } else {
            uast_semantic::DeclarationKind::Function
        };
        if !self.p.reserved_externals.contains(&name) && !self.p.names.insert(name.clone()) {
            self.p.collided_externals.insert(name.clone());
        }
        self.p
            .program
            .declarations
            .push(uast_semantic::Declaration {
                name: name.clone(),
                parameters,
                return_type,
                span: self.span(at),
                kind,
            });
        Ok(name)
    }

    /// The type an argument of type `a` to a C function's `...` is passed
    /// as: an array as a pointer to its first element, `float` as
    /// `double`, a small integer or enumeration promoted.
    pub(crate) fn vararg_type(&mut self, a: &Operand, at: usize) -> Result<TypeId> {
        let t = match a {
            Operand::Value(_, t) | Operand::Object(_, t, _) => *t,
            _ => return Err(self.unsupported(at, "a function or type passed to `...`")),
        };
        if self.p.is_class(t) {
            return Err(self.unsupported(at, "a class passed to `...`"));
        }
        let b = self.bare(t);
        Ok(match self.p.sema.ty(b).clone() {
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                self.p.sema.intern(Type::Pointer(element))
            }
            Type::Builtin(crate::sema::Builtin::Float) => {
                self.builtin(crate::sema::Builtin::Double)
            }
            _ => self.p.sema.promote(b),
        })
    }

    /// The value type a C function's parameter or result of type `t` is.
    fn passed_as(&mut self, t: TypeId, at: usize) -> Result<ValueType> {
        let c = self.p.sema.canonical(t);
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(_)
            | Type::RValueReference(_)
            | Type::ConstantArray { .. }
            | Type::IncompleteArray(_) => Ok(ValueType::Pointer),
            _ if self.p.is_class(t) => Err(self.unsupported(at, "a structure passed to C")),
            _ => self.scalar_of(t, at),
        }
    }

    /// An argument as a parameter of type `pt` takes it.
    pub(crate) fn argument(
        &mut self,
        a: Operand,
        pt: TypeId,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Expression> {
        let a = match a {
            Operand::Braced(items, _) => self.list_argument(items, pt, at, out)?,
            // A function's name, for a pointer or reference to a function:
            // the address of the one of its type.
            Operand::Overload {
                candidates,
                explicit,
                object: None,
                ..
            } if self.p.sema.function_target(pt).is_some() => {
                let (address, _) = self
                    .overload_for(&candidates, explicit.as_deref(), pt, at)?
                    .expect("a function target");
                return Ok(address);
            }
            a => a,
        };
        let c = self.p.sema.canonical(pt);
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(r) | Type::RValueReference(r) => {
                self.bind_reference(a, r, at, out)
            }
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                let p = self.p.sema.intern(Type::Pointer(element));
                self.value_as(a, p, at, out)
            }
            _ if self.p.is_class(pt) => {
                let copy = self.temporary_object(pt, Init::Operand(a, at), at, out)?;
                match copy {
                    Operand::Object(place, _, _) => Ok(self.address(&place)),
                    _ => unreachable!("a temporary is an object"),
                }
            }
            _ => self.value_as(a, pt, at, out),
        }
    }

    /// A default argument, read where the function is declared, for the
    /// call at `at`: the call is where a source-location builtin in it
    /// (`__builtin_LINE()`) is read for, the outermost call where a
    /// default argument uses another.
    fn default_argument(
        &mut self,
        tokens: crate::syntax::Tokens,
        ctx: Context,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        let saved_site = self.call_site;
        if self.call_site.is_none() {
            // Where the call's expression begins, its callee's first token.
            let begin = self.call_begin.filter(|b| *b <= at).unwrap_or(at);
            self.call_site = Some((begin, self.ctx.scope));
        }
        let saved_ctx = std::mem::replace(&mut self.ctx, ctx);
        let saved_scopes = std::mem::replace(&mut self.scopes, vec![super::Scope::default()]);
        let saved_this = self.this.take();
        let r = self.operand_in(tokens, out);
        self.ctx = saved_ctx;
        self.scopes = saved_scopes;
        self.this = saved_this;
        self.call_site = saved_site;
        r
    }

    /// An operator applied to operands of class type: the operator
    /// function chosen among the first operand's members, then among the
    /// functions lookup and argument-dependent lookup find; failing those,
    /// as C++20 rewrites it, `a != b` as `!(a == b)` and `a == b` as
    /// `b == a`.
    pub(crate) fn overloaded(
        &mut self,
        function: Operator,
        operands: Vec<Operand>,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        self.overloaded_with(function, operands, &[], at, out)
    }

    /// [`overloaded`](Self::overloaded), with values read from scalar
    /// operands before later operands' effects: what a parameter taking
    /// the operand by value is given, where one taking it by reference is
    /// given the object.
    pub(crate) fn overloaded_with(
        &mut self,
        function: Operator,
        operands: Vec<Operand>,
        read: &[Option<Operand>],
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Operand> {
        if let Some(r) = self.try_overloaded(function, operands.clone(), read, at, out)? {
            return Ok(r);
        }
        if matches!(function, Operator::EqualEqual | Operator::ExclaimEqual) && operands.len() == 2
        {
            let reversed = vec![operands[1].clone(), operands[0].clone()];
            let read_reversed: Vec<Option<Operand>> = match read {
                [a, b] => vec![b.clone(), a.clone()],
                [a] => vec![None, a.clone()],
                _ => vec![],
            };
            let mut equal =
                self.try_overloaded(Operator::EqualEqual, reversed, &read_reversed, at, out)?;
            if function == Operator::ExclaimEqual && equal.is_none() {
                equal =
                    self.try_overloaded(Operator::EqualEqual, operands.clone(), read, at, out)?;
            }
            if let Some(equal) = equal {
                if function == Operator::EqualEqual {
                    return Ok(equal);
                }
                let e = self.truth(equal, at, out)?;
                let bool_ = self.builtin(crate::sema::Builtin::Bool);
                return Ok(Operand::Value(
                    Expression::new(
                        K::Unary {
                            op: uast_semantic::UnaryOp::Not,
                            operand: Box::new(e),
                        },
                        Span::EMPTY,
                    ),
                    bool_,
                ));
            }
        }
        // C++20 rewrites `a < b` as `(a <=> b) < 0`, or `0 < (b <=> a)`.
        if let Some(op) = function.binary().filter(|b| b.is_relational())
            && operands.len() == 2
        {
            let int = self.builtin(crate::sema::Builtin::Int);
            let int_vt = self.scalar_of(int, at)?;
            let zero = super::conversions::constant(0, int_vt, at)?;
            let zero = || Operand::Value(zero.clone(), int);
            if let Some(r) =
                self.try_overloaded(Operator::Spaceship, operands.clone(), read, at, out)?
            {
                return self.apply(op, r, zero(), at, out);
            }
            let reversed = vec![operands[1].clone(), operands[0].clone()];
            let read_reversed: Vec<Option<Operand>> = match read {
                [a, b] => vec![b.clone(), a.clone()],
                [a] => vec![None, a.clone()],
                _ => vec![],
            };
            if let Some(r) =
                self.try_overloaded(Operator::Spaceship, reversed, &read_reversed, at, out)?
            {
                return self.apply(op, zero(), r, at, out);
            }
        }
        // A built-in operator, on a class object converted to the one
        // type its conversion functions give.
        if let Some(r) = self.builtin_on_classes(function, operands, read, at, out)? {
            return Ok(r);
        }
        Err(LowerError::at(
            at,
            format!("no `{}` takes these operands", function.function_name()),
        ))
    }

    /// A built-in operator on class operands converted by their conversion
    /// functions: a compound assignment stores the result through the
    /// reference the left operand's conversion gives.
    fn builtin_on_classes(
        &mut self,
        function: Operator,
        operands: Vec<Operand>,
        read: &[Option<Operand>],
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Operand>> {
        let assignment = function.assignment();
        let Some(op) = function
            .binary()
            .filter(|b| b.is_arithmetic())
            .or_else(|| assignment.and_then(|a| a.binary()))
        else {
            return Ok(None);
        };
        if operands.len() != 2 {
            return Ok(None);
        }
        let mut converted = vec![];
        for (i, o) in operands.iter().enumerate() {
            // A scalar operand read before the others' effects is
            // used as read.
            let o = match read.get(i) {
                Some(Some(r)) => r.clone(),
                _ => o.clone(),
            };
            match self.converted_operand(o, at, out)? {
                Some(o) => converted.push(o),
                None => return Ok(None),
            }
        }
        let right = converted.pop().expect("two operands");
        let left = converted.pop().expect("two operands");
        if assignment.is_some() {
            if let Operand::Object(place, ty, Category::LValue) = left {
                let bare = self.bare(ty);
                let current = self.load(&place, ty, at)?;
                let combined =
                    self.arithmetic(op, Operand::Value(current, bare), right, at, out)?;
                let value = self.value_as(combined, ty, at, out)?;
                self.store(&place, ty, value, at, out)?;
                return Ok(Some(Operand::Object(place, ty, Category::LValue)));
            }
            return Ok(None);
        }
        self.arithmetic(op, left, right, at, out).map(Some)
    }

    /// An operand converted to the type its class's sole conversion
    /// function gives; as it is when it is not a class object. `None` when
    /// a class object has no one conversion type.
    pub(crate) fn converted_operand(
        &mut self,
        op: Operand,
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Operand>> {
        let to = match &op {
            Operand::Object(_, t, category) if self.p.is_class(*t) => {
                match self.p.sema.sole_conversion(*t, *category) {
                    Some(to) => to,
                    None => return Ok(None),
                }
            }
            _ => return Ok(Some(op)),
        };
        self.converted_object(op, to, at, out).map(Some)
    }

    /// [`overloaded`](Self::overloaded) without its rewrites: nothing when
    /// no operator function takes the operands.
    /// Whether any function named `function` is declared where a call of
    /// it with `operands` would look: the first's class, here, or the
    /// namespaces the operands bring.
    pub(crate) fn operator_declared(
        &mut self,
        function: Operator,
        operands: &[Operand],
        at: usize,
    ) -> Result<bool> {
        let function = function.function_name();
        let Some(left) = operands.first() else {
            return Ok(false);
        };
        let is_function = |s: &mut crate::sema::Sema, f: EntityId| {
            s.follow(f)
                .into_iter()
                .any(|f| matches!(s.entity(f).kind, EntityKind::Function(_)))
        };
        if let Operand::Object(_, class, _) = left
            && let Some(def) = self.class_definition(*class)
        {
            for f in self.p.sema.lookup_member(def, function) {
                if is_function(self.p.sema, f) {
                    return Ok(true);
                }
            }
        }
        let scope = self.ctx.scope;
        for f in self.p.sema.lookup_before(function, scope, Some(at)) {
            if is_function(self.p.sema, f) {
                return Ok(true);
            }
        }
        let mut typed = vec![];
        for o in operands {
            typed.push(self.typed(o, at)?);
        }
        let before = (!self.ctx.instantiating()).then_some(at);
        Ok(!self
            .p
            .sema
            .adl(function, &typed, before, Some(scope))
            .is_empty())
    }

    pub(crate) fn try_overloaded(
        &mut self,
        operator: Operator,
        operands: Vec<Operand>,
        read: &[Option<Operand>],
        at: usize,
        out: &mut Vec<Statement>,
    ) -> Result<Option<Operand>> {
        let function = operator.function_name();
        let mut typed = vec![];
        for a in &operands {
            typed.push(self.typed(a, at)?);
        }
        // The members of the first operand's class and the non-members,
        // ranked together.
        let mut members = vec![];
        let mut object = None;
        if let Some(Operand::Object(place, class, _)) = operands.first().cloned()
            && let Some(def) = self.class_definition(class)
        {
            for f in self.p.sema.lookup_member(def, function) {
                for f in self.p.sema.follow(f) {
                    if matches!(self.p.sema.entity(f).kind, EntityKind::Function(_))
                        && !members.contains(&f)
                    {
                        members.push(f);
                    }
                }
            }
            object = Some((place, class));
        }
        let scope = self.ctx.scope;
        let mut candidates = vec![];
        for f in self.p.sema.lookup_before(function, scope, Some(at)) {
            for f in self.p.sema.follow(f) {
                if matches!(self.p.sema.entity(f).kind, EntityKind::Function(_))
                    && !candidates.contains(&f)
                    && !members.contains(&f)
                    && !self.is_member_function(f)
                {
                    candidates.push(f);
                }
            }
        }
        let before = (!self.ctx.instantiating()).then_some(at);
        for f in self.p.sema.adl(function, &typed, before, Some(scope)) {
            if !candidates.contains(&f) && !members.contains(&f) {
                candidates.push(f);
            }
        }
        let chosen = self
            .p
            .sema
            .choose_operator(operator, &members, &candidates, &typed);
        if let Ok((None, _, _)) = chosen {
            // A built-in candidate won; let the built-in lowering take it.
            return Ok(None);
        }
        if let Ok((Some(f), member, env)) = chosen {
            // An operand read early goes, as read, to a parameter taking
            // it by value (for both member and free operators).
            let mut operands = operands;
            let offset = usize::from(member);
            if read.iter().any(Option::is_some)
                && let EntityKind::Function(func) = self.p.sema.entity(f).kind.clone()
                && let TypeName::Function(ft) = &*func.ty
            {
                let callee = Context::new(f, env.clone().or_else(|| self.p.sema.env_of(f)));
                let parameters = self.expanded_parameters(&ft.parameters, &callee);
                for (i, value) in read.iter().enumerate() {
                    let Some(value) = value else { continue };
                    let Some(pi) = i.checked_sub(offset) else {
                        continue;
                    };
                    let Some((pt, _, _)) = parameters.get(pi) else {
                        continue;
                    };
                    // A scalar parameter by value; a class one converts
                    // from the object, by the constructor its category
                    // chooses.
                    let c = self.p.sema.canonical(*pt);
                    let by_value = !matches!(
                        self.p.sema.ty(c),
                        Type::LValueReference(_) | Type::RValueReference(_)
                    );
                    if by_value && self.p.scalar(c).is_some() {
                        operands[i] = value.clone();
                    }
                }
            }
            if member && let Some((place, class)) = object {
                // A static member operator (a `static` lambda's) runs on
                // no object: the operand is only how it was found.
                let this = if self.is_static_function(f) {
                    None
                } else {
                    let address = self.address(&place);
                    Some(self.adjusted_this(address, class, f, at)?)
                };
                let dynamic = this.is_some() && self.is_virtual(f);
                return self
                    .invoke(f, env, this, operands[1..].to_vec(), dynamic, at, out)
                    .map(Some);
            }
            return self
                .invoke(f, env, None, operands, false, at, out)
                .map(Some);
        }
        // The copy assignment a class without one of its own has.
        if operator == Operator::Assign && operands.len() == 2 {
            let mut operands = operands;
            let right = operands.pop().expect("two operands");
            let left = operands.pop().expect("two operands");
            if let (Operand::Object(lp, lt, Category::LValue), Operand::Object(rp, rt, rc)) =
                (&left, &right)
                && self.bare(*lt) == self.bare(*rt)
            {
                let dst = self.address(lp);
                let src = self.address(rp);
                let moving = !matches!(rc, Category::LValue);
                self.copy_assign(dst, src, *lt, moving, at, out)?;
                return Ok(Some(left));
            }
        }
        Ok(None)
    }
}

/// Whether a function's name is `operator new` or `operator new[]`.
fn is_new(name: &str) -> bool {
    matches!(
        Operator::from_function_name(name),
        Some(Operator::New | Operator::NewArray)
    )
}
