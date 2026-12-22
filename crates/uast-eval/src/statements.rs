//! Running statements.

use crate::channel_value::ChannelValue;
use crate::optional_value::OptionalValue;
use crate::variant_value::VariantValue;
use crate::{Code, ErrorKind, Exception, Fault, Flow, Interpreter, Scope, Value};
use std::rc::Rc;
use uast_semantic::{Handler, Pattern, Statement, TypedHandler};

impl Interpreter {
    /// Runs `body` in `scope` itself, running any [`Statement::Defer`] blocks
    /// in LIFO order on every exit (normal, return/break/continue, or exception).
    pub(crate) fn block(
        &mut self,
        code: &Rc<Code>,
        body: &[Statement],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        // Statements nest as deeply as the program does: each branch of a
        // long chain of conditions is in the one before it.
        crate::stack::guarded(|| {
            let mut deferred: Vec<&[Statement]> = Vec::new();
            let mut outcome: Result<Flow, Exception> = Ok(Flow::Normal);
            for statement in body {
                if let Statement::Defer { body: defer_body } = statement {
                    deferred.push(defer_body.as_slice());
                    continue;
                }
                match self.statement(code, statement, scope) {
                    Ok(Flow::Normal) => {}
                    other => {
                        outcome = other;
                        break;
                    }
                }
            }
            if !deferred.is_empty() && !outcome.as_ref().is_err_and(Exception::ends) {
                for defer_body in deferred.into_iter().rev() {
                    match self.nested(code, defer_body, scope) {
                        Ok(Flow::Normal) => {}
                        Err(e) if e.ends() => return Err(e),
                        other => outcome = other,
                    }
                }
            }
            outcome
        })
    }

    /// Runs `body` in a new scope nested in `scope`.
    fn nested(
        &mut self,
        code: &Rc<Code>,
        body: &[Statement],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        if body.is_empty() {
            return Ok(Flow::Normal);
        }
        self.block(code, body, &Scope::child(scope))
    }

