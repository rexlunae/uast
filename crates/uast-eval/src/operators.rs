//! Binary operators.

use crate::decimal_value::DecimalValue;
use crate::number::{Number, number};
use crate::right_turn::RightTurn;
use crate::{ErrorKind, Exception, Fault, Inherited, Interpreter, Value, value::equal};
use std::cmp::Ordering;
use std::rc::Rc;
use uast_semantic::BinaryOp;

impl Interpreter {
    /// `left op right`, for every operator but the short-circuiting `And` and `Or`.
    pub fn binary(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Result<Value, Exception> {
        if matches!(left, Value::Object(_) | Value::Class(_))
            || matches!(right, Value::Object(_) | Value::Class(_))
        {
            if let Some(result) = self.overloaded(op, left, right)? {
                return Ok(result);
            }
            if let Some(unanswered) = self.unanswered(op, left, right) {
                return unanswered;
            }
        }
        self.binary_of_values(op, left, right)
    }

    /// `left op right` once the operands' classes have declined it, when
    /// an operand is an object extending a host value and no host operator
    /// is left to answer: neither the host value an operand is, nor the one
    /// an object extends whose class says nothing itself of its side (a
    /// Python `str` subclass whose `__add__` declines has given up `str`'s
    /// `+`), takes the other operand ([`Host::inherited_operator`]). Two
    /// objects of one class have one answer, the left one's, except in a
    /// comparison. Equality is then identity, and anything else is refused.
    /// `None` when a host operator is left, or no operand extends a host
    /// value, for [`binary_of_values`](Self::binary_of_values) to answer.
    ///
    /// [`Host::inherited_operator`]: crate::Host::inherited_operator
    pub fn unanswered(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Option<Result<Value, Exception>> {
        use BinaryOp as B;
        if matches!(op, B::Is | B::IsNot | B::In | B::NotIn | B::And | B::Or) {
            return None;
        }
        let (own_left, own_right) = (self.extended(left), self.extended(right));
        if own_left.is_none() && own_right.is_none() {
            return None;
        }
        let left_value = own_left.clone().unwrap_or_else(|| left.clone());
        let right_value = own_right.clone().unwrap_or_else(|| right.clone());
        if self.inherited_side(op, left, own_left.as_ref(), &right_value, false)
            != Inherited::Declines
        {
            return None;
        }
        let one_class = matches!(
            (left, right),
            (Value::Object(l), Value::Object(r)) if Rc::ptr_eq(&l.class, &r.class)
        );
        if (!one_class || comparison(op))
            && self.inherited_side(op, right, own_right.as_ref(), &left_value, true)
                != Inherited::Declines
        {
            return None;
        }
        Some(match op {
            B::Equal => Ok(Value::Bool(left.same(right))),
            B::NotEqual => Ok(Value::Bool(!left.same(right))),
            _ => Err(self.fault(Fault::Binary {
                op,
                left: left.clone(),
                right: right.clone(),
            })),
        })
    }

    /// The host value `value` extends, when it is an object of a class
    /// deriving from one of the host's types.
    fn extended(&mut self, value: &Value) -> Option<Value> {
        match value {
            Value::Object(_) => self.host().unwrap(value),
            _ => None,
        }
    }

    /// How `operand` answers its side of `op` through a host operator, with
    /// `other` (as the host value it extends, if it extends one) on the
    /// other side: as the host value it is, or as the one it extends
    /// (`own`) when its class says nothing itself of that side. An object
    /// of the program's alone answers through its class only.
    fn inherited_side(
        &mut self,
        op: BinaryOp,
        operand: &Value,
        own: Option<&Value>,
        other: &Value,
        right: bool,
    ) -> Inherited {
        let own = match (operand, own) {
            (Value::Object(object), Some(own)) => {
                let says = self
                    .host()
                    .operator_method(op, right)
                    .is_some_and(|name| object.class.member(name).is_some());
                if says {
                    return Inherited::Declines;
                }
                own
            }
            (Value::Object(_), None) => return Inherited::Declines,
            (operand, _) => operand,
        };
        self.host().inherited_operator(op, own, other, right)
    }

    /// Whether the host operator of the left operand answers `left op
    /// right` before the right operand's class is asked, as Python's own
    /// types' operators do (`2.5 + I(2)` of an int subclass whose class
    /// defines `__radd__` is 4.5), unless the right operand extends a host
    /// value of the left's own kind, so that its class derives from the
    /// left's type (`1 + I(2)` asks `I` first).
    fn answers_first(&mut self, op: BinaryOp, left: &Value, right: &Value) -> bool {
        let Some(own_right) = self.extended(right) else {
            return false;
        };
        let own_left = self.extended(left);
        if own_left.is_none() && std::mem::discriminant(left) == std::mem::discriminant(&own_right)
        {
            return false;
        }
        self.inherited_side(op, left, own_left.as_ref(), &own_right, false) == Inherited::Takes
    }

    /// Whether `value` is an object whose class gives its hash, or says it
    /// has none (Python's `__hash__ = None`, which an int subclass defining
    /// `__eq__` has), so that a keyed container looks it up as itself:
    /// by its own hash, or refusing it as no key.
    fn keyed_by_class(&mut self, value: &Value) -> bool {
        let Value::Object(object) = value else {
            return false;
        };
        self.host()
            .protocol_method(crate::Protocol::Hash)
            .and_then(|protocol| object.class.member(protocol))
            .is_some_and(|hash| matches!(hash, Value::Function(_) | Value::None))
    }

    /// Whether `element`, an object whose class says it has no hash, is
    /// looked for in the host container `container` as the host value it
    /// extends ([`Host::looked_up_as_value`]).
    ///
    /// [`Host::looked_up_as_value`]: crate::Host::looked_up_as_value
    fn looked_up_as_value(&mut self, container: &Value, element: &Value) -> bool {
        let Value::Object(object) = element else {
            return false;
        };
        let hashless = self
            .host()
            .protocol_method(crate::Protocol::Hash)
            .and_then(|protocol| object.class.member(protocol))
            .is_some_and(|hash| matches!(hash, Value::None));
        if !hashless {
            return false;
        }
        match self.host().unwrap(element) {
            Some(value) => self.host().looked_up_as_value(container, &value),
            None => false,
        }
    }

    /// `left op right` without asking the operands' classes, for a caller
    /// that has asked them already ([`in_place`](Self::in_place)).
    pub fn binary_of_values(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Result<Value, Exception> {
        use BinaryOp as B;
        if let (Value::Opaque(la), Value::Opaque(ra)) = (left, right)
            && let (Some(ld), Some(rd)) = (
                la.downcast_ref::<DecimalValue>(),
                ra.downcast_ref::<DecimalValue>(),
            )
        {
            return self.decimal_binary(op, *ld, *rd);
        }
        // Objects extending host values, as those values.
        if !matches!(op, B::Is | B::IsNot) {
            // An element is kept as the object it is for membership in a
            // sequence (where it is itself first, then what it equals) and,
            // when its class hashes it or says it has no hash, in a keyed
            // container, a subclass's included (a list subclass with a
            // `__hash__`, as a key; an int subclass with `__eq__` alone, as
            // no key). In a string or bytes it is the value it extends.
            let inner_left = if matches!(op, B::In | B::NotIn) {
                let container = self.host().unwrap(right).unwrap_or_else(|| right.clone());
                let keep = match &container {
                    Value::List(_) | Value::Tuple(_) => true,
                    Value::Map(_) => self.keyed_by_class(left),
                    // A set, but not an iterator or other host value
                    // without keys. A set subclass's object with no hash
                    // is looked for in a set as its set is.
                    Value::Opaque(_) => {
                        self.host().key_map(&container).is_some()
                            && self.keyed_by_class(left)
                            && !self.looked_up_as_value(&container, left)
                    }
                    _ => false,
                };
                if keep { None } else { self.host().unwrap(left) }
            } else {
                self.host().unwrap(left)
            };
            let inner_right = self.host().unwrap(right);
            if inner_left.is_some() || inner_right.is_some() {
                let left_value = inner_left.unwrap_or_else(|| left.clone());
                let right_value = inner_right.unwrap_or_else(|| right.clone());
                // A host value taking any iterable goes through the object
                // as its class iterates it (a list subclass's `__iter__`).
                if let Some(right_side) =
                    self.host().iterable_operand(op, &left_value, &right_value)
                    && let Some(result) = self.with_iterable(op, left, right, right_side)?
                {
                    return Ok(result);
                }
                return self.binary(op, &left_value, &right_value);
            }
        }
        // A sequence repeated by an object standing for a whole number
        // (Python's `__index__`).
        if op == B::Multiply {
            let sequence = |v: &Value| {
                matches!(
                    v,
                    Value::List(_) | Value::Tuple(_) | Value::Str(_) | Value::Bytes(_)
                )
            };
            if sequence(left)
                && let Some(count) = self.whole_index(right)?
            {
                return self.binary(op, left, &Value::Int(count));
            }
            if sequence(right)
                && let Some(count) = self.whole_index(left)?
            {
                return self.binary(op, &Value::Int(count), right);
            }
        }
        match op {
            B::Equal => return Ok(Value::Bool(self.equal(left, right)?)),
            B::NotEqual => return Ok(Value::Bool(!self.equal(left, right)?)),
            B::Is => return Ok(Value::Bool(left.same(right))),
            B::IsNot => return Ok(Value::Bool(!left.same(right))),
            B::In | B::NotIn => {
                // Hashed only for a lookup by hash: not in a sequence. In a
                // map, or a host container keeping its elements in one, the
                // element is the key of an equal one there.
                let left = &match right {
                    Value::List(_) | Value::Tuple(_) | Value::Str(_) | Value::Bytes(_) => {
                        left.clone()
                    }
                    Value::Map(map) => self.key_in(left, map)?,
                    // What is gone through an element at a time is
                    // compared with each: nothing is looked up.
                    Value::Opaque(any)
                        if any.is::<crate::Lazy>()
                            || any.is::<crate::Cursor>()
                            || any.is::<crate::Generator>() =>
                    {
                        left.clone()
                    }
                    Value::Opaque(_) if self.host().steps_itself(right) => left.clone(),
                    other => match self.host().key_map(other) {
                        Some(map) => self.key_in(left, &map)?,
                        None => {
                            self.prepare_key(left)?;
                            left.clone()
                        }
                    },
                };
                if let Some(found) = self.contains(right, left)? {
                    return Ok(Value::Bool(found == (op == B::In)));
                }
                // A host container is asked with the key it holds.
                if matches!(right, Value::Opaque(_))
                    && let Some(result) = self.host().binary(op, left, right)
                {
                    return result.map_err(|(kind, message)| self.error(kind, &message));
                }
            }
            B::Less | B::LessEqual | B::Greater | B::GreaterEqual => {
                if let Some(order) = compare(left, right) {
                    return Ok(Value::Bool(match op {
                        B::Less => order == Ordering::Less,
                        B::LessEqual => order != Ordering::Greater,
                        B::Greater => order == Ordering::Greater,
                        _ => order != Ordering::Less,
                    }));
                }
                // Sequences holding values that order themselves (a
                // program's objects): by the first elements that differ,
                // as those elements order, or else by length.
                let sequences = match (left, right) {
                    (Value::List(x), Value::List(y)) => {
                        Some((x.borrow().clone(), y.borrow().clone()))
                    }
                    (Value::Tuple(x), Value::Tuple(y)) => Some((x.to_vec(), y.to_vec())),
                    _ => None,
                };
                if let Some((x, y)) = sequences {
                    for (a, b) in x.iter().zip(&y) {
                        if !self.equal(a, b)? {
                            return self.binary(op, a, b);
                        }
                    }
                    let order = x.len().cmp(&y.len());
                    return Ok(Value::Bool(match op {
                        B::Less => order == Ordering::Less,
                        B::LessEqual => order != Ordering::Greater,
                        B::Greater => order == Ordering::Greater,
                        _ => order != Ordering::Less,
                    }));
                }
            }
            B::And => {
                return Ok(if self.truth(left)? {
                    right.clone()
                } else {
                    left.clone()
                });
            }
            B::Or => {
                return Ok(if self.truth(left)? {
                    left.clone()
                } else {
                    right.clone()
                });
            }
            _ => {
                if let Some(result) = self.arithmetic(op, left, right) {
                    return result;
                }
            }
        }
        // Two containers keyed by their elements: equal elements are the
        // same key in both.
        self.reconcile(left, right)?;
        if let Some(right_side) = self.host().iterable_operand(op, left, right)
            && let Some(result) = self.with_iterable(op, left, right, right_side)?
        {
            return Ok(result);
        }
        match self.host().binary(op, left, right) {
            Some(Ok(value)) => Ok(value),
            Some(Err((kind, message))) => Err(self.error(kind, &message)),
            None => Err(self.fault(Fault::Binary {
                op,
                left: left.clone(),
                right: right.clone(),
            })),
        }
    }

    /// `left op right` of a host value whose operator takes any iterable
    /// ([`Host::iterable_operand`]), with the other operand's elements as
    /// a list, each the key of an equal one in the host value; `None` when
    /// the host does not answer.
    ///
    /// [`Host::iterable_operand`]: crate::Host::iterable_operand
    fn with_iterable(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
        right_side: bool,
    ) -> Result<Option<Value>, Exception> {
        let (other, keyed) = if right_side {
            (right, left)
        } else {
            (left, right)
        };
        let mut elements = self.elements(other)?;
        let target = self.key_map(keyed);
        for element in &mut elements {
            match &target {
                Some(map) => *element = self.key_in(element, map)?,
                None => self.prepare_key(element)?,
            }
        }
        let listed = Value::list(elements);
        let (left, right) = if right_side {
            (left, &listed)
        } else {
            (&listed, right)
        };
        match self.host().binary(op, left, right) {
            Some(result) => result
                .map(Some)
                .map_err(|(kind, message)| self.error(kind, &message)),
            None => Ok(None),
        }
    }

    /// Whether `left == right`: containers element by element, each
    /// element as `==` takes it (so objects' `__eq__` and host values'
    /// equality count inside them too), host values as the host says.
    pub(crate) fn equal(&mut self, left: &Value, right: &Value) -> Result<bool, Exception> {
        match (left, right) {
            (Value::List(a), Value::List(b)) => {
                if Rc::ptr_eq(a, b) {
                    return Ok(true);
                }
                let (a, b) = (a.borrow().clone(), b.borrow().clone());
                self.elements_equal(&a, &b)
            }
            (Value::Tuple(a), Value::Tuple(b)) => self.elements_equal(a, b),
            (Value::Map(a), Value::Map(b)) => {
                if Rc::ptr_eq(a, b) {
                    return Ok(true);
                }
                if a.borrow().is_module() || b.borrow().is_module() {
                    return Ok(false);
                }
                self.reconcile(left, right)?;
                let pairs: Vec<(Value, Option<Value>)> = {
                    let (a, b) = (a.borrow(), b.borrow());
                    if a.len() != b.len() {
                        return Ok(false);
                    }
                    a.iter_keyed()
                        .map(|(k, _, v)| (v.clone(), b.get_key(k)))
                        .collect()
                };
                for (v, w) in pairs {
                    match w {
                        Some(w) if self.element_equal(&v, &w)? => {}
                        _ => return Ok(false),
                    }
                }
                Ok(true)
            }
            (Value::Opaque(_), _) | (_, Value::Opaque(_)) => {
                self.reconcile(left, right)?;
                match self.host().binary(BinaryOp::Equal, left, right) {
                    Some(Ok(result)) => self.truth(&result),
                    Some(Err((kind, message))) => Err(self.error(kind, &message)),
                    None => Ok(equal(left, right)),
                }
            }
            _ => Ok(equal(left, right)),
        }
    }

    fn elements_equal(&mut self, a: &[Value], b: &[Value]) -> Result<bool, Exception> {
        if a.len() != b.len() {
            return Ok(false);
        }
        for (x, y) in a.iter().zip(b) {
            if !self.element_equal(x, y)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `x == y` for elements of containers: the same object is equal to
    /// itself without asking it.
    pub fn element_equal(&mut self, x: &Value, y: &Value) -> Result<bool, Exception> {
        if x.same(y) {
            return Ok(true);
        }
        let result = self.binary(BinaryOp::Equal, x, y)?;
        self.truth(&result)
    }

    /// `left op right` through the operands' classes, or `None` when
    /// neither defines it (or both decline). Which of the two is asked
    /// first, and whether the right one is asked at all, is
    /// [`RightTurn`]'s to say.
    pub fn overloaded(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Result<Option<Value>, Exception> {
        use BinaryOp as B;
        if matches!(op, B::In | B::NotIn) {
            let Some(name) = self.host().operator_method(B::In, false) else {
                return Ok(None);
            };
            let found = match self.operate(right, name, left)? {
                Some(found) => self.truth(&found)?,
                // Without a membership member of its own, an object that
                // iterates (or is indexed from 0) is searched element by
                // element, stopping at the first equal one, as Python's
                // `in` does (Blink's web_idl OverloadGroup).
                None => match self.search_elements(right, left)? {
                    Some(found) => found,
                    None => return Ok(None),
                },
            };
            return Ok(Some(Value::Bool(found == (op == B::In))));
        }
        let reflected = self.host().operator_method(op, true);
        let turn = match reflected {
            Some(name) => RightTurn::of(op, left, right, name),
            None => RightTurn::After,
        };
        if turn == RightTurn::Before
            && let Some(name) = reflected
            && let Some(result) = self.operate_side(op, right, name, left)?
        {
            return Ok(Some(result));
        }
        if let Some(name) = self.host().operator_method(op, false)
            && let Some(result) = self.operate_side(op, left, name, right)?
        {
            return Ok(Some(result));
        }
        if turn == RightTurn::After
            && let Some(name) = reflected
            && !self.answers_first(op, left, right)
            && let Some(result) = self.operate_side(op, right, name, left)?
        {
            return Ok(Some(result));
        }
        Ok(None)
    }

    /// What one operand's class makes of its side of `op`, through its
    /// member `name`, as [`operate`](Self::operate) gives it. For `!=`, a
    /// class with no member of its own for it answers with the inverse of
    /// its equality, as Python's `object.__ne__` does; one that has a
    /// member and declines is not asked its equality, and an object
    /// extending a host value is answered by that value's own `!=`.
    fn operate_side(
        &mut self,
        op: BinaryOp,
        receiver: &Value,
        name: &str,
        argument: &Value,
    ) -> Result<Option<Value>, Exception> {
        let own = match receiver {
            Value::Object(object) => {
                object.class.member(name).is_some() || self.host().unwrap(receiver).is_some()
            }
            Value::Class(_) => self.host().member(receiver, name).is_some(),
            _ => return Ok(None),
        };
        if op == BinaryOp::NotEqual
            && !own
            && let Some(equal) = self.host().operator_method(BinaryOp::Equal, false)
        {
            return match self.operate(receiver, equal, argument)? {
                Some(equal) => Ok(Some(Value::Bool(!self.truth(&equal)?))),
                None => Ok(None),
            };
        }
        self.operate(receiver, name, argument)
    }

    /// Whether `container`, an object whose class iterates it or indexes
    /// it, has an element that is or equals `element`, looked for in turn
    /// and no further than the first one found; `None` when its class does
    /// neither, or when it extends a host value, whose own membership
    /// answers (a dict subclass iterating otherwise still has its keys:
    /// Devin on #272).
    fn search_elements(
        &mut self,
        container: &Value,
        element: &Value,
    ) -> Result<Option<bool>, Exception> {
        let Value::Object(object) = container else {
            return Ok(None);
        };
        // Only a host value with membership of its own: an int subclass
        // that iterates is searched (Devin on #272).
        if let Some(inner) = self.host().unwrap(container) {
            let has_membership = match &inner {
                Value::List(_)
                | Value::Tuple(_)
                | Value::Str(_)
                | Value::Bytes(_)
                | Value::Map(_) => true,
                Value::Opaque(_) => self.host().key_map(&inner).is_some(),
                _ => false,
            };
            if has_membership {
                return Ok(None);
            }
        }
        let iterates = self
            .host()
            .protocol_method(crate::Protocol::Iterate)
            .is_some_and(|name| object.class.member(name).is_some());
        let mut steps = if iterates {
            let Some(iterator) = self.protocol(container, crate::Protocol::Iterate, vec![])? else {
                return Ok(None);
            };
            // An iterator the host keeps is advanced one element at a time,
            // so that what follows a match is left in it for whoever else
            // holds it (Devin on #272).
            if let Value::Opaque(_) = &iterator
                && let Some(next) = self
                    .host()
                    .protocol_method(crate::Protocol::Next)
                    .and_then(|name| self.host().member(&iterator, name))
            {
                loop {
                    match self.call(&next, crate::Arguments::new(vec![])) {
                        Ok(candidate) => {
                            if self.element_equal(&candidate, element)? {
                                return Ok(Some(true));
                            }
                        }
                        Err(e) if self.host().exhausted(&e.value) => return Ok(Some(false)),
                        Err(e) => return Err(e),
                    }
                }
            }
            match &iterator {
                Value::Object(_) => crate::Steps::Iterator(iterator),
                _ => self.steps(&iterator)?,
            }
        } else {
            match self.sequence_steps(container) {
                Some(steps) => steps,
                None => return Ok(None),
            }
        };
        while let Some(candidate) = self.step(&mut steps)? {
            if self.element_equal(&candidate, element)? {
                return Ok(Some(true));
            }
        }
        Ok(Some(false))
    }

    /// What the class of `left` makes of `left op= right`: what the member
    /// it changes its objects with gives ([`Host::in_place_method`]), or
    /// `None` when it has none or that declines. The target is then what
    /// the host's own values make of it, [`overloaded`](Self::overloaded)
    /// or [`binary_of_values`](Self::binary_of_values), in the order the
    /// host's language asks them.
    ///
    /// [`Host::in_place_method`]: crate::Host::in_place_method
    pub fn in_place(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Result<Option<Value>, Exception> {
        if matches!(left, Value::Object(_))
            && let Some(name) = self.host().in_place_method(op)
        {
            return self.operate(left, name, right);
        }
        Ok(None)
    }

    /// Whether `value` counts as true: through the truth or length member
    /// of an object's class when it has one ([`Host::truth_method`],
    /// [`Host::length_method`]), and otherwise as [`Value::truthy`] says.
    pub fn truth(&mut self, value: &Value) -> Result<bool, Exception> {
        if let Value::Object(object) = value {
            let methods = [
                (self.host().truth_method(), true),
                (self.host().length_method(), false),
            ];
            for (name, truth) in methods {
                let Some(name) = name else { continue };
                let Some(member) = object.class.member(name) else {
                    continue;
                };
                let result = self.call(&member, crate::Arguments::new(vec![value.clone()]))?;
                return match (truth, result) {
                    (true, Value::Bool(b)) => Ok(b),
                    (true, other) => Err(self.error(
                        ErrorKind::Type,
                        &format!("{name} should return bool, returned {}", other.kind_name()),
                    )),
                    (false, Value::Bool(b)) => Ok(b),
                    (false, Value::Int(n)) if n >= 0 => Ok(n != 0),
                    (false, Value::Int(_)) => {
                        Err(self.error(ErrorKind::Value, &format!("{name}() should return >= 0")))
                    }
                    (false, other) => Err(self.error(
                        ErrorKind::Type,
                        &format!(
                            "'{}' object cannot be interpreted as an integer",
                            other.kind_name()
                        ),
                    )),
                };
            }
            if let Some(inner) = self.host().unwrap(value) {
                return self.truth(&inner);
            }
        }
        // A host's keyed container (a set) is true when it has keys.
        if let Value::Opaque(_) = value
            && let Some(keys) = self.host().key_map(value)
        {
            return Ok(!keys.borrow().is_empty());
        }
        Ok(value.truthy())
    }

    /// Calls the operator member `name` of `receiver`'s class with
    /// `argument`, bound to `receiver` as reading it from the object binds
    /// it (a static method is given `argument` alone, a class method the
    /// class first); `None` when there is none or it declines.
    fn operate(
        &mut self,
        receiver: &Value,
        name: &str,
        argument: &Value,
    ) -> Result<Option<Value>, Exception> {
        if matches!(receiver, Value::Class(_)) {
            let Some(method) = self.host().member(receiver, name) else {
                return Ok(None);
            };
            let result = self.call(&method, crate::Arguments::new(vec![argument.clone()]))?;
            return Ok((!self.host().declined(&result)).then_some(result));
        }
        let Some(member) = self.special_member(receiver, name)? else {
            return Ok(None);
        };
        let result = self.call(&member, crate::Arguments::new(vec![argument.clone()]))?;
        if self.host().declined(&result) {
            return Ok(None);
        }
        Ok(Some(result))
    }

    /// Whether `container` holds `element`, or `None` when it is not a
    /// container the evaluator knows.
    /// The map `value` keeps its elements or entries in as keys: a map
    /// itself, or a host container's.
    fn key_map(&mut self, value: &Value) -> Option<Rc<std::cell::RefCell<crate::Map>>> {
        match value {
            Value::Map(m) => Some(m.clone()),
            Value::Opaque(_) => self.host().key_map(value),
            _ => None,
        }
    }

    /// For two keyed containers of which either holds objects hashed by
    /// their class, makes equal keys the same key in both, so that the
    /// containers' keys can be compared directly: each such key of `right`
    /// that equals one of `left`'s is given the key that is in `left`, and
    /// each of `left` that equals a key by value alone of `right` that
    /// key. Keys are numbered per container (see
    /// [`prepare_key_in`](Self::prepare_key_in)), so equal objects put in
    /// each separately can have different numbers, and an object equal to
    /// a value (`1`) is a key by its number where the value is a key by
    /// itself.
    fn reconcile(&mut self, left: &Value, right: &Value) -> Result<(), Exception> {
        let (Some(a), Some(b)) = (self.key_map(left), self.key_map(right)) else {
            return Ok(());
        };
        self.reconcile_maps(&a, &b)
    }

    /// [`reconcile`](Self::reconcile) for two maps: `b`'s keys take `a`'s
    /// where they equal `a`'s keys, and `a`'s those of `b` by value alone.
    pub fn reconcile_maps(
        &mut self,
        a: &Rc<std::cell::RefCell<crate::Map>>,
        b: &Rc<std::cell::RefCell<crate::Map>>,
    ) -> Result<(), Exception> {
        if Rc::ptr_eq(a, b) {
            return Ok(());
        }
        self.take_keys(a, b, false)?;
        // `b`'s keys hashed by their class have `a`'s numbers now; what
        // may still differ is such a key of `a` that a value of `b`
        // equals.
        self.take_keys(b, a, true)
    }

    /// Gives each key of `b` holding an object hashed by its class the key
    /// it is in `a`, where it equals one there; with `by_value`, only
    /// where that one is a key by value alone.
    fn take_keys(
        &mut self,
        a: &Rc<std::cell::RefCell<crate::Map>>,
        b: &Rc<std::cell::RefCell<crate::Map>>,
        by_value: bool,
    ) -> Result<(), Exception> {
        // Whether `a`'s keys hashed by their class are matched too.
        let hashed = !by_value && a.borrow().has_hashed();
        if !b.borrow().has_hashed() || !(hashed || a.borrow().has_plain()) {
            return Ok(());
        }
        // Every key is checked again, even one whose number `a` has: an
        // earlier comparison may have given it that number, and the objects
        // may no longer be equal.
        let keys: Vec<(crate::Key, Value)> = b
            .borrow()
            .iter_keyed()
            .filter(|(k, _, _)| k.has_hashed())
            .map(|(k, key, _)| (k.clone(), key.clone()))
            .collect();
        for (k, key) in keys {
            // The same object in both has its key from `a` without being
            // hashed again, as Python compares the hashes it stored.
            let shared = a
                .borrow()
                .iter_keyed()
                .find(|(_, other, _)| other.same(&key))
                .map(|(ka, _, _)| ka.clone());
            let now = match shared {
                // Only where it was stored under the same hash in both: an
                // object whose hash changed between them is not matched.
                Some(ka) => (same_hashes(&ka, &k) && (hashed || ka.is_plain())).then_some(ka),
                // Among keys hashed by their class too, as a key looked up
                // in `a` is; a value it then equals is its key only when
                // the object was stored here under the value's hash.
                None if hashed => self
                    .key_in(&key, a)?
                    .key()
                    .filter(|now| values_hashed_as(now, &k)),
                // Among keys by value alone, by the hash it was stored
                // under here, without asking the object for it again.
                None => self
                    .value_keyed_as(&k, &key, a, false)?
                    .and_then(|value| value.key()),
            };
            if let Some(now) = now
                && now != k
                && !b.borrow().contains_key(&now)
            {
                b.borrow_mut().rekey(&k, now);
            }
        }
        Ok(())
    }

    /// The value that is a key by value alone in `a` (`nested`: an element
    /// of a tuple key there) and that the key `key`, stored as `k`, equals:
    /// one hashed as the object in `key` was when it was stored, which the
    /// object is not asked for again, and equal to it. For a tuple, the
    /// tuple with such values in the objects' places.
    fn value_keyed_as(
        &mut self,
        k: &crate::Key,
        key: &Value,
        a: &Rc<std::cell::RefCell<crate::Map>>,
        nested: bool,
    ) -> Result<Option<Value>, Exception> {
        match (k, key) {
            (crate::Key::Hashed(hash, _), Value::Object(_)) => {
                let held = a.borrow().values_hashed_like(*hash, nested);
                for held in held {
                    let equal = self.binary(BinaryOp::Equal, &held, key)?;
                    if self.truth(&equal)? {
                        return Ok(Some(held));
                    }
                }
                Ok(None)
            }
            (crate::Key::Tuple(parts), Value::Tuple(values)) if k.has_hashed() => {
                let mut replaced = Vec::with_capacity(values.len());
                let mut changed = false;
                for (part, value) in parts.iter().zip(values.iter()) {
                    match self.value_keyed_as(part, value, a, true)? {
                        Some(other) => {
                            changed = true;
                            replaced.push(other);
                        }
                        None => replaced.push(value.clone()),
                    }
                }
                Ok(changed.then(|| Value::tuple(replaced)))
            }
            _ => Ok(None),
        }
    }

    fn contains(&mut self, container: &Value, element: &Value) -> Result<Option<bool>, Exception> {
        // An element is in a list or tuple when it is the same object as one
        // there, or equal to it as `==` says, through the classes' equality.
        // A list is read as it is when each element is compared, since an
        // element's `__eq__` may change it.
        if let Value::List(list) = container {
            let mut at = 0;
            loop {
                let Some(v) = list.borrow().get(at).cloned() else {
                    return Ok(Some(false));
                };
                if self.element_equal(&v, element)? {
                    return Ok(Some(true));
                }
                at += 1;
            }
        }
        if let Value::Tuple(tuple) = container {
            for v in tuple.iter() {
                if self.element_equal(v, element)? {
                    return Ok(Some(true));
                }
            }
            return Ok(Some(false));
        }
        // An iterator over a list is moved on to the first equal element
        // and no further, so that what follows is left in it.
        if let Value::Opaque(any) = container
            && let Some(cursor) = any.downcast_ref::<crate::Cursor>()
        {
            while let Some(v) = cursor.step() {
                if self.element_equal(&v, element)? {
                    return Ok(Some(true));
                }
            }
            return Ok(Some(false));
        }
        // One that makes its elements when asked, a generator, and an
        // iterator the host steps through itself make them as far as the
        // first equal one.
        if let Value::Opaque(any) = container
            && (any.is::<crate::Lazy>()
                || any.is::<crate::Generator>()
                || self.host().steps_itself(container))
        {
            let mut steps = self.steps(container)?;
            while let Some(v) = self.step(&mut steps)? {
                if self.element_equal(&v, element)? {
                    return Ok(Some(true));
                }
            }
            return Ok(Some(false));
        }
        Ok(Some(match container {
            // The key is worked out before the map is borrowed: a module
            // kept as its map is a key by it, which may be this very map.
            Value::Map(map) => match element.key() {
                Some(key) => map.borrow().get_key(&key).is_some(),
                None => {
                    return Err(self.fault(Fault::NoKey {
                        key: element.clone(),
                    }));
                }
            },
            Value::Str(text) => match element {
                Value::Str(part) => text.contains(&**part),
                other => {
                    return Err(self.fault(Fault::Within {
                        element: other.clone(),
                        container: container.clone(),
                    }));
                }
            },
            Value::Bytes(bytes) => match element {
                Value::Bytes(part) => {
                    part.is_empty() || bytes.windows(part.len()).any(|w| w == &**part)
                }
                Value::Int(n) if u8::try_from(*n).is_ok() => bytes.contains(&(*n as u8)),
                other => self.held_in_bytes(container, other)?,
            },
            _ => return Ok(None),
        }))
    }

    /// Whether the bytes `container` hold an `element` that is neither
    /// bytes nor one byte's value: what the language's own membership
    /// member of bytes says (in Python any buffer of bytes is looked for
    /// as bytes are, and a number that is no byte's is an error). Where
    /// bytes have no such member, a number that is no byte's is not
    /// there and anything else is a fault. The member answers for
    /// itself: it does not ask the evaluator about the same element
    /// again.
    fn held_in_bytes(&mut self, container: &Value, element: &Value) -> Result<bool, Exception> {
        let member = match self.host().operator_method(BinaryOp::In, false) {
            Some(name) => self.host().member(container, name),
            None => None,
        };
        match (member, element) {
            (Some(member), _) => {
                let found = self.call(&member, crate::Arguments::new(vec![element.clone()]))?;
                self.truth(&found)
            }
            (None, Value::Int(_)) => Ok(false),
            (None, _) => Err(self.fault(Fault::Within {
                element: element.clone(),
                container: container.clone(),
            })),
        }
    }

    /// Arithmetic on numbers and joining sequences, or `None` for operands the
    /// evaluator gives no meaning to.
    fn arithmetic(
        &mut self,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Option<Result<Value, Exception>> {
        use BinaryOp as B;
        // Two booleans combine bit by bit to a boolean.
        if let (Value::Bool(x), Value::Bool(y)) = (left, right) {
            match op {
                B::BitAnd => return Some(Ok(Value::Bool(x & y))),
                B::BitOr => return Some(Ok(Value::Bool(x | y))),
                B::BitXor => return Some(Ok(Value::Bool(x ^ y))),
                _ => {}
            }
        }
        // A boolean repeats a sequence as the 1 or 0 it is.
        if op == B::Multiply {
            let sequence = |value: &Value| {
                matches!(
                    value,
                    Value::Str(_) | Value::Bytes(_) | Value::List(_) | Value::Tuple(_)
                )
            };
            match (left, right) {
                (Value::Bool(b), other) if sequence(other) => {
                    return self.arithmetic(op, &Value::Int(i128::from(*b)), other);
                }
                (other, Value::Bool(b)) if sequence(other) => {
                    return self.arithmetic(op, other, &Value::Int(i128::from(*b)));
                }
                _ => {}
            }
        }
        match (left, right) {
            (Value::Str(a), Value::Str(b)) if op == B::Add => {
                let mut joined = String::with_capacity(a.len() + b.len());
                joined.push_str(a);
                joined.push_str(b);
                Some(Ok(Value::str(joined)))
            }
            (Value::Bytes(a), Value::Bytes(b)) if op == B::Add => Some(Ok(Value::Bytes(
                a.iter().chain(b.iter()).copied().collect(),
            ))),
            (Value::Bytes(b), Value::Int(n)) | (Value::Int(n), Value::Bytes(b))
                if op == B::Multiply =>
            {
                Some(self.repeated(b, *n, 1).map(Value::Bytes))
            }
            (Value::List(a), Value::List(b)) if op == B::Add => {
                let mut joined = a.borrow().clone();
                joined.extend(b.borrow().iter().cloned());
                Some(Ok(Value::list(joined)))
            }
            (Value::Tuple(a), Value::Tuple(b)) if op == B::Add => Some(Ok(Value::Tuple(
                a.iter().chain(b.iter()).cloned().collect::<Rc<[_]>>(),
            ))),
            (Value::Str(s), Value::Int(n)) | (Value::Int(n), Value::Str(s))
                if op == B::Multiply =>
            {
                // Whole copies of text are text, which is copied once more
                // into the storage it is shared from.
                Some(
                    self.repeated::<_, Vec<u8>>(s.as_bytes(), *n, 2)
                        .map(|bytes| Value::str(String::from_utf8_lossy(&bytes))),
                )
            }
            (Value::List(l), Value::Int(n)) | (Value::Int(n), Value::List(l))
                if op == B::Multiply =>
            {
                let elements = l.borrow().clone();
                Some(self.repeated(&elements, *n, 1).map(Value::list))
            }
            (Value::Tuple(t), Value::Int(n)) | (Value::Int(n), Value::Tuple(t))
                if op == B::Multiply =>
            {
                Some(self.repeated(t, *n, 1).map(Value::Tuple))
            }
            _ => {
                let a = number(left)?;
                let b = number(right)?;
                match (a, b) {
                    (Number::Int(x), Number::Int(y)) => Some(self.integers(op, x, y)),
                    // A float has no bits to work on or to shift.
                    _ if !measures(op) => None,
                    (x, y) => Some(self.floats(op, x.float(), y.float())),
                }
            }
        }
    }

    /// `items` one after another `n` times (none for a negative `n`), in the
    /// one allocation `C` makes for as many elements as it is told are
    /// coming: an overflow error for a count no size holds, whatever is
    /// repeated, and a memory error when there is no room for `copies` of
    /// the result at once (2 when what is built here is then copied, as
    /// text is into the storage it is shared from).
    fn repeated<T: Clone, C: FromIterator<T>>(
        &mut self,
        items: &[T],
        n: i128,
        copies: usize,
    ) -> Result<C, Exception> {
        let Ok(times) = isize::try_from(n) else {
            return Err(self.error(ErrorKind::Overflow, &format!("a repeat count of {n}")));
        };
        let times = usize::try_from(times).unwrap_or(0);
        let total = if items.is_empty() {
            Some(0)
        } else {
            items.len().checked_mul(times)
        };
        let Some(total) = total.filter(|&total| room::<T>(total, copies)) else {
            return Err(self.error(
                ErrorKind::Memory,
                &format!("{} elements {times} times", items.len()),
            ));
        };
        let mut at = 0;
        let cycled = (0..total).map(|_| {
            let item = items[at].clone();
            at = if at + 1 == items.len() { 0 } else { at + 1 };
            item
        });
        Ok(cycled.collect())
    }

    fn integers(&mut self, op: BinaryOp, x: i128, y: i128) -> Result<Value, Exception> {
        use BinaryOp as B;
        let overflow =
            |this: &mut Self| this.error(ErrorKind::Overflow, &format!("{x} {op:?} {y}"));
        if y == 0 && matches!(op, B::Divide | B::FloorDivide | B::Modulo | B::Remainder) {
            return Err(self.fault(Fault::Zero { op, float: false }));
        }
        let value = match op {
            B::Add => x.checked_add(y),
            B::Subtract => x.checked_sub(y),
            B::Multiply => x.checked_mul(y),
            B::Divide => return Ok(Value::Float(x as f64 / y as f64)),
            B::FloorDivide => x.checked_div_euclid(y).map(|q| {
                // Rounds toward negative infinity, whatever the divisor's sign.
                if y < 0 && x.rem_euclid(y) != 0 {
                    q - 1
                } else {
                    q
                }
            }),
            B::Modulo => x.checked_rem(y).map(|r| {
                if r != 0 && (r < 0) != (y < 0) {
                    r + y
                } else {
                    r
                }
            }),
            B::Remainder => x.checked_rem(y),
            B::Power => {
                if y < 0 {
                    return self.floats(op, x as f64, y as f64);
                }
                u32::try_from(y).ok().and_then(|y| x.checked_pow(y))
            }
            B::BitAnd => Some(x & y),
            B::BitOr => Some(x | y),
            B::BitXor => Some(x ^ y),
            B::ShiftLeft => u32::try_from(y)
                .ok()
                .and_then(|s| x.checked_shl(s))
                .filter(|v| v >> y == x),
            B::ShiftRight => Some(match u32::try_from(y) {
                Ok(s) if s < 128 => x >> s,
                _ => {
                    if x < 0 {
                        -1
                    } else {
                        0
                    }
                }
            }),
            _ => return Err(self.error(ErrorKind::Type, &format!("{op:?} of integers"))),
        };
        match value {
            Some(v) => Ok(Value::Int(v)),
            None => Err(overflow(self)),
        }
    }

    fn floats(&mut self, op: BinaryOp, x: f64, y: f64) -> Result<Value, Exception> {
        use BinaryOp as B;
        if y == 0.0 && matches!(op, B::Divide | B::FloorDivide | B::Modulo | B::Remainder) {
            return Err(self.fault(Fault::Zero { op, float: true }));
        }
        // Zero to a negative power divides by zero too. To the power of
        // negative infinity it is infinity, as `powf` has it.
        if x == 0.0 && y < 0.0 && y.is_finite() && op == B::Power {
            return Err(self.fault(Fault::ZeroPower));
        }
        Ok(Value::Float(match op {
            B::Add => x + y,
            B::Subtract => x - y,
            B::Multiply => x * y,
            B::Divide => x / y,
            B::FloorDivide => (x / y).floor(),
            B::Modulo => x - y * (x / y).floor(),
            B::Remainder => x % y,
            B::Power => x.powf(y),
            _ => return Err(self.error(ErrorKind::Type, &format!("{op:?} of floats"))),
        }))
    }
}

/// How two values order: numbers by value, strings by code point, lists and
/// tuples element by element; `None` for values with no order.
pub(crate) fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Str(x), Value::Str(y)) => Some(x.cmp(y)),
        (Value::Bytes(x), Value::Bytes(y)) => Some(x.cmp(y)),
        (Value::List(x), Value::List(y)) => sequences(&x.borrow(), &y.borrow()),
        (Value::Tuple(x), Value::Tuple(y)) => sequences(x, y),
        _ => match (number(a)?, number(b)?) {
            (Number::Int(x), Number::Int(y)) => Some(x.cmp(&y)),
            (x, y) => x.float().partial_cmp(&y.float()),
        },
    }
}

fn sequences(a: &[Value], b: &[Value]) -> Option<Ordering> {
    for (x, y) in a.iter().zip(b) {
        if equal(x, y) {
            continue;
        }
        return compare(x, y);
    }
    Some(a.len().cmp(&b.len()))
}

/// Whether `copies` buffers of `total` elements of `T` can be allocated at
/// once, each with the two counts shared storage keeps before its elements.
///
/// Shared storage (`Rc<[T]>`, `Rc<str>`) has no allocation that can fail,
/// only one that ends the process, so the room is taken and given back
/// here, just before it is taken for good. The buffers are shown to
/// `black_box` so that an allocation nothing reads is still made.
fn room<T>(total: usize, copies: usize) -> bool {
    let counts = 2 * size_of::<usize>();
    let Some(bytes) = total
        .checked_mul(size_of::<T>())
        .and_then(|elements| elements.checked_add(counts))
    else {
        return false;
    };
    let mut held = Vec::with_capacity(copies);
    (0..copies).all(|_| {
        let mut buffer = Vec::<u8>::new();
        let fits = buffer.try_reserve_exact(bytes).is_ok();
        held.push(std::hint::black_box(buffer));
        fits
    })
}

/// Whether two keys were stored under the same hashes, position by
/// position for tuples; the numbers that tell equal objects apart are not
/// compared.
fn same_hashes(a: &crate::Key, b: &crate::Key) -> bool {
    use crate::Key;
    match (a, b) {
        (Key::Hashed(x, _), Key::Hashed(y, _)) => x == y,
        (Key::Tuple(x), Key::Tuple(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_hashes(x, y))
        }
        // A key by value alone is stored under its digest: an object
        // matched to an equal value has that value's key.
        (Key::Hashed(hash, _), value) | (value, Key::Hashed(hash, _)) if value.is_plain() => {
            value.digest() == *hash
        }
        (x, y) => x == y,
    }
}

/// Whether each key by value alone in `now`, where `k` has an object hashed
/// by its class, has the hash that object was stored under (position by
/// position for tuples). Objects' own hashes are not compared.
fn values_hashed_as(now: &crate::Key, k: &crate::Key) -> bool {
    use crate::Key;
    match (now, k) {
        (Key::Tuple(x), Key::Tuple(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| values_hashed_as(x, y))
        }
        (value, Key::Hashed(hash, _)) if value.is_plain() => value.digest() == *hash,
        _ => true,
    }
}

impl Interpreter {
    fn decimal_binary(
        &mut self,
        op: BinaryOp,
        left: DecimalValue,
        right: DecimalValue,
    ) -> Result<Value, Exception> {
        use BinaryOp as B;
        let wrap_dec = |res: Option<DecimalValue>, this: &mut Self, msg: &str| {
            res.map(|d| Value::Opaque(Rc::new(d)))
                .ok_or_else(|| this.error(ErrorKind::Overflow, msg))
        };
        match op {
            B::Add => wrap_dec(left.add(right), self, "decimal addition overflow"),
            B::Subtract => wrap_dec(left.sub(right), self, "decimal subtraction overflow"),
            B::Multiply => wrap_dec(left.mul(right), self, "decimal multiplication overflow"),
            B::Divide => {
                if right.scaled == 0 {
                    return Err(self.error(ErrorKind::ZeroDivision, "decimal division by zero"));
                }
                wrap_dec(left.div(right), self, "decimal division overflow")
            }
            B::Remainder | B::Modulo => {
                if right.scaled == 0 {
                    return Err(self.error(ErrorKind::ZeroDivision, "decimal division by zero"));
                }
                wrap_dec(left.rem(right), self, "decimal remainder overflow")
            }
            B::Equal | B::NotEqual | B::Less | B::LessEqual | B::Greater | B::GreaterEqual => {
                let ord = left.cmp_exact(right).ok_or_else(|| {
                    self.error(ErrorKind::Overflow, "decimal comparison overflow")
                })?;
                Ok(Value::Bool(match op {
                    B::Equal => ord == Ordering::Equal,
                    B::NotEqual => ord != Ordering::Equal,
                    B::Less => ord == Ordering::Less,
                    B::LessEqual => ord != Ordering::Greater,
                    B::Greater => ord == Ordering::Greater,
                    B::GreaterEqual => ord != Ordering::Less,
                    _ => unreachable!(),
                }))
            }
            _ => Err(self.error(ErrorKind::Type, "unsupported decimal binary operator")),
        }
    }
}

/// Whether `op` is arithmetic on a quantity, which a float is, and not work
/// on the bits of an integer.
fn measures(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::FloorDivide
            | BinaryOp::Modulo
            | BinaryOp::Remainder
            | BinaryOp::Power
    )
}

/// Whether `op` compares its operands, which Python asks of both sides
/// even when they are of one class.
fn comparison(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
    )
}
