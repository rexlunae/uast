//! Evaluating expressions.

use crate::callee::Callee;
use crate::cell_value::CellValue;
use crate::channel_value::ChannelValue;
use crate::decimal_value::DecimalValue;
use crate::handle_value::HandleValue;
use crate::optional_value::OptionalValue;
use crate::shared_ref::SharedRef;
use crate::variant_value::VariantValue;
use crate::weak_ref::WeakRef;
use crate::{
    Arguments, Binding, Class, Code, ErrorKind, Exception, Fault, Flow, Interpreter, Map, Protocol,
    Scope, Traced, Value,
};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use uast_semantic::{
    Argument, BinaryOp, Expression, ExpressionKind as K, Literal, UnaryOp, ValueType,
};

impl Interpreter {
    pub(crate) fn expression(
        &mut self,
        code: &Rc<Code>,
        expression: &Expression,
        scope: &Rc<Scope>,
    ) -> Result<Value, Exception> {
        // However deep the program nests or recurses, the stack grows.
        let result = crate::stack::guarded(|| self.evaluate(code, expression, scope));
        if expression.span.end > 0 {
            result.at(scope, expression.span.start)
        } else {
            result
        }
    }

    fn evaluate(
        &mut self,
        code: &Rc<Code>,
        expression: &Expression,
        scope: &Rc<Scope>,
    ) -> Result<Value, Exception> {
        Ok(match &expression.kind {
            // A string or a number is made from its text once for the
            // program: the same one each time the literal is evaluated.
            K::Literal(literal @ (Literal::Unit | Literal::Boolean(_))) => self.literal(literal)?,
            K::Literal(literal) => match code.literal_value(literal) {
                Some(value) => value,
                None => {
                    let value = self.literal(literal)?;
                    code.keep_literal(literal, &value);
                    value
                }
            },
            K::Name(name) => self.lookup(name, scope)?,
            K::Binary { op, left, right } => {
                let left = self.expression(code, left, scope)?;
                match op {
                    BinaryOp::And if !self.truth(&left)? => left,
                    BinaryOp::Or if self.truth(&left)? => left,
                    BinaryOp::And | BinaryOp::Or => self.expression(code, right, scope)?,
                    _ => {
                        let right = self.expression(code, right, scope)?;
                        self.binary(*op, &left, &right)?
                    }
                }
            }
            K::Unary { op, operand } => {
                let operand = self.expression(code, operand, scope)?;
                self.unary(*op, &operand)?
            }
            K::Call {
                function,
                arguments,
            } => {
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.expression(code, argument, scope)?);
                }
                match crate::machine::Operation::of_call(function) {
                    Some(Some(operation)) => return self.machine_operation(operation, values),
                    Some(None) => {
                        return Err(self
                            .error(ErrorKind::Name, &format!("no machine operation {function}")));
                    }
                    None => {}
                }
                let callee = self.callee(code, function, scope)?;
                self.call(&callee, Arguments::new(values))?
            }
            K::Convert { to, value } => {
                let value = self.expression(code, value, scope)?;
                self.convert(*to, value)?
            }
            K::Field { value, field } => {
                let value = self.expression(code, value, scope)?;
                self.member(&value, field)?
            }
            K::Index { value, index } => {
                let value = self.expression(code, value, scope)?;
                let index = self.expression(code, index, scope)?;
                self.index(&value, &index)?
            }
            K::Record { fields, .. } | K::New { fields, .. } => {
                let mut map = Map::new();
                for (name, value) in fields {
                    let value = self.expression(code, value, scope)?;
                    map.insert_str(name, value);
                }
                Value::map(map)
            }
            K::Array { elements, .. } => {
                let mut list = vec![];
                for (at, value) in elements {
                    let value = self.expression(code, value, scope)?;
                    let at = *at as usize;
                    if list.len() <= at {
                        list.resize(at + 1, Value::None);
                    }
                    list[at] = value;
                }
                Value::list(list)
            }
            K::Sequence { elements, .. } => Value::list(self.expressions(code, elements, scope)?),
            K::Tuple { elements } => Value::tuple(self.expressions(code, elements, scope)?),
            K::Length { value, .. } => {
                let value = self.expression(code, value, scope)?;
                Value::Int(self.length(&value)? as i128)
            }
            K::Zero(value_type) => match value_type {
                ValueType::Integer | ValueType::Fixed { .. } => Value::Int(0),
                ValueType::Float | ValueType::Float32 => Value::Float(0.0),
                ValueType::Boolean => Value::Bool(false),
                ValueType::String => Value::str(""),
                ValueType::Unit | ValueType::Dynamic => Value::None,
                other => {
                    return Err(self.error(
                        ErrorKind::Unsupported,
                        &format!("a zero {other:?}: the evaluator has no memory layouts"),
                    ));
                }
            },
            K::Load { .. }
            | K::Address(_)
            | K::Target { .. }
            | K::Own { .. }
            | K::Repeat { .. }
            | K::Resize { .. }
            | K::Text { .. }
            | K::Measure { .. }
            | K::Count { .. }
            | K::Duplicate { .. }
            | K::Move { .. }
            | K::Borrow { .. } => {
                return Err(self.error(
                    ErrorKind::Unsupported,
                    "a memory load or address: the evaluator has no memory",
                ));
            }
            // A map's keys are data, not its members.
            K::Map { entries } => {
                let mut map = Map::data();
                for (key, value) in entries {
                    let key = self.expression(code, key, scope)?;
                    let value = self.expression(code, value, scope)?;
                    self.map_entry(&mut map, key, value)?;
                }
                Value::map(map)
            }
            K::Function { name } | K::FunctionAddress { name } => {
                self.closure(code, name, scope)?
            }
            // Outside memory, a function's address is the function.
            K::CallAddress {
                address, arguments, ..
            } => {
                let callee = self.expression(code, address, scope)?;
                let arguments: Vec<uast_semantic::Argument> = arguments
                    .iter()
                    .cloned()
                    .map(uast_semantic::Argument::Positional)
                    .collect();
                let arguments = self.arguments(code, None, &arguments, scope)?;
                self.call(&callee, arguments)?
            }
            // A member called where it is read: a method is called with
            // its object, without the two being bound into a value first.
            K::Invoke { callee, arguments } => match &callee.kind {
                K::Field { value, field } => {
                    let found = match self.expression(code, value, scope) {
                        Ok(value) => self.callee_member(&value, field),
                        Err(e) => Err(e),
                    };
                    let found = if callee.span.end > 0 {
                        found.at(scope, callee.span.start)?
                    } else {
                        found?
                    };
                    match found {
                        Callee::Method { receiver, function } => {
                            let arguments =
                                self.arguments(code, Some(receiver), arguments, scope)?;
                            self.call(&function, arguments)?
                        }
                        Callee::Read(callee) => {
                            let arguments = self.arguments(code, None, arguments, scope)?;
                            self.call(&callee, arguments)?
                        }
                    }
                }
                _ => {
                    let callee = self.expression(code, callee, scope)?;
                    let arguments = self.arguments(code, None, arguments, scope)?;
                    self.call(&callee, arguments)?
                }
            },
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => {
                let condition = self.expression(code, condition, scope)?;
                if self.truth(&condition)? {
                    self.expression(code, then_value, scope)?
                } else {
                    self.expression(code, else_value, scope)?
                }
            }
            K::Slice {
                value,
                start,
                stop,
                step,
            } => {
                let value = self.expression(code, value, scope)?;
                let bound = |this: &mut Self, e: &Option<Box<Expression>>| match e {
                    Some(e) => this.expression(code, e, scope).map(Some),
                    None => Ok(None),
                };
                let start = bound(self, start)?;
                let stop = bound(self, stop)?;
                let step = bound(self, step)?;
                self.slice(&value, start, stop, step)?
            }
            K::Import { module } => self.import(module)?,
            K::Namespace { body } => self.namespace(code, scope, |this, code, inner| {
                this.block(code, body, inner)
            })?,
            K::Class {
                name,
                bases,
                members,
                constructor,
            } => {
                let mut classes = Vec::with_capacity(bases.len());
                for base in bases {
                    let given = self.expression(code, base, scope)?;
                    self.class_bases(&mut classes, given)?;
                }
                let members = self.expression(code, members, scope)?;
                self.class(name, classes, &members, constructor)?
            }
            K::Assign { name, value } => {
                let value = self.expression(code, value, scope)?;
                scope.bind(name, value.clone());
                value
            }
            K::Bound { name } => Value::Bool(self.bound(name, scope)),
            K::CheckedBinary {
                op,
                left,
                right,
                mode,
                ..
            } => {
                let l = self.expression(code, left, scope)?;
                let r = self.expression(code, right, scope)?;
                let (Value::Int(a), Value::Int(b)) = (&l, &r) else {
                    return Err(self.error(
                        ErrorKind::Type,
                        "checked binary arithmetic requires integer operands",
                    ));
                };
                self.eval_fixed_checked_binary(*op, *mode, *a, *b, 128, true)?
            }
            K::CheckedUnary {
                op, operand, mode, ..
            } => {
                let v = self.expression(code, operand, scope)?;
                let Value::Int(a) = v else {
                    return Err(self.error(
                        ErrorKind::Type,
                        "checked unary arithmetic requires an integer operand",
                    ));
                };
                self.eval_fixed_checked_unary(*op, *mode, a, 128, true)?
            }
            K::Variant {
                value_type,
                variant,
                fields,
            } => {
                let mut evaluated = Vec::with_capacity(fields.len());
                for (name, expr) in fields {
                    evaluated.push((name.clone(), self.expression(code, expr, scope)?));
                }
                Value::Opaque(Rc::new(VariantValue {
                    value_type: *value_type,
                    variant: variant.clone(),
                    fields: evaluated,
                }))
            }
            K::Some { value, .. } => {
                let v = self.expression(code, value, scope)?;
                Value::Opaque(Rc::new(OptionalValue(Some(v))))
            }
            K::None { .. } => Value::Opaque(Rc::new(OptionalValue(None))),
            K::Closure {
                function, captures, ..
            } => {
                let captured_scope = Scope::child(scope);
                for cap in captures {
                    let v = self.lookup(&cap.name, scope)?;
                    captured_scope.define(&cap.name, v);
                }
                self.closure(code, function, &captured_scope)?
            }
            K::CallValue { callee, arguments } => {
                let target = self.expression(code, callee, scope)?;
                let positional = self.expressions(code, arguments, scope)?;
                self.call(
                    &target,
                    Arguments {
                        positional,
                        keywords: vec![],
                    },
                )?
            }
            K::Share { value, .. } => {
                let v = self.expression(code, value, scope)?;
                Value::Opaque(Rc::new(SharedRef(Rc::new(RefCell::new(v)))))
            }
            K::CloneRef { reference } => {
                let r = self.expression(code, reference, scope)?;
                if let Value::Opaque(op) = &r {
                    if let Some(s) = op.downcast_ref::<SharedRef>() {
                        Value::Opaque(Rc::new(s.clone()))
                    } else if let Some(w) = op.downcast_ref::<WeakRef>() {
                        Value::Opaque(Rc::new(w.clone()))
                    } else {
                        r
                    }
                } else {
                    r
                }
            }
            K::Downgrade { reference, .. } => {
                let r = self.expression(code, reference, scope)?;
                let Value::Opaque(op) = &r else {
                    return Err(
                        self.error(ErrorKind::Type, "Downgrade requires a shared reference")
                    );
                };
                let Some(shared) = op.downcast_ref::<SharedRef>() else {
                    return Err(
                        self.error(ErrorKind::Type, "Downgrade requires a shared reference")
                    );
                };
                Value::Opaque(Rc::new(WeakRef(Rc::downgrade(&shared.0))))
            }
            K::Upgrade { reference, .. } => {
                let r = self.expression(code, reference, scope)?;
                let Value::Opaque(op) = &r else {
                    return Err(self.error(ErrorKind::Type, "Upgrade requires a weak reference"));
                };
                let Some(weak) = op.downcast_ref::<WeakRef>() else {
                    return Err(self.error(ErrorKind::Type, "Upgrade requires a weak reference"));
                };
                let upgraded = weak
                    .0
                    .upgrade()
                    .map(|rc| Value::Opaque(Rc::new(SharedRef(rc))));
                Value::Opaque(Rc::new(OptionalValue(upgraded)))
            }
            K::CellNew { value, .. } => {
                let v = self.expression(code, value, scope)?;
                Value::Opaque(Rc::new(CellValue(RefCell::new(v))))
            }
            K::CellGet { cell } => {
                let c = self.expression(code, cell, scope)?;
                let c = match &c {
                    Value::Opaque(op) => {
                        if let Some(s) = op.downcast_ref::<SharedRef>() {
                            s.0.borrow().clone()
                        } else {
                            c
                        }
                    }
                    _ => c,
                };
                let Value::Opaque(op) = &c else {
                    return Err(self.error(ErrorKind::Type, "CellGet requires a Cell"));
                };
                let Some(cv) = op.downcast_ref::<CellValue>() else {
                    return Err(self.error(ErrorKind::Type, "CellGet requires a Cell"));
                };
                cv.0.borrow().clone()
            }
            K::CellSet { cell, value } => {
                let c = self.expression(code, cell, scope)?;
                let v = self.expression(code, value, scope)?;
                let c = match &c {
                    Value::Opaque(op) => {
                        if let Some(s) = op.downcast_ref::<SharedRef>() {
                            s.0.borrow().clone()
                        } else {
                            c
                        }
                    }
                    _ => c,
                };
                let Value::Opaque(op) = &c else {
                    return Err(self.error(ErrorKind::Type, "CellSet requires a Cell"));
                };
                let Some(cv) = op.downcast_ref::<CellValue>() else {
                    return Err(self.error(ErrorKind::Type, "CellSet requires a Cell"));
                };
                *cv.0.borrow_mut() = v;
                Value::None
            }
            K::IsInstance { value, target } => {
                let v = self.expression(code, value, scope)?;
                Value::Bool(value_matches_semantic_type(code, &v, *target))
            }
            K::Downcast { value, target, .. } => {
                let v = self.expression(code, value, scope)?;
                let matched = value_matches_semantic_type(code, &v, *target).then_some(v);
                Value::Opaque(Rc::new(OptionalValue(matched)))
            }
            K::Await { future } => {
                // Eagerly evaluated future value passes directly through.
                self.expression(code, future, scope)?
            }
            K::Yield { value } => {
                let v = self.expression(code, value, scope)?;
                self.suspend(v)?;
                Value::None
            }
            K::Atomic { .. } | K::VolatileLoad { .. } => {
                return Err(self.error(
                    ErrorKind::Unsupported,
                    "atomic and volatile memory operations require byte-addressed memory lowering",
                ));
            }
            K::Spawn {
                callee, arguments, ..
            } => {
                let target = self.expression(code, callee, scope)?;
                let positional = self.expressions(code, arguments, scope)?;
                let result = self.call(
                    &target,
                    Arguments {
                        positional,
                        keywords: vec![],
                    },
                )?;
                Value::Opaque(Rc::new(HandleValue(RefCell::new(Some(result)))))
            }
            K::Join { handle } => {
                let h = self.expression(code, handle, scope)?;
                let Value::Opaque(op) = &h else {
                    return Err(self.error(ErrorKind::Type, "Join requires a ThreadHandle"));
                };
                let Some(hv) = op.downcast_ref::<HandleValue>() else {
                    return Err(self.error(ErrorKind::Type, "Join requires a ThreadHandle"));
                };
                hv.0.borrow_mut()
                    .take()
                    .ok_or_else(|| self.error(ErrorKind::Runtime, "thread handle already joined"))?
            }
            K::ChannelNew { value_type } => {
                let capacity = match value_type {
                    ValueType::Aggregate(id) | ValueType::Reference(id) => {
                        match code.program().definition(*id) {
                            Some(uast_semantic::TypeDefinition::Channel { capacity, .. }) => {
                                *capacity
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                Value::Opaque(Rc::new(ChannelValue {
                    queue: RefCell::new(VecDeque::new()),
                    capacity,
                }))
            }
            K::Send { channel, value } => {
                let ch = self.expression(code, channel, scope)?;
                let v = self.expression(code, value, scope)?;
                let Value::Opaque(op) = &ch else {
                    return Err(self.error(ErrorKind::Type, "Send requires a Channel"));
                };
                let Some(chan) = op.downcast_ref::<ChannelValue>() else {
                    return Err(self.error(ErrorKind::Type, "Send requires a Channel"));
                };
                let full = chan
                    .capacity
                    .is_some_and(|cap| cap > 0 && chan.queue.borrow().len() as u64 >= cap);
                if full {
                    return Err(self.error(ErrorKind::Runtime, "channel is at capacity"));
                }
                chan.queue.borrow_mut().push_back(v);
                Value::None
            }
            K::Receive { channel, .. } => {
                let ch = self.expression(code, channel, scope)?;
                let Value::Opaque(op) = &ch else {
                    return Err(self.error(ErrorKind::Type, "Receive requires a Channel"));
                };
                let Some(chan) = op.downcast_ref::<ChannelValue>() else {
                    return Err(self.error(ErrorKind::Type, "Receive requires a Channel"));
                };
                let item = chan.queue.borrow_mut().pop_front();
                Value::Opaque(Rc::new(OptionalValue(item)))
            }
            K::TypedTuple { elements, .. } => {
                Value::tuple(self.expressions(code, elements, scope)?)
            }
            K::TypedMap { entries, .. } => {
                let mut map = Map::new();
                for (k, v) in entries {
                    let k = self.expression(code, k, scope)?;
                    let v = self.expression(code, v, scope)?;
                    self.map_entry(&mut map, k, v)?;
                }
                Value::map(map)
            }
            K::SetLiteral { elements, .. } => {
                let mut map = Map::new();
                for el in elements {
                    let k = self.expression(code, el, scope)?;
                    self.map_entry(&mut map, k, Value::Bool(true))?;
                }
                Value::map(map)
            }
            K::MapGet { map, key, .. } => {
                let m = self.expression(code, map, scope)?;
                let k = self.expression(code, key, scope)?;
                let Value::Map(m) = m else {
                    return Err(self.error(ErrorKind::Type, "MapGet requires a Mapping"));
                };
                let key = self.key_for(&k, &m.borrow())?;
                let found = m
                    .borrow()
                    .get(&key)
                    .map_err(|kind| self.error(kind, "invalid map key"))?;
                Value::Opaque(Rc::new(OptionalValue(found)))
            }
            K::MapContains { container, key } => {
                let c = self.expression(code, container, scope)?;
                let k = self.expression(code, key, scope)?;
                let Value::Map(m) = c else {
                    return Err(
                        self.error(ErrorKind::Type, "MapContains requires a Mapping or Set")
                    );
                };
                let key = self.key_for(&k, &m.borrow())?;
                let present = m
                    .borrow()
                    .get(&key)
                    .map_err(|kind| self.error(kind, "invalid map key"))?
                    .is_some();
                Value::Bool(present)
            }
            K::ContainerLen { container, .. } => {
                let c = self.expression(code, container, scope)?;
                let len = match c {
                    Value::Map(m) => m.borrow().len(),
                    Value::List(l) => l.borrow().len(),
                    Value::Tuple(t) => t.len(),
                    Value::Str(s) => s.chars().count(),
                    Value::Bytes(b) => b.len(),
                    other => {
                        return Err(self.error(
                            ErrorKind::Type,
                            &format!("no container length for {}", other.kind_name()),
                        ));
                    }
                };
                Value::Int(len as i128)
            }
        })
    }

    /// What a call of `function` by name calls: the variable of that name,
    /// the function of `code` of that name, or what the host binds to it.
    pub fn callee(
        &mut self,
        code: &Rc<Code>,
        function: &str,
        scope: &Rc<Scope>,
    ) -> Result<Value, Exception> {
        match scope.lookup(function) {
            Some(callee) => Ok(callee),
            None if code.function(function).is_some() => self.closure(code, function, &root(scope)),
            None => self.lookup(function, scope),
        }
    }

    /// Sets `key` to `value` in `map`, a map being made.
    pub fn map_entry(&mut self, map: &mut Map, key: Value, value: Value) -> Result<(), Exception> {
        let key = self.key_for(&key, map)?;
        if map.insert(key.clone(), value).is_err() {
            return Err(self.fault(Fault::NoKey { key }));
        }
        Ok(())
    }

    /// The members a namespace's body binds, as a map: `body` is run in a
    /// new scope for them, nested in `scope`.
    pub fn namespace(
        &mut self,
        code: &Rc<Code>,
        scope: &Rc<Scope>,
        body: impl FnOnce(&mut Self, &Rc<Code>, &Rc<Scope>) -> Result<Flow, Exception>,
    ) -> Result<Value, Exception> {
        let inner = Scope::members(scope);
        // The class body's scope is where code it runs (eval, exec,
        // locals) runs.
        let depth = self.calls.len();
        self.calls.push(inner.clone());
        let flow = crate::stack::guarded(|| body(self, code, &inner));
        self.calls.truncate(depth);
        flow?;
        let mut map = Map::new();
        for (name, value) in inner.bindings() {
            map.insert_str(&name, value);
        }
        Ok(Value::map(map))
    }

    /// Adds what one base expression of a class gave to its bases: a class,
    /// or each class of a tuple.
    pub fn class_bases(
        &mut self,
        classes: &mut Vec<Rc<Class>>,
        given: Value,
    ) -> Result<(), Exception> {
        let several = match given {
            Value::Tuple(t) => t.to_vec(),
            one => vec![one],
        };
        for base in several {
            match base {
                Value::Class(class) => classes.push(class),
                other => {
                    return Err(self.error(
                        ErrorKind::Type,
                        &format!("a class cannot derive from a {}", other.kind_name()),
                    ));
                }
            }
        }
        Ok(())
    }

    /// A new class `name` deriving from `bases`, with the entries of the
    /// map `members` as its members.
    pub fn class(
        &mut self,
        name: &str,
        bases: Vec<Rc<Class>>,
        members: &Value,
        constructor: &str,
    ) -> Result<Value, Exception> {
        let members = match members {
            Value::Map(map) => map.borrow().clone(),
            other => {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("a class's members are a map, not a {}", other.kind_name()),
                ));
            }
        };
        let class = Class {
            name: Rc::from(name),
            bases,
            members: RefCell::new(members),
            constructor: Rc::from(constructor),
            resolution: Default::default(),
        };
        if class.linearize().is_none() {
            let bases: Vec<&str> = class.bases.iter().map(|b| &*b.name).collect();
            return Err(self.error(
                ErrorKind::Type,
                &format!(
                    "Cannot create a consistent method resolution order (MRO) for bases {}",
                    bases.join(", ")
                ),
            ));
        }
        // Its methods close over the scope it was made in, which holds it:
        // watched, so that the cycle is freed.
        let class = Value::Class(Rc::new(class));
        self.track(&class);
        Ok(class)
    }

