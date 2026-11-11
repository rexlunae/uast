//! Members, elements and places of values.

use crate::number::number;
use crate::{BoundMethod, Code, ErrorKind, Exception, Interpreter, Scope, Value};
use std::rc::Rc;
use uast_semantic::{Place, Projection, ValueType};

impl Interpreter {
    /// The member `name` of `value`: an object's field or its class's
    /// member (a program function, or a host function made with
    /// [`Native::method`](crate::Native::method), bound to the object), a
    /// class's member, a map's entry of that name, or what the host gives.
    pub fn member(&mut self, value: &Value, name: &str) -> Result<Value, Exception> {
        let found = match value {
            Value::Object(object) => match object.fields.borrow().get_str(name) {
                Some(field) => Some(field),
                // The program's functions bind, and host functions made to;
                // a plain host function stored in a class is called as it is.
                None => object.class.member(name).map(|member| {
                    let receiver = match &member {
                        Value::Function(_) => Some(value.clone()),
                        Value::Native(native) if native.binds_class => {
                            Some(Value::Class(object.class.clone()))
                        }
                        Value::Native(native) if native.binds => Some(value.clone()),
                        _ => None,
                    };
                    match receiver {
                        Some(receiver) => Value::Method(Rc::new(BoundMethod {
                            receiver,
                            function: member,
                        })),
                        None => member,
                    }
                }),
            },
            // A class's members are read as they are, but for class methods.
            Value::Class(class) => class.member(name).map(|member| match &member {
                Value::Native(native) if native.binds_class => {
                    Value::Method(Rc::new(BoundMethod {
                        receiver: value.clone(),
                        function: member,
                    }))
                }
                _ => member,
            }),
            Value::Map(map) => map.borrow().get_str(name),
            _ => None,
        };
        if let Some(found) = found {
            self.track(&found);
            return Ok(found);
        }
        if let Some(found) = self.host().member(value, name) {
            return Ok(found);
        }
        Err(self.error(
            ErrorKind::Attribute,
            &format!("a {} has no member {name}", value.kind_name()),
        ))
    }

    /// Sets the member `name` of an object, class or map.
    pub fn set_member(
        &mut self,
        target: &Value,
        name: &str,
        value: Value,
    ) -> Result<(), Exception> {
        self.track(target);
        self.track(&value);
        match target {
            Value::Object(object) => object.fields.borrow_mut().insert_str(name, value),
            Value::Class(class) => class.members.borrow_mut().insert_str(name, value),
            Value::Map(map) => map.borrow_mut().insert_str(name, value),
            other => {
                return Err(self.error(
                    ErrorKind::Attribute,
                    &format!("cannot set {name} of a {}", other.kind_name()),
                ));
            }
        }
        Ok(())
    }

    /// The element of a list, tuple or string at `index` (negative counts
    /// from the end), or a map's value of the key `index`.
    pub fn index(&mut self, value: &Value, index: &Value) -> Result<Value, Exception> {
        match value {
            Value::Map(map) => {
                let found = map.borrow().get(index);
                match found {
                    Ok(Some(v)) => Ok(v),
                    Ok(None) => Err(self.error(ErrorKind::Key, &format!("{index:?}"))),
                    Err(kind) => {
                        Err(self.error(kind, &format!("a {} cannot be a key", index.kind_name())))
                    }
                }
            }
            Value::List(list) => {
                let list = list.borrow();
                let at = self.position(index, list.len())?;
                Ok(list[at].clone())
            }
            Value::Tuple(tuple) => {
                let at = self.position(index, tuple.len())?;
                Ok(tuple[at].clone())
            }
            Value::Str(text) => {
                let chars: Vec<char> = text.chars().collect();
                let at = self.position(index, chars.len())?;
                Ok(Value::str(chars[at].to_string()))
            }
            Value::Bytes(bytes) => {
                let at = self.position(index, bytes.len())?;
                Ok(Value::Int(bytes[at].into()))
            }
            other => Err(self.error(
                ErrorKind::Type,
                &format!("a {} cannot be indexed", other.kind_name()),
            )),
        }
    }

    /// `index` as a position in a sequence of `length`.
    fn position(&mut self, index: &Value, length: usize) -> Result<usize, Exception> {
        let Some(i) = number(index).and_then(|n| match n {
            crate::number::Number::Int(i) => Some(i),
            crate::number::Number::Float(_) => None,
        }) else {
            return Err(self.error(
                ErrorKind::Type,
                &format!("an index is an integer, not a {}", index.kind_name()),
            ));
        };
        let at = if i < 0 { i + length as i128 } else { i };
        if at < 0 || at >= length as i128 {
            return Err(self.error(ErrorKind::Index, &format!("index {i} of {length}")));
        }
        Ok(at as usize)
    }