    fn statement(
        &mut self,
        code: &Rc<Code>,
        statement: &Statement,
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        match statement {
            Statement::Let { name, value, .. } => {
                let value = self.expression(code, value, scope)?;
                scope.define(name, value);
            }
            Statement::Assign { name, value, .. } => {
                let value = self.expression(code, value, scope)?;
                scope.bind(name, value);
            }
            Statement::Set { place, value, .. } => {
                let value = self.expression(code, value, scope)?;
                self.set(code, place, value, scope)?;
            }
            Statement::Push { list, value } => {
                let list = self.expression(code, list, scope)?;
                let value = self.expression(code, value, scope)?;
                self.push(&list, value)?;
            }
            Statement::If {
                condition,
                then_body,
                else_body,
            } => {
                let holds = self.expression(code, condition, scope)?;
                let holds = self.truth(&holds)?;
                return self.nested(code, if holds { then_body } else { else_body }, scope);
            }
            Statement::While {
                condition,
                body,
                label,
            } => {
                // The scope of a turn that nothing kept is the next turn's.
                let mut spare = None;
                loop {
                    let holds = self.expression(code, condition, scope)?;
                    if !self.truth(&holds)? {
                        break;
                    }
                    if body.is_empty() {
                        continue;
                    }
                    let inner = Scope::turn(scope, spare.take(), None);
                    let flow = self.block(code, body, &inner)?;
                    spare = Scope::spent(inner);
                    match flow {
                        Flow::Normal => {}
                        flow if flow.breaks(label.as_deref()) => break,
                        flow if flow.continues(label.as_deref()) => {}
                        other => return Ok(other),
                    }
                }
            }
            Statement::ForEach {
                name,
                iterable,
                body,
                label,
            } => {
                let iterable = self.expression(code, iterable, scope)?;
                let mut turns = self.turns(iterable)?;
                // The scope of a turn that nothing kept is the next turn's.
                let mut spare = None;
                while let Some(element) = self.turn(&mut turns)? {
                    let inner = Scope::turn(scope, spare.take(), Some((name, element)));
                    // A generator stopped in the body keeps the turn's
                    // scope where the collector counts it.
                    turns.keep(&inner);
                    let flow = self.block(code, body, &inner);
                    turns.let_go();
                    let flow = flow?;
                    spare = Scope::spent(inner);
                    match flow {
                        Flow::Normal => {}
                        flow if flow.breaks(label.as_deref()) => break,
                        flow if flow.continues(label.as_deref()) => {}
                        other => return Ok(other),
                    }
                }
            }
            Statement::Return { value } => {
                return Ok(Flow::Return(self.expression(code, value, scope)?));
            }
            Statement::Print { values } => {
                let mut parts = Vec::with_capacity(values.len());
                for value in values {
                    let value = self.expression(code, value, scope)?;
                    parts.push(self.display(&value));
                }
                self.host().print(&parts.join(" "));
            }
            Statement::Assert { condition } => {
                let holds = self.expression(code, condition, scope)?;
                if !self.truth(&holds)? {
                    return Err(self.error(ErrorKind::Assertion, "assertion failed"));
                }
            }
            Statement::Evaluate { value } => {
                self.expression(code, value, scope)?;
            }
            Statement::Break { label } => return Ok(Flow::Break(label.clone())),
            Statement::Continue { label } => return Ok(Flow::Continue(label.clone())),
            Statement::Label { .. } => {}
            Statement::Goto { label } => {
                return Err(self.error(
                    ErrorKind::Unsupported,
                    &format!("goto {label}: the evaluator has no jumps"),
                ));
            }
            Statement::Store { .. } => {
                return Err(self.error(
                    ErrorKind::Unsupported,
                    "a store to memory: the evaluator has no memory",
                ));
            }
            Statement::Try {
                body,
                handlers,
                else_body,
                finally_body,
            } => {
                return self.try_statement(code, body, handlers, else_body, finally_body, scope);
            }
            Statement::Raise { value: Some(value) } => {
                let raised = self.expression(code, value, scope)?;
                return Err(self.raise(raised, value.span.start, scope));
            }
            Statement::Raise { value: None } => return Err(self.raise_again()),
            Statement::Remove { container, key } => {
                let container = self.expression(code, container, scope)?;
                let key = self.expression(code, key, scope)?;
                self.remove(&container, &key)?;
            }
            Statement::Unbind { name } => self.unbind(name, scope)?,
            Statement::Spread { from, exclude } => {
                let from = self.expression(code, from, scope)?;
                let exclude: Vec<&str> = exclude.iter().map(String::as_str).collect();
                self.spread(&from, &exclude, scope)?;
            }
            Statement::Defer { body } => {
                // Handled by `block()` when directly inside a block; if invoked
                // standalone, run immediately.
                return self.nested(code, body, scope);
            }
            Statement::Match { scrutinee, arms } => {
                let value = self.expression(code, scrutinee, scope)?;
                for arm in arms {
                    let inner = Scope::child(scope);
                    if self.match_pattern(&arm.pattern, &value, &inner)? {
                        if let Some(guard) = &arm.guard {
                            let cond = self.expression(code, guard, &inner)?;
                            if !self.truth(&cond)? {
                                continue;
                            }
                        }
                        return self.block(code, &arm.body, &inner);
                    }
                }
            }
            Statement::TypedTry {
                body,
                handlers,
                finally_body,
            } => {
                return self.typed_try_statement(code, body, handlers, finally_body, scope);
            }
            Statement::TypedRaise { value } => {
                let raised = self.expression(code, value, scope)?;
                return Err(self.raise(raised, value.span.start, scope));
            }
            Statement::VolatileStore { .. } => {
                return Err(self.error(
                    ErrorKind::Unsupported,
                    "volatile store requires byte-addressed memory lowering",
                ));
            }
            Statement::Fence { .. } => {}
            Statement::MapInsert { map, key, value } => {
                let map_val = self.expression(code, map, scope)?;
                let key_val = self.expression(code, key, scope)?;
                let val = self.expression(code, value, scope)?;
                let Value::Map(m) = map_val else {
                    return Err(self.error(
                        ErrorKind::Type,
                        &format!("cannot map-insert into a {}", map_val.kind_name()),
                    ));
                };
                let mut map_ref = m.borrow_mut();
                self.map_entry(&mut map_ref, key_val, val)?;
            }
            Statement::SetInsert { set, value } => {
                let set_val = self.expression(code, set, scope)?;
                let val = self.expression(code, value, scope)?;
                let Value::Map(m) = set_val else {
                    return Err(self.error(
                        ErrorKind::Type,
                        &format!("cannot set-insert into a {}", set_val.kind_name()),
                    ));
                };
                let mut map_ref = m.borrow_mut();
                self.map_entry(&mut map_ref, val, Value::Bool(true))?;
            }
            Statement::ContainerRemove { container, key } => {
                let container = self.expression(code, container, scope)?;
                let key = self.expression(code, key, scope)?;
                if let Value::Map(m) = &container {
                    let k = self.key_for(&key, &m.borrow())?;
                    m.borrow_mut()
                        .remove(&k)
                        .map_err(|kind| self.error(kind, "invalid container key"))?;
                } else {
                    self.remove(&container, &key)?;
                }
            }
            Statement::Select { arms, default_body } => {
                for arm in arms {
                    let ch = self.expression(code, &arm.channel, scope)?;
                    if let Value::Opaque(op) = &ch
                        && let Some(chan) = op.downcast_ref::<ChannelValue>()
                    {
                        if let Some(send_expr) = &arm.send_value {
                            let full = chan.capacity.is_some_and(|cap| {
                                cap > 0 && chan.queue.borrow().len() as u64 >= cap
                            });
                            if !full {
                                let v = self.expression(code, send_expr, scope)?;
                                chan.queue.borrow_mut().push_back(v);
                                return self.nested(code, &arm.body, scope);
                            }
                        } else {
                            let msg = chan.queue.borrow_mut().pop_front();
                            if let Some(msg) = msg {
                                let inner = Scope::child(scope);
                                if let Some(binding) = &arm.binding {
                                    inner.define(binding, msg);
                                }
                                return self.block(code, &arm.body, &inner);
                            }
                        }
                    }
                }
                if let Some(default) = default_body {
                    return self.nested(code, default, scope);
                }
            }
        }
        Ok(Flow::Normal)
    }