    /// Whether `name` has a value: as a variable `scope` sees, or as a name
    /// the host binds.
    pub fn bound(&mut self, name: &str, scope: &Scope) -> bool {
        match scope.binding(name) {
            Some(found) => matches!(found, Binding::Value(_)),
            None => self.host().global(name).is_some() || self.host().global_module(name).is_some(),
        }
    }

    fn expressions(
        &mut self,
        code: &Rc<Code>,
        expressions: &[Expression],
        scope: &Rc<Scope>,
    ) -> Result<Vec<Value>, Exception> {
        let mut values = Vec::with_capacity(expressions.len());
        for e in expressions {
            values.push(self.expression(code, e, scope)?);
        }
        Ok(values)
    }

    /// The values of a call's `arguments`, after `first` when the callee
    /// receives one before them (a method, its object).
    fn arguments(
        &mut self,
        code: &Rc<Code>,
        first: Option<Value>,
        arguments: &[Argument],
        scope: &Rc<Scope>,
    ) -> Result<Arguments, Exception> {
        let mut out = Arguments::default();
        out.positional
            .reserve_exact(arguments.len() + usize::from(first.is_some()));
        out.positional.extend(first);
        for argument in arguments {
            match argument {
                Argument::Positional(e) => out.positional.push(self.expression(code, e, scope)?),
                Argument::Keyword(name, e) => {
                    let value = self.expression(code, e, scope)?;
                    out.keywords.push((crate::interned::interned(name), value));
                }
                Argument::Spread(e) => {
                    let value = self.expression(code, e, scope)?;
                    out.positional.extend(self.elements(&value)?);
                }
                Argument::SpreadKeywords(e) => {
                    let value = self.expression(code, e, scope)?;
                    self.spread_keywords(&mut out, &value)?;
                }
            }
        }
        Ok(out)
    }