    /// Sets the element at `index` of a list, or the key `index` of a map.
    pub fn set_index(
        &mut self,
        target: &Value,
        index: &Value,
        value: Value,
    ) -> Result<(), Exception> {
        self.track(target);
        self.track(&value);
        match target {
            Value::List(list) => {
                let length = list.borrow().len();
                let at = self.position(index, length)?;
                list.borrow_mut()[at] = value;
                Ok(())
            }
            Value::Map(map) => {
                let inserted = map.borrow_mut().insert(index.clone(), value);
                inserted.map_err(|kind| {
                    self.error(kind, &format!("a {} cannot be a key", index.kind_name()))
                })
            }
            other => Err(self.error(
                ErrorKind::Type,
                &format!("cannot set an element of a {}", other.kind_name()),
            )),
        }
    }

    /// Removes a map's key or a list's element.
    pub fn remove(&mut self, container: &Value, key: &Value) -> Result<(), Exception> {
        match container {
            Value::Map(map) => {
                let removed = map.borrow_mut().remove(key);
                match removed {
                    Ok(Some(_)) => Ok(()),
                    Ok(None) => Err(self.error(ErrorKind::Key, &format!("{key:?}"))),
                    Err(kind) => {
                        Err(self.error(kind, &format!("a {} cannot be a key", key.kind_name())))
                    }
                }
            }
            Value::List(list) => {
                let length = list.borrow().len();
                let at = self.position(key, length)?;
                list.borrow_mut().remove(at);
                Ok(())
            }
            other => Err(self.error(
                ErrorKind::Type,
                &format!("cannot remove from a {}", other.kind_name()),
            )),
        }
    }

    /// Writes `value` to `place`.
    pub(crate) fn set(
        &mut self,
        code: &Rc<Code>,
        place: &Place,
        value: Value,
        scope: &Rc<Scope>,
    ) -> Result<(), Exception> {
        let Some((last, path)) = place.path.split_last() else {
            if !scope.assign(&place.root, value.clone()) {
                scope.define(&place.root, value);
            }
            return Ok(());
        };
        let mut target = self.lookup(&place.root, scope)?;
        for step in path {
            target = match step {
                Projection::Field(name) => self.member(&target, name)?,
                Projection::Index(index) => {
                    let index = self.expression(code, index, scope)?;
                    self.index(&target, &index)?
                }
            };
        }
        match last {
            Projection::Field(name) => self.set_member(&target, name, value),
            Projection::Index(index) => {
                let index = self.expression(code, index, scope)?;
                self.set_index(&target, &index, value)
            }
        }
    }

    /// The elements `ForEach` visits: a list's or tuple's, a string's
    /// characters, the bytes of bytes (as integers), a map's keys, or what the host iterates.
    pub fn elements(&mut self, value: &Value) -> Result<Vec<Value>, Exception> {
        Ok(match value {
            Value::List(list) => list.borrow().clone(),
            Value::Tuple(tuple) => tuple.to_vec(),
            Value::Str(text) => text.chars().map(|c| Value::str(c.to_string())).collect(),
            Value::Bytes(bytes) => bytes.iter().map(|b| Value::Int((*b).into())).collect(),
            Value::Map(map) => map.borrow().keys(),
            other => match self.host().iterate(other) {
                Some(elements) => elements,
                None => {
                    return Err(self.error(
                        ErrorKind::Type,
                        &format!("a {} cannot be iterated", other.kind_name()),
                    ));
                }
            },
        })
    }

    /// The number of elements, entries or characters.
    pub fn length(&mut self, value: &Value) -> Result<usize, Exception> {
        Ok(match value {
            Value::List(list) => list.borrow().len(),
            Value::Tuple(tuple) => tuple.len(),
            Value::Str(text) => text.chars().count(),
            Value::Bytes(bytes) => bytes.len(),
            Value::Map(map) => map.borrow().len(),
            other => self.elements(other)?.len(),
        })
    }

