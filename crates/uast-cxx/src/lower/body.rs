use std::collections::HashMap;
use std::rc::Rc;

use uast_core::Span;
use uast_semantic::{
    Expression, ExpressionKind as K, Function, Literal, Parameter, Statement, ValueType,
};

pub(crate) use super::jump::Jump;
pub(crate) use super::returns::Returns;
use super::{
    Cleanup, DeferredReturn, Local, LowerError, OrderFrame, Pending, PendingKind, ProgramLowering,
    Scope, Storage,
};
use crate::sema::{Context, EntityId, EntityKind, FunctionKind, Type, TypeId};
use crate::syntax::{Definition, TypeName};

pub(crate) type Result<T> = std::result::Result<T, LowerError>;

/// One function's body being lowered.
pub(crate) struct Body<'p, 's> {
    pub(crate) p: &'p mut ProgramLowering<'s>,
    /// Where its names are looked up, with its template arguments.
    pub(crate) ctx: Context,
    /// The scopes open, the innermost block's last.
    pub(crate) scopes: Vec<Scope>,
    /// The temporaries of the full-expression being lowered that must be
    /// destroyed when it ends.
    pub(crate) temporaries: Vec<Cleanup>,
    /// How many cleanups (temporaries and locals together) have been
    /// made: each takes the next value as its construction order.
    pub(crate) cleanup_count: usize,
    /// The assignments whose operands are being lowered, innermost last.
    pub(crate) order_active: Vec<usize>,
    /// Each assignment's operand lowering, by its id.
    pub(crate) order_frames: Vec<OrderFrame>,
    /// Early returns whose enclosing temporaries wait for the assignments'
    /// operand order, by their marker label.
    pub(crate) deferred_returns: HashMap<String, DeferredReturn>,
    /// How many deferred-return markers have been made.
    pub(crate) deferred_count: usize,
    /// In a destructor: the loop around its body that `return` leaves, so
    /// that its members are destroyed after.
    pub(crate) destructor_exit: Option<String>,
    /// The local every `return` of a function returning a class names,
    /// which is built in the result.
    pub(crate) returned: Option<Rc<str>>,
    /// The class a member function runs on; `this` is its binding.
    pub(crate) this: Option<TypeId>,
    pub(crate) returns: Returns,
    /// The loops and switches around the statement being lowered.
    pub(crate) jumps: Vec<Jump>,
    /// The initializer a range-based `for`'s variable takes, which its
    /// declaration does not write.
    pub(crate) injected: Option<super::Init>,
    /// The function's parameter packs: each one's name and the locals
    /// its elements are.
    pub(crate) packs: Vec<(Rc<str>, Vec<Local>)>,
    /// How many bindings and labels have been made.
    counter: usize,
    /// The token being read, and the end of the range being read.
    pub(crate) pos: usize,
    pub(crate) end: usize,
    /// In a constructor or destructor of a class with virtual bases: the
    /// bindings holding the tag it was given (zero for a complete object)
    /// and the first tag of the object's parts, its own as a
    /// complete object or the one given it as a subobject.
    pub(crate) context: Option<(String, String)>,
    /// The tag the next object constructed takes before its constructor
    /// runs: a subobject's first, where it has virtual bases; otherwise
    /// zero, which makes it a complete object.
    pub(crate) subobject_tag: Option<Expression>,
    /// Bases a constructor's member initializers name in a pack
    /// expansion, `Storage<Ts, I>(args)...`: the context and the function
    /// parameter packs' elements each one's initializer is read with.
    pub(crate) base_elements: Vec<(EntityId, Context, Vec<super::Local>)>,
    /// In a constructor inherited from a base: the bases it makes by a
    /// function of its own choosing, each with that function and the
    /// arguments passed on to it.
    pub(crate) forwarded: Vec<(EntityId, String, Vec<Expression>)>,
    /// How many unevaluated operands (`sizeof x`, `decltype(x)`) the
    /// expression being lowered is inside: there, a variable needs a
    /// type and no storage, so one no unit defines is no error.
    pub(crate) unevaluated_depth: usize,
    /// The variable whose declarator is being lowered: its name, its type,
    /// and its initializer's tokens. Its name is declared from its
    /// declarator on, so an unevaluated operand of its initializer
    /// (`T* p = alloc(sizeof(*p));`) reads its type.
    pub(crate) declaring: Option<(Rc<str>, TypeId, std::ops::Range<usize>)>,
    /// In a constructor that only ever makes a base: its virtual bases are
    /// left to the class it is a base of.
    pub(crate) leave_virtual_bases: bool,
    /// While a default argument is read: the call that uses it and the
    /// scope that call is in, where `__builtin_LINE()` and the like in it
    /// are read for.
    pub(crate) call_site: Option<(usize, crate::sema::EntityId)>,
    /// Where the call being lowered begins (its callee's first token),
    /// which `__builtin_COLUMN()` and the like name.
    pub(crate) call_begin: Option<usize>,
    /// The tokens of the throw-expression lowered last, from its `throw`
    /// to the token after it: what a conditional's operand is checked
    /// against to know it is a throw-expression, and not a comma
    /// expression or larger one starting with one.
    pub(crate) last_throw: Option<(usize, usize)>,
}