    /// Adds the entries of the mapping `value` to `arguments` as keyword
    /// arguments: a map's own entries; an object extending the host's map
    /// (a Python dict subclass), whose map's, unless its class says how it
    /// is iterated; otherwise each of the keys its class gives, with the
    /// value indexing gives for it.
    pub fn spread_keywords(
        &mut self,
        arguments: &mut Arguments,
        value: &Value,
    ) -> Result<(), Exception> {
        let map = match value {
            Value::Map(map) => map.clone(),
            _ => match self.extended_map(value) {
                Some(map) => map,
                None => return self.spread_mapping(arguments, value),
            },
        };
        let entries: Vec<_> = map
            .borrow()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (key, value) in entries {
            let Value::Str(name) = key else {
                return Err(self.error(ErrorKind::Type, "keyword names are strings"));
            };
            arguments.keywords.push((name, value));
        }
        Ok(())
    }

    /// The host's map an object extends, when its class does not say how
    /// it is iterated (which would make its entries the class's to give):
    /// any member of that name, a function, a static or class method, or
    /// `None`, is the class's say.
    fn extended_map(&mut self, value: &Value) -> Option<Rc<RefCell<Map>>> {
        let Value::Object(object) = value else {
            return None;
        };
        let iterated = self.host().protocol_method(Protocol::Iterate);
        if iterated.is_some_and(|name| object.class.member(name).is_some()) {
            return None;
        }
        match self.host().unwrap(value) {
            Some(Value::Map(map)) => Some(map),
            _ => None,
        }
    }