    /// The part of a list, tuple, string or bytes from `start` up to `stop` by `step`.
    pub fn slice(
        &mut self,
        value: &Value,
        start: Option<Value>,
        stop: Option<Value>,
        step: Option<Value>,
    ) -> Result<Value, Exception> {
        let elements: Vec<Value> = match value {
            Value::List(list) => list.borrow().clone(),
            Value::Tuple(tuple) => tuple.to_vec(),
            Value::Str(text) => text.chars().map(|c| Value::str(c.to_string())).collect(),
            Value::Bytes(bytes) => bytes.iter().map(|b| Value::Int((*b).into())).collect(),
            other => {
                return Err(self.error(
                    ErrorKind::Type,
                    &format!("a {} cannot be sliced", other.kind_name()),
                ));
            }
        };
        let length = elements.len() as i128;
        let integer = |this: &mut Self, v: Option<Value>| -> Result<Option<i128>, Exception> {
            match v {
                None | Some(Value::None) => Ok(None),
                Some(Value::Int(i)) => Ok(Some(i)),
                Some(other) => Err(this.error(
                    ErrorKind::Type,
                    &format!("a slice bound is an integer, not a {}", other.kind_name()),
                )),
            }
        };
        let step = integer(self, step)?.unwrap_or(1);
        if step == 0 {
            return Err(self.error(ErrorKind::Value, "a slice step of zero"));
        }
        let clamp = |i: i128, low: i128, high: i128| {
            let i = if i < 0 { i + length } else { i };
            i.clamp(low, high)
        };
        let (start, stop) = (integer(self, start)?, integer(self, stop)?);
        let mut picked = vec![];
        if step > 0 {
            let mut i = start.map_or(0, |s| clamp(s, 0, length));
            let end = stop.map_or(length, |s| clamp(s, 0, length));
            while i < end {
                picked.push(elements[i as usize].clone());
                i += step;
            }
        } else {
            let mut i = start.map_or(length - 1, |s| clamp(s, -1, length - 1));
            let end = stop.map_or(-1, |s| clamp(s, -1, length - 1));
            while i > end {
                picked.push(elements[i as usize].clone());
                i += step;
            }
        }
        Ok(match value {
            Value::List(_) => Value::list(picked),
            Value::Tuple(_) => Value::tuple(picked),
            Value::Bytes(_) => Value::Bytes(
                picked
                    .iter()
                    .map(|p| match p {
                        Value::Int(b) => *b as u8,
                        _ => 0,
                    })
                    .collect(),
            ),
            _ => {
                let mut text = String::new();
                for p in picked {
                    if let Value::Str(s) = p {
                        text.push_str(&s);
                    }
                }
                Value::str(text)
            }
        })
    }

    /// `value` as the type `to`.
    pub fn convert(&mut self, to: ValueType, value: Value) -> Result<Value, Exception> {
        Ok(match (to, &value) {
            (ValueType::Dynamic, _) => value,
            (ValueType::Boolean, v) => Value::Bool(self.truth(v)?),
            (ValueType::String, Value::Str(_)) => value,
            (ValueType::Bytes, Value::Bytes(_)) => value,
            (ValueType::String, v) => Value::str(self.display(v)),
            (ValueType::Integer | ValueType::Fixed { .. }, Value::Int(_)) => value,
            (ValueType::Integer | ValueType::Fixed { .. }, Value::Bool(b)) => {
                Value::Int(i128::from(*b))
            }
            (ValueType::Integer | ValueType::Fixed { .. }, Value::Float(f)) => {
                if !f.is_finite() || f.abs() >= 1.7e38 {
                    return Err(self.error(ErrorKind::Overflow, &format!("{f} as an integer")));
                }
                Value::Int(f.trunc() as i128)
            }
            (ValueType::Integer | ValueType::Fixed { .. }, Value::Str(text)) => {
                match crate::expressions::parse_integer(text.trim()) {
                    Some(i) => Value::Int(i),
                    None => {
                        return Err(
                            self.error(ErrorKind::Value, &format!("{text:?} is not an integer"))
                        );
                    }
                }
            }
            (ValueType::Float, Value::Float(_)) => value,
            (ValueType::Float, Value::Int(i)) => Value::Float(*i as f64),
            (ValueType::Float, Value::Bool(b)) => Value::Float(f64::from(u8::from(*b))),
            (ValueType::Float, Value::Str(text)) => match text.trim().parse::<f64>() {
                Ok(f) => Value::Float(f),
                Err(_) => {
                    return Err(self.error(ErrorKind::Value, &format!("{text:?} is not a float")));
                }
            },
            (ValueType::Unit, _) => Value::None,
            (to, v) => {
                return Err(self.error(ErrorKind::Type, &format!("a {} as {to:?}", v.kind_name())));
            }
        })
    }

    /// `value` as text: the host's rendering, or the evaluator's own.
    pub fn display(&mut self, value: &Value) -> String {
        if let Some(text) = self.host().display(value) {
            return text;
        }
        match value {
            Value::Str(s) => s.to_string(),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.is_finite() {
                    format!("{f:.1}")
                } else {
                    format!("{f}")
                }
            }
            other => format!("{other:?}"),
        }
    }
}