    fn match_pattern(
        &mut self,
        pattern: &Pattern,
        value: &Value,
        scope: &Rc<Scope>,
    ) -> Result<bool, Exception> {
        Ok(match pattern {
            Pattern::Wildcard => true,
            Pattern::Binding(name) => {
                scope.define(name, value.clone());
                true
            }
            Pattern::Literal(lit) => {
                let expected = self.eval_literal(lit)?;
                self.equal(value, &expected)?
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let s = self.eval_literal(start)?;
                let e = self.eval_literal(end)?;
                match (value, &s, &e) {
                    (Value::Int(v), Value::Int(lo), Value::Int(hi)) => {
                        if *inclusive {
                            v >= lo && v <= hi
                        } else {
                            v >= lo && v < hi
                        }
                    }
                    (Value::Str(v), Value::Str(lo), Value::Str(hi)) => {
                        if *inclusive {
                            v >= lo && v <= hi
                        } else {
                            v >= lo && v < hi
                        }
                    }
                    _ => false,
                }
            }
            Pattern::Variant { variant, bindings } => {
                let Value::Opaque(op) = value else {
                    return Ok(false);
                };
                let Some(vv) = op.downcast_ref::<VariantValue>() else {
                    return Ok(false);
                };
                if vv.variant != *variant {
                    return Ok(false);
                }
                for (fname, subpat) in bindings {
                    let Some((_, fval)) = vv.fields.iter().find(|(n, _)| n == fname) else {
                        return Ok(false);
                    };
                    if !self.match_pattern(subpat, fval, scope)? {
                        return Ok(false);
                    }
                }
                true
            }
            Pattern::Some(inner) => {
                let Value::Opaque(op) = value else {
                    return Ok(false);
                };
                let Some(OptionalValue(Some(v))) = op.downcast_ref::<OptionalValue>() else {
                    return Ok(false);
                };
                self.match_pattern(inner, v, scope)?
            }
            Pattern::None => matches!(
                value,
                Value::Opaque(op) if matches!(op.downcast_ref::<OptionalValue>(), Some(OptionalValue(None)))
            ),
            Pattern::Tuple(pats) => {
                let Value::Tuple(els) = value else {
                    return Ok(false);
                };
                if els.len() != pats.len() {
                    return Ok(false);
                }
                for (p, el) in pats.iter().zip(els.iter()) {
                    if !self.match_pattern(p, el, scope)? {
                        return Ok(false);
                    }
                }
                true
            }
            Pattern::Or(pats) => {
                for p in pats {
                    if self.match_pattern(p, value, scope)? {
                        return Ok(true);
                    }
                }
                false
            }
        })
    }