    /// Spreads a mapping: its keys, read as any member is (its class's,
    /// inherited from the host's own types, its own field, or through an
    /// accessor), each with the value indexing the mapping by it gives.
    fn spread_mapping(
        &mut self,
        arguments: &mut Arguments,
        value: &Value,
    ) -> Result<(), Exception> {
        let not_mapping = |i: &mut Self| {
            i.error(
                ErrorKind::Type,
                &format!(
                    "keyword arguments come from a mapping, not a {}",
                    value.kind_name()
                ),
            )
        };
        let Some(name) = self.host().protocol_method(Protocol::Keys) else {
            return Err(not_mapping(self));
        };
        let keys = match self.member(value, name) {
            Ok(keys) => keys,
            Err(e) if self.host().is_kind(&e.value, ErrorKind::Attribute) => {
                return Err(not_mapping(self));
            }
            Err(e) => return Err(e),
        };
        let keys = self.call(&keys, Arguments::default())?;
        for key in self.elements(&keys)? {
            let Value::Str(name) = &key else {
                return Err(self.error(ErrorKind::Type, "keyword names are strings"));
            };
            let item = self.index(value, &key)?;
            arguments.keywords.push((name.clone(), item));
        }
        Ok(())
    }

    /// The value the variable `name` has in `scope` or a scope around it,
    /// `None` when it is no variable there or one outside functions that
    /// has no value now, and an error for a function's variable that has
    /// none.
    pub(crate) fn held(&mut self, name: &str, scope: &Scope) -> Result<Option<Value>, Exception> {
        match scope.binding(name) {
            Some(Binding::Value(value)) => Ok(Some(value)),
            Some(Binding::Unbound) => Err(self.fault(Fault::Unbound {
                name: name.to_string(),
            })),
            Some(Binding::UnboundFree) => Err(self.fault(Fault::UnboundFree {
                name: name.to_string(),
            })),
            None => Ok(None),
        }
    }