/// The binding of the address a class result is built at.
pub(crate) const RESULT: &str = "result__";
/// The binding of the object a member function runs on.
pub(crate) const THIS: &str = "this__";

impl<'p, 's> Body<'p, 's> {
    pub(crate) fn new(
        p: &'p mut ProgramLowering<'s>,
        ctx: Context,
        this: Option<TypeId>,
        returns: Returns,
    ) -> Self {
        Body {
            p,
            ctx,
            scopes: vec![Scope::default()],
            temporaries: vec![],
            cleanup_count: 0,
            order_active: vec![],
            order_frames: vec![],
            deferred_returns: HashMap::new(),
            deferred_count: 0,
            destructor_exit: None,
            returned: None,
            this,
            returns,
            jumps: vec![],
            injected: None,
            packs: vec![],
            counter: 0,
            pos: 0,
            end: 0,
            context: None,
            subobject_tag: None,
            base_elements: vec![],
            forwarded: vec![],
            unevaluated_depth: 0,
            declaring: None,
            leave_virtual_bases: false,
            call_site: None,
            call_begin: None,
            last_throw: None,
        }
    }

    /// Lowers a function's body.
    pub(crate) fn function(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        match pending.kind {
            PendingKind::DefaultConstructor | PendingKind::BaseDefaultConstructor => {
                return Self::default_constructor(p, pending);
            }
            PendingKind::DefaultDestructor => return Self::default_destructor(p, pending),
            PendingKind::MemberInitializer => return Self::member_initializer(p, pending),
            PendingKind::GlobalInitializer => return Self::global_initializer(p, pending),
            PendingKind::CopyConstructor { moving } => {
                return Self::copy_constructor(p, pending, moving);
            }
            PendingKind::Assignment { moving } => return Self::copy_assignment(p, pending, moving),
            PendingKind::InheritingConstructor { class, via } => {
                return Self::inheriting_constructor(p, pending, class, via);
            }
            PendingKind::Function => {}
        }
        let def = pending.definition;
        let at = p.sema.entity(def).at.unwrap_or(0);
        let EntityKind::Function(func) = p.sema.entity(def).kind.clone() else {
            return Err(LowerError::at(at, "not a function"));
        };
        let Definition::Body(tokens) = func.definition.clone() else {
            return Err(LowerError::at(at, "a function without a body"));
        };
        let TypeName::Function(ft) = (*func.ty).clone() else {
            return Err(LowerError::at(at, "a function without a function type"));
        };
        let ctx = Context::new(def, pending.env.clone());
        let member = matches!(
            func.kind,
            FunctionKind::Method
                | FunctionKind::Constructor
                | FunctionKind::Destructor
                | FunctionKind::Conversion
        ) && !func.is_static;
        let this = if member {
            let class = p
                .sema
                .entity(def)
                .parent
                .filter(|c| p.sema.record(*c).is_some())
                .ok_or_else(|| LowerError::at(at, "a member function outside its class"))?;
            Some(p.sema.type_of_entity(class))
        } else {
            None
        };
        let returns = match func.kind {
            FunctionKind::Constructor | FunctionKind::Destructor => Returns::Nothing,
            _ => {
                let mut t = p.sema.result_type(def, &ft.result, &ctx);
                let pending_result = p.sema.pending_result();
                if t == pending_result && !p.is_deducing(def, pending.env.as_deref()) {
                    t = p.deduce_result(def, pending.env.clone(), at)?;
                }
                let c = p.sema.canonical(t);
                match p.sema.ty(c).clone() {
                    _ if t == pending_result => Returns::Deduce,
                    Type::LValueReference(r) | Type::RValueReference(r) => Returns::Reference(r),
                    _ if p.is_void(t) => Returns::Nothing,
                    _ if p.is_class(t) => Returns::Object(t),
                    _ => Returns::Value(t),
                }
            }
        };
        let mut body = Body::new(p, ctx, this, returns);
        body.pos = tokens.start;
        body.end = tokens.end;
        let mut parameters = vec![];
        // What each parameter that is an address reaches, where classes
        // are kept.
        let mut targets = vec![];
        if let Some(class) = this {
            parameters.push(Parameter::new(THIS, ValueType::Pointer, Span::EMPTY));
            targets.push(body.p.target(class));
        }
        if let Returns::Object(t) = returns {
            parameters.push(Parameter::new(RESULT, ValueType::Pointer, Span::EMPTY));
            targets.push(body.p.target(t));
        }
        // A lambda's body sees the types of the enclosing locals it names
        // only in unevaluated operands, below its parameters; their
        // bindings exist nowhere, so nothing that runs may read them.
        if let Some(class) = uncaptured_locals(&body, def) {
            for local in class {
                body.declare(local);
            }
        }
        let ctx = body.ctx.clone();
        for (t, i, element) in body.expanded_parameters(&ft.parameters, &ctx) {
            let parameter = &ft.parameters[i];
            let name: Rc<str> = parameter
                .name
                .clone()
                .unwrap_or_else(|| Rc::from("unnamed"));
            let binding = body.binding(&name);
            let (ty, storage, vt) = body.parameter_kind(t, at)?;
            parameters.push(Parameter::new(binding.clone(), vt, Span::EMPTY));
            targets.push(match (vt, storage) {
                (ValueType::Pointer, Storage::Indirect) => body.p.target(ty),
                (ValueType::Pointer, _) => body.p.pointee(ty),
                _ => None,
            });
            let local = Local {
                name: name.clone(),
                binding,
                ty,
                declared: t,
                storage,
            };
            match element {
                // An element of a pack, named only in an expansion.
                Some(_) => match body.packs.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, elements)) => elements.push(local),
                    None => body.packs.push((name, vec![local])),
                },
                None if parameter.name.is_some() => body.declare(local),
                None => {}
            }
        }
        // A pack of no elements is still a pack.
        for parameter in &ft.parameters {
            if let (TypeName::Pack(_), Some(name)) = (&parameter.ty, &parameter.name)
                && !body.packs.iter().any(|(n, _)| n == name)
            {
                body.packs.push((name.clone(), vec![]));
            }
        }
        if ft.variadic {
            return Err(LowerError::at(at, "a variadic function"));
        }
        if body.p.typed {
            body.p
                .program
                .claims
                .targets
                .insert(pending.name.clone(), targets);
            if let Returns::Reference(_) = returns {
                body.p.program.claims.referring.insert(pending.name.clone());
            }
        }
        let mut statements = vec![];
        let open = if func.kind == FunctionKind::Constructor {
            body.constructor_initializers(tokens.start, &mut statements)?
        } else {
            tokens.start
        };
        if body.text(open) != "{" {
            return Err(body.unsupported(open, "this kind of function body"));
        }
        let close = body.matching(open)?;
        if let Returns::Object(_) = returns {
            body.returned = body.returned_local(open, close);
        }
        if body.text(tokens.start) == "try" || close + 1 != tokens.end {
            return Err(LowerError::at(tokens.start, "a function-try-block"));
        }
        if func.kind == FunctionKind::Destructor {
            // The body, then the members and bases destroyed, which
            // `return` in the body does not skip.
            let exit = body.binding("destructor");
            body.destructor_exit = Some(exit.clone());
            // While it is destroyed, the object is of its own class.
            let own = body
                .this
                .and_then(|c| body.class_definition(c))
                .ok_or_else(|| LowerError::at(at, "a destructor of no class"))?;
            body.enter_context(own, at, &mut statements)?;
            body.set_tags(own, super::conversions::name(THIS), at, &mut statements)?;
            let mut inner = vec![];
            body.block(open, close, &mut inner)?;
            inner.push(Statement::Break {
                label: Some(exit.clone()),
            });
            statements.push(Statement::While {
                condition: Expression::new(K::Literal(Literal::Boolean(true)), Span::EMPTY),
                body: inner,
                label: Some(exit),
            });
            let class = body
                .this
                .and_then(|c| body.class_definition(c))
                .ok_or_else(|| LowerError::at(at, "a destructor of no class"))?;
            body.destroy_members(class, &mut statements)?;
        } else {
            body.block(open, close, &mut statements)?;
        }
        debug_assert!(
            body.deferred_returns.is_empty(),
            "a deferred return was not resolved"
        );
        // A host without jumps runs the gotos as loops and conditionals.
        uast_semantic::structure_jumps(&mut statements, &mut |stem| body.binding(stem))
            .map_err(|e| LowerError::at(open, e))?;
        if let Returns::Deduce = returns {
            // No `return` reached: `void`.
            return Err(body.p.deduced(None));
        }
        let return_type = match returns {
            Returns::Nothing | Returns::Object(_) | Returns::Deduce => ValueType::Unit,
            Returns::Reference(_) => ValueType::Pointer,
            Returns::Value(t) => body
                .p
                .scalar(t)
                .ok_or_else(|| LowerError::at(at, "a result that is not a scalar"))?,
        };
        // Running off the end: `main` returns 0, a function returning
        // nothing returns, and another function cannot.
        let is_main = body.p.sema.entity(def).name.as_ref() == "main"
            && body.p.sema.entity(def).parent == Some(EntityId::UNIT);
        let last = match return_type {
            ValueType::Unit => Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
            vt if is_main => super::conversions::constant(0, vt, at)?,
            vt => Expression::new(K::Zero(vt), Span::EMPTY),
        };
        statements.push(Statement::Return { value: last });
        Ok(Function {
            name: pending.name.clone(),
            parameters,
            return_type,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Lowers the default constructor a class has without one written.
    fn default_constructor(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        let def = pending.definition;
        let class = p.sema.type_of_entity(def);
        let mut body = Body::new(
            p,
            Context::new(def, pending.env.clone()),
            Some(class),
            Returns::Nothing,
        );
        let mut statements = vec![];
        body.leave_virtual_bases = pending.kind == PendingKind::BaseDefaultConstructor;
        body.member_initializations(def, &std::collections::HashMap::new(), &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Lowers a global variable's initializer, run before the entry
    /// function on its zeroed storage.
    fn global_initializer(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        let def = pending.definition;
        let at = p.sema.entity(def).at.unwrap_or(0);
        let EntityKind::Variable(v) = p.sema.entity(def).kind.clone() else {
            return Err(LowerError::at(at, "a global that is not a variable"));
        };
        let tokens = v
            .initializer
            .ok_or_else(|| LowerError::at(at, "a global with no initializer"))?;
        let ctx = p.sema.context_of(def);
        let ctx = Context::new(ctx.scope, pending.env.clone().or(ctx.env));
        // A variable template's specialization, made for its arguments.
        let (ty, global) = match (&v.parameters, &pending.env) {
            (Some(_), Some(env)) => (
                p.variable_type(def, &ctx, at)?,
                p.specialization_global_made(def, env, at)?,
            ),
            _ => (p.variable_type(def, &ctx, at)?, p.global(def, at)?),
        };
        let mut body = Body::new(p, ctx, None, Returns::Nothing);
        // `x{...}` and `x(...)` hold what is inside their brackets; `= e`
        // holds `e`, which may be a braced list.
        let before = if tokens.start > 0 {
            body.text(tokens.start - 1).to_string()
        } else {
            String::new()
        };
        let init = if before == "{" {
            super::Init::Braced(body.items(tokens.start, tokens.end))
        } else if before == "(" {
            super::Init::Parenthesized(body.items(tokens.start, tokens.end))
        } else if body.text(tokens.start) == "{" && body.matching(tokens.start)? + 1 == tokens.end {
            super::Init::Braced(body.items(tokens.start + 1, tokens.end - 1))
        } else {
            super::Init::Expression(tokens)
        };
        let mut statements = vec![];
        let place = super::Lvalue::Memory(super::conversions::address_of_binding(&global));
        let mark = body.temporaries.len();
        body.initialize(&place, ty, init, at, &mut statements)?;
        body.end_temporaries(mark, &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![],
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Lowers a field's default member initializer, run on `this`.
    fn member_initializer(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        let field = pending.definition;
        let at = p.sema.entity(field).at.unwrap_or(0);
        let def = p
            .sema
            .entity(field)
            .parent
            .ok_or_else(|| LowerError::at(at, "a field of no class"))?;
        let class = p.sema.type_of_entity(def);
        let mut body = Body::new(
            p,
            Context::new(def, pending.env.clone()),
            Some(class),
            Returns::Nothing,
        );
        let mut statements = vec![];
        body.initialize_member(def, field, None, at, &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// Lowers the destructor a class has without one written.
    fn default_destructor(p: &'p mut ProgramLowering<'s>, pending: &Pending) -> Result<Function> {
        let def = pending.definition;
        let class = p.sema.type_of_entity(def);
        let mut body = Body::new(
            p,
            Context::new(def, pending.env.clone()),
            Some(class),
            Returns::Nothing,
        );
        let mut statements = vec![];
        if body.has_virtual_bases(def) {
            let at = body.p.sema.entity(def).at.unwrap_or(0);
            body.enter_context(def, at, &mut statements)?;
            body.set_tags(def, super::conversions::name(THIS), at, &mut statements)?;
        }
        body.destroy_members(def, &mut statements)?;
        statements.push(Statement::Return {
            value: Expression::new(K::Literal(Literal::Unit), Span::EMPTY),
        });
        Ok(Function {
            name: pending.name.clone(),
            parameters: vec![Parameter::new(THIS, ValueType::Pointer, Span::EMPTY)],
            return_type: ValueType::Unit,
            body: statements,
            span: Span::EMPTY,
        })
    }

    /// How a parameter of type `t` is held: its type without a reference,
    /// its storage and the value type passed.
    pub(crate) fn parameter_kind(
        &mut self,
        t: TypeId,
        at: usize,
    ) -> Result<(TypeId, Storage, ValueType)> {
        let c = self.p.sema.canonical(t);
        match self.p.sema.ty(c).clone() {
            Type::LValueReference(r) | Type::RValueReference(r) => {
                Ok((r, Storage::Indirect, ValueType::Pointer))
            }
            Type::ConstantArray { element, .. } | Type::IncompleteArray(element) => {
                let p = self.p.sema.intern(Type::Pointer(element));
                Ok((p, Storage::Value, ValueType::Pointer))
            }
            _ if self.p.is_class(t) => Ok((t, Storage::Indirect, ValueType::Pointer)),
            _ => match self.p.scalar(t) {
                Some(vt) => Ok((t, Storage::Value, vt)),
                None => {
                    let spelled = self.p.sema.spelling(t);
                    Err(LowerError::at(
                        at,
                        format!("a parameter of type `{spelled}`, which has no lowering yet"),
                    ))
                }
            },
        }
    }

    // ---- tokens ----

    pub(crate) fn text(&self, i: usize) -> &str {
        self.p.sema.tokens.get(i).map_or("", |t| &*t.text)
    }

    /// The text of the token being read, or nothing at the range's end.
    pub(crate) fn peek(&self) -> &str {
        if self.pos < self.end {
            self.text(self.pos)
        } else {
            ""
        }
    }

    pub(crate) fn peek_at(&self, n: usize) -> &str {
        if self.pos + n < self.end {
            self.text(self.pos + n)
        } else {
            ""
        }
    }

    pub(crate) fn at(&self, t: &str) -> bool {
        self.peek() == t
    }

    pub(crate) fn eat(&mut self, t: &str) -> bool {
        if self.at(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    pub(crate) fn expect(&mut self, t: &str) -> Result<()> {
        if self.eat(t) {
            Ok(())
        } else {
            Err(self.error(&format!("expected `{t}`")))
        }
    }

    /// An error at the token being read.
    pub(crate) fn error(&self, message: &str) -> LowerError {
        let found = if self.pos < self.end {
            format!("`{}`", self.text(self.pos))
        } else {
            "the end".into()
        };
        LowerError::at(self.pos, format!("{message}, found {found}"))
    }

    /// An error for a construct with no lowering yet.
    pub(crate) fn unsupported(&self, at: usize, what: &str) -> LowerError {
        LowerError::at(at, format!("{what} has no lowering yet"))
    }

    /// The index of the bracket closing the one at `open`.
    pub(crate) fn matching(&self, open: usize) -> Result<usize> {
        let mut depth = 0i32;
        for i in open..self.p.sema.tokens.len() {
            match self.text(i) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(i);
                    }
                }
                _ => {}
            }
        }
        Err(LowerError::at(open, "an unclosed bracket"))
    }

    /// The first `t` at bracket depth 0 in `from..end`.
    pub(crate) fn find_from(&self, t: &str, from: usize, end: usize) -> Result<usize> {
        let mut depth = 0i32;
        for i in from..end {
            match self.text(i) {
                x if x == t && depth == 0 => return Ok(i),
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
        }
        Err(LowerError::at(from, format!("expected `{t}`")))
    }

    // ---- locals ----

    /// A binding name for a local named `name`, unique in the function.
    pub(crate) fn binding(&mut self, name: &str) -> String {
        self.counter += 1;
        format!("{name}__{}", self.counter)
    }

    /// A binding for a value the lowering keeps.
    pub(crate) fn temporary(&mut self) -> String {
        self.binding("t")
    }

    pub(crate) fn declare(&mut self, local: Local) {
        self.scopes
            .last_mut()
            .expect("a function has a scope")
            .locals
            .push(local);
    }

    /// The local in scope named `name`: the innermost scope's that has
    /// one, found by each scope's map of its locals' names. A block that
    /// brings the name in with a using-declaration hides the outer
    /// blocks' locals of it.
    pub(crate) fn local(&self, name: &str) -> Option<&Local> {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.local(name) {
                return Some(local);
            }
            if scope.imported.iter().any(|(n, _)| **n == *name) {
                return None;
            }
        }
        None
    }

    pub(crate) fn span(&self, at: usize) -> Span {
        Span {
            start: at as u64,
            end: at as u64 + 1,
        }
    }
}

/// The uncaptured enclosing locals of the lambda whose call operator is
/// `def`, when it is one.
fn uncaptured_locals(body: &Body<'_, '_>, def: EntityId) -> Option<Vec<Local>> {
    let parent = body.p.sema.entity(def).parent?;
    body.p.unevaluated.get(&(body.p.unit, parent)).cloned()
}
