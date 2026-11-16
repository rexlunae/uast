//! Running statements.

use crate::{Code, ErrorKind, Exception, Fault, Flow, Interpreter, Scope, Value};
use std::rc::Rc;
use uast_semantic::{Handler, Statement};

impl Interpreter {
    /// Runs `body` in `scope` itself.
    pub(crate) fn block(
        &mut self,
        code: &Rc<Code>,
        body: &[Statement],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        // Statements nest as deeply as the program does: each branch of a
        // long chain of conditions is in the one before it.
        crate::stack::guarded(|| {
            for statement in body {
                match self.statement(code, statement, scope)? {
                    Flow::Normal => {}
                    other => return Ok(other),
                }
            }
            Ok(Flow::Normal)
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
        }
        Ok(Flow::Normal)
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