    /// The value of `name` in `scope`, or the host's.
    pub fn lookup(&mut self, name: &str, scope: &Rc<Scope>) -> Result<Value, Exception> {
        if let Some(value) = self.held(name, scope)? {
            return Ok(value);
        }
        if let Some(value) = self.host().global(name) {
            return Ok(value);
        }
        if let Some(module) = self.host().global_module(name) {
            let module = self.import(&module)?;
            let value = self.member(&module, name)?;
            self.host().bind_global(name, value.clone());
            return Ok(value);
        }
        Err(self.fault(Fault::Name {
            name: name.to_string(),
        }))
    }

    pub(crate) fn eval_literal(&mut self, literal: &Literal) -> Result<Value, Exception> {
        self.literal(literal)
    }

    fn literal(&mut self, literal: &Literal) -> Result<Value, Exception> {
        Ok(match literal {
            // An unsigned 128-bit value above the signed range is held as
            // its signed reading, as the machine operations take it.
            Literal::Fixed {
                value: text,
                bits: 128,
                signedness: uast_semantic::Signedness::Unsigned,
            } if parse_integer(text).is_none() => match parse_unsigned(text) {
                Some(u) => Value::Int(u as i128),
                None => {
                    return Err(self.error(ErrorKind::Overflow, &format!("the integer {text}")));
                }
            },
            Literal::Integer(text) | Literal::Fixed { value: text, .. } => {
                match parse_integer(text) {
                    Some(i) => Value::Int(i),
                    None => {
                        return Err(self.error(ErrorKind::Overflow, &format!("the integer {text}")));
                    }
                }
            }
            Literal::Float(text) => match text.replace('_', "").parse::<f64>() {
                Ok(f) => Value::Float(f),
                Err(_) => return Err(self.error(ErrorKind::Value, &format!("the float {text}"))),
            },
            Literal::Boolean(b) => Value::Bool(*b),
            Literal::String(s) => Value::str(s),
            Literal::Bytes(b) => Value::bytes(b),
            Literal::Char(c) => Value::str(c.to_string()),
            Literal::Decimal { value, scale, .. } => match DecimalValue::parse(value, *scale) {
                Some(d) => Value::Opaque(Rc::new(d)),
                None => return Err(self.error(ErrorKind::Value, &format!("the decimal {value}"))),
            },
            Literal::Unit => Value::None,
        })
    }