    fn typed_try_statement(
        &mut self,
        code: &Rc<Code>,
        body: &[Statement],
        handlers: &[TypedHandler],
        finally_body: &[Statement],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        let outcome = match crate::stack::guarded(|| self.nested(code, body, scope)) {
            Ok(flow) => Ok(flow),
            Err(exception) if exception.ends() => Err(exception),
            Err(exception) => {
                if let Some(h) = handlers
                    .iter()
                    .find(|h| typed_handler_matches(h, &exception))
                {
                    let inner = Scope::child(scope);
                    if let Some(name) = &h.name {
                        inner.define(name, exception.value.clone());
                    }
                    self.run_handler(&exception, code, &inner, |this, code, inner| {
                        this.block(code, &h.body, inner)
                    })
                } else {
                    Err(exception)
                }
            }
        };
        if finally_body.is_empty() || outcome.as_ref().is_err_and(Exception::ends) {
            return outcome;
        }
        match self.nested(code, finally_body, scope)? {
            Flow::Normal => outcome,
            other => Ok(other),
        }
    }

    fn try_statement(
        &mut self,
        code: &Rc<Code>,
        body: &[Statement],
        handlers: &[Handler],
        else_body: &[Statement],
        finally_body: &[Statement],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        let outcome = self.attempt(
            code,
            scope,
            |this, code, scope| this.nested(code, body, scope),
            |this, code, scope| this.nested(code, else_body, scope),
            |this, code, scope, exception| this.handle(code, exception, handlers, scope),
        );
        // A program that has ended runs nothing more of its own.
        if finally_body.is_empty() || outcome.as_ref().is_err_and(Exception::ends) {
            return outcome;
        }
        match self.nested(code, finally_body, scope)? {
            Flow::Normal => outcome,
            // A finally body that leaves overrides what the body did.
            other => Ok(other),
        }
    }

    /// What a try statement does before its finally body: runs `body`;
    /// then `otherwise`, when the body ran to its end; or `handle`, with
    /// what the body raised.
    pub fn attempt(
        &mut self,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        body: impl FnOnce(&mut Self, &Rc<Code>, &Rc<Scope>) -> Result<Flow, Exception>,
        otherwise: impl FnOnce(&mut Self, &Rc<Code>, &Rc<Scope>) -> Result<Flow, Exception>,
        handle: impl FnOnce(&mut Self, &Rc<Code>, &Rc<Scope>, Exception) -> Result<Flow, Exception>,
    ) -> Result<Flow, Exception> {
        // Each part may be a function of a compiled body, which nests as
        // deeply as its program does.
        match crate::stack::guarded(|| body(self, code, scope)) {
            Ok(Flow::Normal) => crate::stack::guarded(|| otherwise(self, code, scope)),
            Ok(flow) => Ok(flow),
            // The program ending is nothing to handle.
            Err(exception) if exception.ends() => Err(exception),
            Err(exception) => crate::stack::guarded(|| handle(self, code, scope, exception)),
        }
    }

    fn handle(
        &mut self,
        code: &Rc<Code>,
        exception: Exception,
        handlers: &[Handler],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        for handler in handlers {
            let takes = match &handler.matches {
                None => true,
                Some(matches) => {
                    let class = self.expression(code, matches, scope)?;
                    self.is_instance(&exception.value, &class)
                }
            };
            if !takes {
                continue;
            }
            let inner = Scope::child(scope);
            if let Some(name) = &handler.name {
                inner.define(name, exception.value.clone());
            }
            return self.run_handler(&exception, code, &inner, |this, code, inner| {
                this.block(code, &handler.body, inner)
            });
        }
        Err(exception)
    }

