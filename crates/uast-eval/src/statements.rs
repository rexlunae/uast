//! Running statements.

use crate::{Code, ErrorKind, Exception, Flow, Interpreter, Scope, Value};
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
        for statement in body {
            match self.statement(code, statement, scope)? {
                Flow::Normal => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Normal)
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
                if !scope.assign(name, value.clone()) {
                    scope.define(name, value);
                }
            }
            Statement::Set { place, value, .. } => {
                let value = self.expression(code, value, scope)?;
                self.set(code, place, value, scope)?;
            }
            Statement::Push { list, value } => {
                let list = self.expression(code, list, scope)?;
                let value = self.expression(code, value, scope)?;
                self.track(&list);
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
            } => loop {
                let holds = self.expression(code, condition, scope)?;
                if !self.truth(&holds)? {
                    break;
                }
                match self.nested(code, body, scope)? {
                    Flow::Normal => {}
                    Flow::Break(l) if ours(&l, label) => break,
                    Flow::Continue(l) if ours(&l, label) => {}
                    other => return Ok(other),
                }
            },
            Statement::ForEach {
                name,
                iterable,
                body,
                label,
            } => {
                let iterable = self.expression(code, iterable, scope)?;
                let mut steps = self.steps(&iterable)?;
                while let Some(element) = self.step(&mut steps)? {
                    let inner = Scope::child(scope);
                    inner.define(name, element);
                    match self.block(code, body, &inner)? {
                        Flow::Normal => {}
                        Flow::Break(l) if ours(&l, label) => break,
                        Flow::Continue(l) if ours(&l, label) => {}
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
            } => return self.attempt(code, body, handlers, else_body, finally_body, scope),
            Statement::Raise { value } => {
                let at = value.as_ref().map(|v| v.span.start);
                let value = match value {
                    Some(value) => match self.expression(code, value, scope)? {
                        // Raising a class raises a new object of it.
                        class @ Value::Class(_) => self.call(&class, Default::default())?,
                        value => value,
                    },
                    // Raised again as it was, from where it first came.
                    None => match self.handling.last() {
                        Some(exception) => {
                            let mut exception = exception.clone();
                            exception.open = false;
                            return Err(exception);
                        }
                        None => {
                            return Err(
                                self.error(ErrorKind::Runtime, "no exception to raise again")
                            );
                        }
                    },
                };
                // An exception being handled, raised again by name, keeps
                // where it came from.
                if let Some(exception) = self
                    .handling
                    .iter()
                    .rev()
                    .find(|e| e.value.identity() == value.identity())
                {
                    let mut exception = exception.clone();
                    exception.open = false;
                    return Err(exception);
                }
                // Raised here: this is where it came from.
                let mut raised = Exception::raised(value);
                if let Some(at) = at {
                    let file = match scope.outermost().lookup("__file__") {
                        Some(Value::Str(file)) => Some(file),
                        _ => None,
                    };
                    raised.trace.push((file, at));
                    raised.open = false;
                }
                return Err(raised);
            }
            Statement::Remove { container, key } => {
                let container = self.expression(code, container, scope)?;
                let key = self.expression(code, key, scope)?;
                self.remove(&container, &key)?;
            }
            // A namespace's member is deleted from the namespace only: one
            // it does not have is an error, not one of the scope around it.
            Statement::Unbind { name } if scope.is_members() && !scope.bound_here(name) => {
                return Err(self.error(ErrorKind::Name, &format!("{name} is not defined")));
            }
            Statement::Unbind { name } => scope.unbind(name),
            Statement::Spread { from, exclude } => {
                let from = self.expression(code, from, scope)?;
                let Value::Map(map) = &from else {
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
                        && !exclude.iter().any(|e| **e == *name)
                    {
                        scope.define(&name, value);
                    }
                }
            }
        }
        Ok(Flow::Normal)
    }

    fn attempt(
        &mut self,
        code: &Rc<Code>,
        body: &[Statement],
        handlers: &[Handler],
        else_body: &[Statement],
        finally_body: &[Statement],
        scope: &Rc<Scope>,
    ) -> Result<Flow, Exception> {
        let outcome = match self.nested(code, body, scope) {
            Ok(Flow::Normal) => self.nested(code, else_body, scope),
            Ok(flow) => Ok(flow),
            Err(exception) => self.handle(code, exception, handlers, scope),
        };
        if finally_body.is_empty() {
            return outcome;
        }
        match self.nested(code, finally_body, scope)? {
            Flow::Normal => outcome,
            // A finally body that leaves overrides what the body did.
            other => Ok(other),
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
            self.handling.push(exception.clone());
            let result = self.block(code, &handler.body, &inner);
            self.handling.pop();
            return result;
        }
        Err(exception)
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

/// Whether a break or continue with `target` is for the loop labelled `label`.
fn ours(target: &Option<String>, label: &Option<String>) -> bool {
    target.is_none() || target == label
}