    /// `op` of `operand`.
    pub fn unary(&mut self, op: UnaryOp, operand: &Value) -> Result<Value, Exception> {
        if op == UnaryOp::Not {
            return Ok(Value::Bool(!self.truth(operand)?));
        }
        // The member of the object's class, bound as reading it from the
        // object binds it (a static method is given nothing, a class
        // method the class).
        if let Some(name) = self.host().unary_method(op)
            && let Some(member) = self.special_member(operand, name)?
        {
            return self.call(&member, crate::Arguments::new(vec![]));
        }
        // An object extending a number with no member of its own for `op`
        // is that number to it, as the result is (`-I(2)` of an int
        // subclass is the int -2). What the number it extends refuses, it
        // refuses as itself.
        let number = match operand {
            Value::Object(_) => self.host().unwrap(operand),
            _ => None,
        };
        let value = number.as_ref().unwrap_or(operand);
        Ok(match (op, value) {
            (UnaryOp::Negate, Value::Int(i)) => match i.checked_neg() {
                Some(i) => Value::Int(i),
                None => return Err(self.error(ErrorKind::Overflow, "negation")),
            },
            (UnaryOp::Negate, Value::Opaque(op)) if op.downcast_ref::<DecimalValue>().is_some() => {
                let d = op.downcast_ref::<DecimalValue>().expect("checked");
                match d.neg() {
                    Some(neg) => Value::Opaque(Rc::new(neg)),
                    None => return Err(self.error(ErrorKind::Overflow, "decimal negation")),
                }
            }
            (UnaryOp::Negate, Value::Bool(b)) => Value::Int(-i128::from(*b)),
            (UnaryOp::Negate, Value::Float(f)) => Value::Float(-f),
            (UnaryOp::BitNot, Value::Int(i)) => Value::Int(!i),
            (UnaryOp::BitNot, Value::Bool(b)) => Value::Int(!i128::from(*b)),
            (op, _) => {
                return Err(self.fault(Fault::Unary {
                    op,
                    operand: operand.clone(),
                }));
            }
        })
    }
}