    /// Adds `value` at the end of the list `list`.
    pub fn push(&mut self, list: &Value, value: Value) -> Result<(), Exception> {
        self.track(list);
        self.track(&value);
        match list {
            Value::List(list) => list.borrow_mut().push(value),
            other => {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("cannot add to a {}", other.kind_name()),
                ));
            }
        }
        Ok(())
    }

    /// The exception that raising `value` at byte `at` of the file of the
    /// module `scope` is in leaves with.
    pub fn raise(&mut self, value: Value, at: u64, scope: &Scope) -> Exception {
        // Asked of a class before an object of it is made, and of what was
        // made.
        let refused = |this: &mut Self, value: &Value| {
            let (kind, message) = this.host().unraisable(value)?;
            let mut refused = this.error(kind, &message);
            refused.note(scope, at);
            Some(refused)
        };
        if let Some(refused) = refused(self, &value) {
            return refused;
        }
        let value = match value {
            // Raising a class raises a new object of it.
            class @ Value::Class(_) => match self.call(&class, Default::default()) {
                Ok(object) => match refused(self, &object) {
                    Some(refused) => return refused,
                    None => object,
                },
                Err(exception) => return exception,
            },
            value => value,
        };
        // An exception being handled, raised again by name, keeps where it
        // came from.
        if let Some(exception) = self
            .handling
            .iter()
            .rev()
            .find(|e| e.value.identity() == value.identity())
        {
            let mut exception = exception.clone();
            exception.open = false;
            return exception;
        }
        // Raised here: this is where it came from.
        let mut raised = Exception::raised(value);
        raised.note(scope, at);
        raised
    }

    /// The exception that a raise naming none leaves with: the one whose
    /// handler is running, as it was, from where it first came.
    pub fn raise_again(&mut self) -> Exception {
        match self.handling.last() {
            Some(exception) => {
                let mut exception = exception.clone();
                exception.open = false;
                exception
            }
            None => self.error(ErrorKind::Runtime, "no exception to raise again"),
        }
    }

    /// Runs `handler`, the body of a handler that takes `exception`, in
    /// `scope`: while it runs, `exception` is the one being handled.
    pub fn run_handler(
        &mut self,
        exception: &Exception,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        handler: impl FnOnce(&mut Self, &Rc<Code>, &Rc<Scope>) -> Result<Flow, Exception>,
    ) -> Result<Flow, Exception> {
        self.handling.push(exception.clone());
        let result = crate::stack::guarded(|| handler(self, code, scope));
        self.handling.pop();
        result
    }

    /// Leaves the variable `name` without a value, which it must have: one
    /// that has none is the error reading it is, and what the host has
    /// under that name is no variable.
    pub fn unbind(&mut self, name: &str, scope: &Scope) -> Result<(), Exception> {
        // A namespace's member is deleted from the namespace only: one it
        // does not have is an error, not one of the scope around it.
        let missing = scope
            .members_scope()
            .is_some_and(|namespace| !namespace.bound_here(name));
        if missing || self.held(name, scope)?.is_none() {
            return Err(self.fault(Fault::Name {
                name: name.to_string(),
            }));
        }
        scope.unbind(name);
        Ok(())
    }

    /// Binds each entry of the map `from` whose key is a string as a
    /// variable of `scope`, but for those named in `exclude`.
    pub fn spread(
        &mut self,
        from: &Value,
        exclude: &[&str],
        scope: &Scope,
    ) -> Result<(), Exception> {
        let Value::Map(map) = from else {
            return Err(self.error(
                ErrorKind::Type,
                &format!("cannot spread a {} into variables", from.kind_name()),
            ));
        };
        let entries: Vec<_> = map
            .borrow()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, value) in entries {
            if let Value::Str(name) = key
                && !exclude.contains(&&*name)
            {
                scope.define(&name, value);
            }
        }
        Ok(())
    }

    /// Whether `value` is an instance of `class`, or of one of a tuple of
    /// classes.
    pub fn is_instance(&mut self, value: &Value, class: &Value) -> bool {
        match class {
            Value::Tuple(classes) => classes.iter().any(|c| self.is_instance(value, c)),
            Value::Class(class) => match value {
                Value::Object(object) => object.class.derives(class),
                _ => self.host().matches(value, &Value::Class(class.clone())),
            },
            other => self.host().matches(value, other),
        }
    }
}

/// Whether a [`TypedHandler`] catches `exception`.
fn typed_handler_matches(handler: &TypedHandler, exception: &Exception) -> bool {
    let Some(expected) = handler.exception_type else {
        // Catch-all handler (`exception_type: None`).
        return true;
    };
    if let Some(actual) = exception.value_type {
        return actual == expected;
    }
    // Fallback when an unlowered or runtime exception carries no semantic tag:
    // match conservatively by the runtime value's kind.
    matches!(
        (&exception.value, expected),
        (Value::Bool(_), uast_semantic::ValueType::Boolean)
            | (
                Value::Int(_),
                uast_semantic::ValueType::Integer
                    | uast_semantic::ValueType::Fixed { .. }
                    | uast_semantic::ValueType::Pointer,
            )
            | (
                Value::Float(_),
                uast_semantic::ValueType::Float
                    | uast_semantic::ValueType::Float32
                    | uast_semantic::ValueType::Float16
                    | uast_semantic::ValueType::Float128,
            )
            | (
                Value::Str(_),
                uast_semantic::ValueType::String | uast_semantic::ValueType::Char
            )
            | (Value::Bytes(_), uast_semantic::ValueType::Bytes)
            | (Value::None, uast_semantic::ValueType::Unit)
            | (_, uast_semantic::ValueType::Dynamic)
    )
}