/// The outermost scope `scope` is nested in.
fn root(scope: &Rc<Scope>) -> Rc<Scope> {
    let mut at = scope.clone();
    while let Some(parent) = at.parent.clone() {
        at = parent;
    }
    at
}

/// A decimal, `0x`, `0o` or `0b` integer, with `_` separators allowed.
/// An unsigned literal's value up to `u128::MAX`, in the radixes
/// [`parse_integer`] reads.
fn parse_unsigned(text: &str) -> Option<u128> {
    let text = text.replace('_', "").to_ascii_lowercase();
    let digits = text.strip_prefix('+').unwrap_or(&text);
    let (radix, digits) = [("0x", 16), ("0o", 8), ("0b", 2)]
        .into_iter()
        .find_map(|(prefix, radix)| digits.strip_prefix(prefix).map(|d| (radix, d)))
        .unwrap_or((10, digits));
    if digits.is_empty() || digits.starts_with(['-', '+']) {
        return None;
    }
    u128::from_str_radix(digits, radix).ok()
}

pub fn parse_integer(text: &str) -> Option<i128> {
    let text = text.replace('_', "");
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text.strip_prefix('+').unwrap_or(&text)),
    };
    let lower = digits.to_ascii_lowercase();
    let (radix, digits) = if let Some(hex) = lower.strip_prefix("0x") {
        (16, hex)
    } else if let Some(oct) = lower.strip_prefix("0o") {
        (8, oct)
    } else if let Some(bin) = lower.strip_prefix("0b") {
        (2, bin)
    } else {
        (10, lower.as_str())
    };
    if digits.is_empty() || digits.starts_with(['-', '+']) {
        return None;
    }
    // Parsed with its sign, so the most negative value fits.
    i128::from_str_radix(&format!("{sign}{digits}"), radix).ok()
}

/// Runtime check for `IsInstance` and `Downcast` against a semantic [`ValueType`].
fn value_matches_semantic_type(code: &Code, value: &Value, target: ValueType) -> bool {
    match target {
        ValueType::Dynamic => true,
        ValueType::Never => false,
        ValueType::Unit => matches!(value, Value::None),
        ValueType::Boolean => matches!(value, Value::Bool(_)),
        ValueType::Integer | ValueType::Pointer => matches!(value, Value::Int(_)),
        ValueType::Fixed { bits, signedness } => match value {
            Value::Int(n) => {
                if signedness == uast_semantic::Signedness::Signed {
                    if bits >= 128 {
                        true
                    } else {
                        let min = -(1i128 << (bits - 1));
                        let max = (1i128 << (bits - 1)) - 1;
                        *n >= min && *n <= max
                    }
                } else if bits >= 128 {
                    true
                } else {
                    let max = (1i128 << bits) - 1;
                    *n >= 0 && *n <= max
                }
            }
            _ => false,
        },
        ValueType::Float | ValueType::Float32 | ValueType::Float16 | ValueType::Float128 => {
            matches!(value, Value::Float(_))
        }
        ValueType::String => matches!(value, Value::Str(_)),
        ValueType::Char => matches!(value, Value::Str(s) if s.chars().count() == 1),
        ValueType::Bytes => matches!(value, Value::Bytes(_)),
        ValueType::Decimal { .. } => {
            matches!(value, Value::Opaque(op) if op.downcast_ref::<DecimalValue>().is_some())
        }
        ValueType::Aggregate(id) | ValueType::Reference(id) => {
            let Some(def) = code.program().definition(id) else {
                return false;
            };
            match def {
                uast_semantic::TypeDefinition::Enum { .. } => matches!(
                    value,
                    Value::Opaque(op)
                        if op
                            .downcast_ref::<VariantValue>()
                            .is_some_and(|vv| vv.value_type == target)
                ),
                uast_semantic::TypeDefinition::Optional { .. } => matches!(
                    value,
                    Value::Opaque(op) if op.downcast_ref::<OptionalValue>().is_some()
                ),
                uast_semantic::TypeDefinition::Tuple { elements } => match value {
                    Value::Tuple(els) => {
                        els.len() == elements.len()
                            && els
                                .iter()
                                .zip(elements.iter())
                                .all(|(v, ty)| value_matches_semantic_type(code, v, *ty))
                    }
                    _ => false,
                },
                uast_semantic::TypeDefinition::Mapping { .. }
                | uast_semantic::TypeDefinition::Set { .. } => matches!(value, Value::Map(_)),
                uast_semantic::TypeDefinition::List { .. } => matches!(value, Value::List(_)),
                uast_semantic::TypeDefinition::Cell { .. } => matches!(
                    value,
                    Value::Opaque(op) if op.downcast_ref::<CellValue>().is_some()
                ),
                uast_semantic::TypeDefinition::Channel { .. } => matches!(
                    value,
                    Value::Opaque(op) if op.downcast_ref::<ChannelValue>().is_some()
                ),
                uast_semantic::TypeDefinition::ThreadHandle { .. } => matches!(
                    value,
                    Value::Opaque(op) if op.downcast_ref::<HandleValue>().is_some()
                ),
                uast_semantic::TypeDefinition::Access { hold, .. } => match hold {
                    uast_semantic::Hold::Shared { .. } => matches!(
                        value,
                        Value::Opaque(op) if op.downcast_ref::<SharedRef>().is_some()
                    ),
                    uast_semantic::Hold::Weak { .. } => matches!(
                        value,
                        Value::Opaque(op) if op.downcast_ref::<WeakRef>().is_some()
                    ),
                    _ => matches!(value, Value::Int(_) | Value::Object(_)),
                },
                uast_semantic::TypeDefinition::Function { .. } => {
                    matches!(value, Value::Function(_) | Value::Native(_))
                }
                uast_semantic::TypeDefinition::Generator { .. } => matches!(
                    value,
                    Value::Opaque(op) if op.downcast_ref::<crate::Generator>().is_some()
                ),
                uast_semantic::TypeDefinition::Record { .. }
                | uast_semantic::TypeDefinition::Array { .. }
                | uast_semantic::TypeDefinition::Interface { .. } => {
                    matches!(value, Value::Int(_) | Value::Object(_))
                }
                _ => false,
            }
        }
        ValueType::Vector { .. }
        | ValueType::FloatVector { .. }
        | ValueType::Complex { .. }
        | ValueType::TypeParam(_) => false,
    }
}
