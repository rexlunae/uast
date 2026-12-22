//! Members, elements and places of values.

use crate::callee::Callee;
use crate::number::number;
use crate::{
    Access, Accessor, Arguments, BoundMethod, Code, ErrorKind, Exception, Fault, Interpreter,
    Protocol, Scope, SliceValue, Value,
};
use std::rc::Rc;
use uast_semantic::{Place, Projection, ValueType};

impl Interpreter {
    /// The member `name` of `value`: an object's field or its class's
    /// member (a program function, or a host function made with
    /// [`Native::method`](crate::Native::method), bound to the object), a
    /// class's member, a map's entry of that name, or what the host gives.
    pub fn member(&mut self, value: &Value, name: &str) -> Result<Value, Exception> {
        // A class whose program says how every member is read.
        if let Value::Object(object) = value
            && let Some(protocol) = self.host().protocol_method(Protocol::Member)
            && let Some(read @ Value::Function(_)) = object.class.member(protocol)
        {
            // What it does not have, the class's missing-member method may.
            return match self.call(&read, Arguments::new(vec![value.clone(), Value::str(name)])) {
                Err(e) if self.host().is_kind(&e.value, ErrorKind::Attribute) => {
                    match self.protocol(value, Protocol::MissingMember, vec![Value::str(name)])? {
                        Some(found) => Ok(found),
                        None => Err(e),
                    }
                }
                read => read,
            };
        }
        self.plain_member(value, name)
    }

    /// The member `name` of `value`, read only to be called. Where
    /// [`member`](Self::member) would do nothing but bind a function of
    /// the object's class to the object (no way of the class's own to read
    /// every member, no field of the object under the name, and the class
    /// member a program function or a host function that binds), the two
    /// are given apart, and no bound method is made. Anything else is read
    /// as `member` reads it.
    pub(crate) fn callee_member(&mut self, value: &Value, name: &str) -> Result<Callee, Exception> {
        if let Value::Object(object) = value
            && let Some(function) = object.class.member(name)
        {
            let receiver = match &function {
                Value::Function(_) => Some(value.clone()),
                Value::Native(native) if native.binds_class => {
                    Some(Value::Class(object.class.clone()))
                }
                Value::Native(native) if native.binds => Some(value.clone()),
                _ => None,
            };
            if let Some(receiver) = receiver
                && !self.reads_every_member(object)
                && (!object.fields.borrow().has_str(name) || self.host().methods_before_fields())
            {
                return Ok(Callee::Method { receiver, function });
            }
        }
        self.member(value, name).map(Callee::Read)
    }

    /// Whether the class of `object` has a function of the program's that
    /// says how every member of its objects is read.
    fn reads_every_member(&mut self, object: &crate::Object) -> bool {
        self.host()
            .protocol_method(Protocol::Member)
            .is_some_and(|protocol| {
                matches!(object.class.member(protocol), Some(Value::Function(_)))
            })
    }

    /// The special method `name` of `value`, found as Python finds its
    /// special methods: on the object's class only, never in its own
    /// fields nor through `__getattribute__`, then bound as reading it from
    /// the object binds it (accessors, descriptors, the program's
    /// functions, class methods and static methods alike). `None` when the
    /// class has no such member.
    pub fn special_member(
        &mut self,
        value: &Value,
        name: &str,
    ) -> Result<Option<Value>, Exception> {
        let Value::Object(object) = value else {
            return Ok(None);
        };
        let class = object.class.clone();
        self.special_member_of(value, &class, name)
    }

    /// [`special_member`](Self::special_member) for a value the host
    /// knows to be of `class` though it is no object of it here (a Python
    /// class is of its metaclass): the member `name` of `class`, bound to
    /// `value` as reading it from one of the class's objects binds it.
    pub fn special_member_of(
        &mut self,
        value: &Value,
        class: &Rc<crate::Class>,
        name: &str,
    ) -> Result<Option<Value>, Exception> {
        let Some(member) = class.member(name) else {
            return Ok(None);
        };
        if let Some(accessor) = member.opaque::<Accessor>() {
            return match &accessor.get {
                Some(get) => {
                    let get = get.clone();
                    self.call(&get, Arguments::new(vec![value.clone()]))
                        .map(Some)
                }
                None => Err(self.fault(Fault::Accessor {
                    of: value.clone(),
                    name: name.to_string(),
                    access: Access::Read,
                })),
            };
        }
        if let Value::Object(_) = &member
            && let Some(get) = self.descriptor_member(&member, Protocol::Get)
        {
            let arguments = vec![member, value.clone(), Value::Class(class.clone())];
            return self.call_get(&get, arguments).map(Some);
        }
        let receiver = match &member {
            Value::Function(_) => Some(value.clone()),
            Value::Native(native) if native.binds_class => Some(Value::Class(class.clone())),
            Value::Native(native) if native.binds => Some(value.clone()),
            _ => None,
        };
        Ok(Some(match receiver {
            Some(receiver) => Value::Method(Rc::new(BoundMethod {
                receiver,
                function: member,
            })),
            None => member,
        }))
    }

    /// The member `name` of `value` as [`member`](Self::member) reads it,
    /// whatever the class says about reading every member: what the value
    /// has, and failing that what its class's missing-member method gives.
    /// That method is asked when the member is not there and when reading
    /// it failed as a missing member does (an accessor that raises so).
    pub fn plain_member(&mut self, value: &Value, name: &str) -> Result<Value, Exception> {
        let failed = match self.find_member(value, name) {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => None,
            Err(e) if self.host().is_kind(&e.value, ErrorKind::Attribute) => Some(e),
            Err(e) => return Err(e),
        };
        if let Some(found) =
            self.protocol(value, Protocol::MissingMember, vec![Value::str(name)])?
        {
            return Ok(found);
        }
        Err(match failed {
            Some(e) => e,
            None => self.no_member(value, name),
        })
    }

    /// The member `name` that `value` itself has, as
    /// [`plain_member`](Self::plain_member) reads it but without asking the
    /// class's missing-member method. This is the reading that method is
    /// the fallback of, so it is the one that method (or a class's own way
    /// of reading every member) can use without being called again for
    /// what is still missing.
    pub fn own_member(&mut self, value: &Value, name: &str) -> Result<Value, Exception> {
        match self.find_member(value, name)? {
            Some(found) => Ok(found),
            None => Err(self.no_member(value, name)),
        }
    }

    fn no_member(&mut self, value: &Value, name: &str) -> Exception {
        self.fault(Fault::Member {
            of: value.clone(),
            name: name.to_string(),
        })
    }

    /// The member `name` `value` has, or `None` when it has none: its
    /// class's accessor, a described member, its own field, its class's
    /// member, or what the host gives.
    fn find_member(&mut self, value: &Value, name: &str) -> Result<Option<Value>, Exception> {
        self.publish_loading(value);
        // What an object's class has under the name, found once: nothing the
        // program runs comes between the readings of it below.
        let class_member = match value {
            Value::Object(object) => object.class.member(name),
            _ => None,
        };
        // An accessor on the object's class runs, whatever its fields hold.
        if let Some(member) = &class_member
            && let Some(accessor) = member.opaque::<Accessor>()
        {
            return match &accessor.get {
                Some(get) => {
                    let get = get.clone();
                    self.call(&get, Arguments::new(vec![value.clone()]))
                        .map(Some)
                }
                None => Err(self.fault(Fault::Accessor {
                    of: value.clone(),
                    name: name.to_string(),
                    access: Access::Read,
                })),
            };
        }
        // A member of the class that says how it is read: before the
        // object's fields when it also says how it is set.
        if let Some(found) = self.described(value, name, class_member.as_ref())? {
            return Ok(Some(found));
        }
        let found = match value {
            Value::Object(object) => match object.fields.borrow().get_str(name) {
                Some(field) => Some(field),
                // The program's functions bind, and host functions made to;
                // a plain host function stored in a class is called as it is.
                None => class_member.map(|member| {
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
            Value::Map(map) if !map.borrow().is_data() => map.borrow().get_str(name),
            Value::Function(closure) => closure.fields.borrow().get_str(name),
            _ => None,
        };
        if let Some(found) = found {
            self.track(&found);
            return Ok(Some(found));
        }
        self.host_member(value, name)
    }

    /// The member `name` the host gives `value`, read as reading it from
    /// `value` reads it: what a Python class's metaclass defines runs as
    /// an accessor or descriptor would with the class. `None` when the
    /// host gives none.
    fn host_member(&mut self, value: &Value, name: &str) -> Result<Option<Value>, Exception> {
        let Some(found) = self.host().member(value, name) else {
            return Ok(None);
        };
        let Some(receiver) = self.host().member_receiver(value, name) else {
            return Ok(Some(found));
        };
        if let Some(accessor) = found.opaque::<Accessor>() {
            return match &accessor.get {
                Some(get) => self
                    .call(&get.clone(), Arguments::new(vec![receiver]))
                    .map(Some),
                None => Err(self.fault(Fault::Accessor {
                    of: receiver,
                    name: name.to_string(),
                    access: Access::Read,
                })),
            };
        }
        if let Some(get) = self.descriptor_member(&found, Protocol::Get) {
            let owner = match &receiver {
                Value::Object(object) => Some(Value::Class(object.class.clone())),
                other => self.host().receiver_type(other),
            };
            if let Some(owner) = owner {
                return self.call_get(&get, vec![found, receiver, owner]).map(Some);
            }
        }
        Ok(Some(found))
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
        if let Value::Object(object) = target
            && let Some(member) = object.class.member(name)
            && let Some(accessor) = member.opaque::<Accessor>()
        {
            return match &accessor.set {
                Some(set) => {
                    let set = set.clone();
                    self.call(&set, Arguments::new(vec![target.clone(), value]))?;
                    Ok(())
                }
                None => Err(self.fault(Fault::Accessor {
                    of: target.clone(),
                    name: name.to_string(),
                    access: Access::Set,
                })),
            };
        }
        if let Value::Object(object) = target
            && let Some(descriptor @ Value::Object(_)) = object.class.member(name)
            && let Some(set) = self.descriptor_member(&descriptor, Protocol::Set)
        {
            let arguments = vec![descriptor, target.clone(), value];
            self.call(&set, Arguments::new(arguments))?;
            return Ok(());
        }
        match target {
            Value::Object(object) => {
                // A field already set is set again in place; a new one is
                // keyed by the name every object shares.
                let set = object.fields.borrow_mut().set_existing_str(name, value);
                if let Err(value) = set {
                    let held = self.field_name(name);
                    object.fields.borrow_mut().insert_keyed(
                        crate::Key::Str(held.clone()),
                        Value::Str(held),
                        value,
                    );
                }
            }
            Value::Class(class) => class.members.borrow_mut().insert_str(name, value),
            Value::Map(map) => map.borrow_mut().insert_str(name, value),
            Value::Function(closure) => closure.fields.borrow_mut().insert_str(name, value),
            Value::Native(native) => {
                native.fields.borrow_mut().insert_str(name, value.clone());
                // Watched once it holds something, for cycles through it.
                self.track(target);
                self.host().native_member_set(native, name, &value);
            }
            other => match self.host().set_member(other, name, &value) {
                Some(Ok(())) => {}
                Some(Err(message)) => return Err(self.error(ErrorKind::Type, &message)),
                None => {
                    return Err(self.fault(Fault::NoMembers {
                        of: other.clone(),
                        name: name.to_string(),
                    }));
                }
            },
        }
        Ok(())
    }

    /// Readies `key` to be a key: an object whose class's program says how
    /// it hashes (and each such object in a tuple) is hashed now, and is
    /// then the key it was the last time it was readied with that hash, or
    /// a new one. Use [`prepare_key_in`](Self::prepare_key_in) when the key
    /// is for a particular map, so that it is the key of an equal one there.
    pub fn prepare_key(&mut self, key: &Value) -> Result<(), Exception> {
        self.prepare_key_with(key, None).map(|_| ())
    }

    /// Readies `key` as a key of the shared map `map`: an object hashed by
    /// its class is the key of the first object in `map`'s keys that hashes
    /// alike and that it equals (by the program's `==`), or a key of its
    /// own. Only `map`'s keys are compared with, each time, so a key whose
    /// equality changed is found by what it equals now.
    ///
    /// Gives the key to use in its place when it is another kind of value
    /// than the equal key there: an object hashed as a string is that
    /// string's key, and a string is the key of such an object.
    pub fn prepare_key_in(
        &mut self,
        key: &Value,
        map: &std::cell::RefCell<crate::Map>,
    ) -> Result<Option<Value>, Exception> {
        self.prepare_key_with(key, Some(Among::Shared(map)))
    }

    /// [`prepare_key_in`](Self::prepare_key_in) for a map the program
    /// cannot reach yet (one being built).
    pub fn prepare_key_for(
        &mut self,
        key: &Value,
        map: &crate::Map,
    ) -> Result<Option<Value>, Exception> {
        self.prepare_key_with(key, Some(Among::Building(map)))
    }

    /// `key` itself, or the key [`prepare_key_in`](Self::prepare_key_in)
    /// gives in its place.
    pub fn key_in(
        &mut self,
        key: &Value,
        map: &std::cell::RefCell<crate::Map>,
    ) -> Result<Value, Exception> {
        Ok(self
            .prepare_key_in(key, map)?
            .unwrap_or_else(|| key.clone()))
    }

    /// [`key_in`](Self::key_in) for a map being built.
    pub fn key_for(&mut self, key: &Value, map: &crate::Map) -> Result<Value, Exception> {
        Ok(self
            .prepare_key_for(key, map)?
            .unwrap_or_else(|| key.clone()))
    }

    fn prepare_key_with(
        &mut self,
        key: &Value,
        among: Option<Among<'_>>,
    ) -> Result<Option<Value>, Exception> {
        self.prepare_key_at(key, among, false)
    }

    /// [`prepare_key_with`](Self::prepare_key_with) for a key itself, or
    /// (`nested`) for an element of a tuple key, compared with the
    /// elements of the tuple keys there.
    fn prepare_key_at(
        &mut self,
        key: &Value,
        among: Option<Among<'_>>,
        nested: bool,
    ) -> Result<Option<Value>, Exception> {
        match key {
            Value::Object(object) => {
                let Some(protocol) = self.host().protocol_method(Protocol::Hash) else {
                    return Ok(None);
                };
                let hash = match object.class.member(protocol) {
                    Some(hash @ Value::Function(_)) => hash,
                    // A class that says it has no hash (Python's
                    // `__hash__ = None`): its objects cannot be keys.
                    Some(Value::None) => {
                        return Err(self.fault(Fault::NoKey { key: key.clone() }));
                    }
                    // A host hash a class of the program names for itself
                    // (`__hash__ = object.__hash__`): a key by identity.
                    Some(Value::Native(_)) if names_host_hash(&object.class, protocol) => {
                        return Ok(None);
                    }
                    // Otherwise an object extending a host value (a Python
                    // `str` subclass, as Blink's web_idl `Identifier` is)
                    // is a key as that value is, so that equal ones are one
                    // key and the value itself finds them; any other object
                    // is a key by identity.
                    _ => {
                        if let Some(k) = self
                            .host()
                            .unwrap(key)
                            .and_then(|inner| inner.key())
                            .filter(crate::Key::is_plain)
                        {
                            let _ = object.keyed_as.set(k);
                        }
                        return Ok(None);
                    }
                };
                let h = match self.call(&hash, Arguments::new(vec![key.clone()]))? {
                    Value::Int(h) => h,
                    Value::Bool(b) => i128::from(b),
                    other => {
                        return Err(self.error(
                            ErrorKind::Type,
                            &format!("a hash is an integer, not a {}", other.kind_name()),
                        ));
                    }
                };
                let same = match &among {
                    Some(among) => among.with(|m| m.hashed_like(h)),
                    None => vec![],
                };
                // The object itself first, then the first it equals.
                let mut found = same
                    .iter()
                    .find(|(other, _)| Rc::ptr_eq(other, object))
                    .map(|(_, number)| *number);
                if found.is_none() {
                    for (other, number) in &same {
                        let equal = self.binary(
                            uast_semantic::BinaryOp::Equal,
                            &Value::Object(other.clone()),
                            key,
                        )?;
                        if self.truth(&equal)? {
                            found = Some(*number);
                            break;
                        }
                    }
                }
                // Otherwise the key it was before, unless one it does not
                // equal is that key here.
                let number = match (found, object.hash.get()) {
                    (Some(number), _) => number,
                    (None, Some((before, number)))
                        if before == h && same.iter().all(|(_, n)| *n != number) =>
                    {
                        number
                    }
                    _ => {
                        self.hashed_keys += 1;
                        self.hashed_keys
                    }
                };
                object.hash.set(Some((h, number)));
                // Or a key by value there that hashes alike and that it
                // equals, as the key held compares itself with it.
                if found.is_none()
                    && let Some(among) = &among
                {
                    for held in among.with(|m| m.values_hashed_like(h, nested)) {
                        let equal = self.binary(uast_semantic::BinaryOp::Equal, &held, key)?;
                        if self.truth(&equal)? {
                            return Ok(Some(held));
                        }
                    }
                }
                Ok(None)
            }
            Value::Tuple(elements) => {
                // Each element is readied among the keys' elements, and the
                // tuple given again with those that stand for others.
                let mut replaced = Vec::with_capacity(elements.len());
                let mut changed = false;
                for element in elements.iter() {
                    match self.prepare_key_at(element, among, true)? {
                        Some(other) => {
                            changed = true;
                            replaced.push(other);
                        }
                        None => replaced.push(element.clone()),
                    }
                }
                if changed {
                    return Ok(Some(Value::tuple(replaced)));
                }
                // A tuple by value may still equal an object hashed as it.
                self.plain_key_among(key, among, nested)
            }
            _ => self.plain_key_among(key, among, nested),
        }
    }

    /// A key by value is the key of an object there hashed alike that
    /// equals it, as that object compares itself with it: among the keys
    /// themselves, or (`nested`) among the elements of tuple keys.
    fn plain_key_among(
        &mut self,
        key: &Value,
        among: Option<Among<'_>>,
        nested: bool,
    ) -> Result<Option<Value>, Exception> {
        let Some(among) = among else {
            return Ok(None);
        };
        if !among.with(|m| m.has_hashed()) {
            return Ok(None);
        }
        let Some(k) = key.key().filter(crate::Key::is_plain) else {
            return Ok(None);
        };
        for held in among.with(|m| m.objects_hashed_like(k.digest(), nested)) {
            let held = Value::Object(held);
            let equal = self.binary(uast_semantic::BinaryOp::Equal, &held, key)?;
            if self.truth(&equal)? {
                return Ok(Some(held));
            }
        }
        Ok(None)
    }

    /// The element of a list, tuple or string at `index` (negative counts
    /// from the end), or a map's value of the key `index`.
    pub fn index(&mut self, value: &Value, index: &Value) -> Result<Value, Exception> {
        let keyed;
        let index = match value {
            Value::Map(map) => {
                keyed = self.key_in(index, map)?;
                &keyed
            }
            _ => index,
        };
        // A sequence indexed by a slice value is sliced.
        if let Some(bounds) = index.opaque::<SliceValue>()
            && matches!(
                value,
                Value::List(_) | Value::Tuple(_) | Value::Str(_) | Value::Bytes(_)
            )
        {
            let bounds = bounds.clone();
            return self.slice(
                value,
                Some(bounds.start),
                Some(bounds.stop),
                Some(bounds.step),
            );
        }
        match value {
            Value::Map(map) => {
                let found = map.borrow().get(index);
                match found {
                    Ok(Some(v)) => Ok(v),
                    Ok(None) => Err(self.missing_key(index)),
                    Err(_) => Err(self.fault(Fault::NoKey { key: index.clone() })),
                }
            }
            Value::List(list) => {
                // The length is read once the index is known: an
                // `__index__` may itself change the list.
                let at = self.position(value, index, None, Access::Read)?;
                Ok(list.borrow()[at].clone())
            }
            Value::Tuple(tuple) => {
                let at = self.position(value, index, None, Access::Read)?;
                Ok(tuple[at].clone())
            }
            Value::Str(text) => {
                let at = self.position(value, index, None, Access::Read)?;
                Ok(Value::str(self.text_indexes.of(text).char(at)))
            }
            Value::Bytes(bytes) => {
                let at = self.position(value, index, None, Access::Read)?;
                Ok(Value::Int(bytes[at].into()))
            }
            other => {
                let protocol = match other {
                    Value::Class(_) => Protocol::ClassIndex,
                    _ => Protocol::Index,
                };
                if let Some(found) = self.protocol(other, protocol, vec![index.clone()])? {
                    return Ok(found);
                }
                match self.host().unwrap(other) {
                    Some(inner) => self.index(&inner, index),
                    None => Err(self.fault(Fault::NoElements {
                        of: other.clone(),
                        access: Access::Read,
                    })),
                }
            }
        }
    }

    /// Does `protocol` through the member of `receiver`'s class the host
    /// names for it (for [`Protocol::ClassIndex`], of the class `receiver`
    /// itself), given `receiver` and then `arguments`; `None` when the
    /// language or the class does not define it.
    pub fn protocol(
        &mut self,
        receiver: &Value,
        protocol: Protocol,
        arguments: Vec<Value>,
    ) -> Result<Option<Value>, Exception> {
        let Some(name) = self.host().protocol_method(protocol) else {
            return Ok(None);
        };
        let member = match (receiver, protocol) {
            (Value::Object(object), p) if p != Protocol::ClassIndex => object.class.member(name),
            // Indexing a class the host gives members of its own, as
            // Python's metaclasses do, answers first, as the type's slot
            // does in Python; the class's own member (`__class_getitem__`)
            // after it.
            (Value::Class(class), Protocol::ClassIndex) => {
                let index = self.host().protocol_method(Protocol::Index);
                if let Some(index) = index
                    && let Some(member) = self.host_member(receiver, index)?
                {
                    return self.call(&member, Arguments::new(arguments)).map(Some);
                }
                class.member(name)
            }
            (Value::Class(_), _) => return self.through_host(receiver, Some(name), arguments),
            // A host function that stands for a type (Python's `list`) is
            // indexed as that type is, through what the host gives it for
            // indexing a class (`list[str]`).
            (Value::Native(_), Protocol::Index) => {
                let class_index = self.host().protocol_method(Protocol::ClassIndex);
                return self.through_host(receiver, class_index, arguments);
            }
            // A value the host keeps (Python's `re.Match`) is indexed
            // through the member the host gives it for indexing, when it
            // gives one: `m[1]` is `m.__getitem__(1)`. One that is its own
            // iterator gives its next element the same way.
            (Value::Opaque(_), Protocol::Index | Protocol::Next) => {
                return self.through_host(receiver, Some(name), arguments);
            }
            _ => None,
        };
        let Some(member) = member else {
            // What the object holds itself in its class's place, called
            // with the protocol's arguments alone.
            if let Value::Object(_) = receiver
                && let Some(own) = self.host().own_protocol(receiver, protocol)
            {
                return self.call(&own, Arguments::new(arguments)).map(Some);
            }
            return Ok(None);
        };
        let mut given = Vec::with_capacity(arguments.len() + 1);
        match (&member, receiver) {
            (Value::Native(native), Value::Object(object)) if native.binds_class => {
                given.push(Value::Class(object.class.clone()));
            }
            (Value::Function(_), _) => given.push(receiver.clone()),
            (Value::Native(native), _) if native.binds || native.binds_class => {
                given.push(receiver.clone());
            }
            _ => {}
        }
        given.extend(arguments);
        self.call(&member, Arguments::new(given)).map(Some)
    }

    /// The member of `descriptor`'s class the host names for `protocol`.
    fn descriptor_member(&mut self, descriptor: &Value, protocol: Protocol) -> Option<Value> {
        let Value::Object(d) = descriptor else {
            return None;
        };
        let name = self.host().protocol_method(protocol)?;
        d.class.member(name)
    }

    /// `name` of `value` read through a descriptor its class has, if it has
    /// one that applies; `class_member` is what an object's class has under
    /// `name`.
    fn described(
        &mut self,
        value: &Value,
        name: &str,
        class_member: Option<&Value>,
    ) -> Result<Option<Value>, Exception> {
        let (descriptor, instance, class) = match value {
            Value::Object(object) => match class_member {
                Some(d @ Value::Object(_)) => (d.clone(), value.clone(), object.class.clone()),
                _ => return Ok(None),
            },
            Value::Class(class) => match class.members.borrow().get_str(name) {
                Some(d @ Value::Object(_)) => (d, Value::None, class.clone()),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let Some(get) = self.descriptor_member(&descriptor, Protocol::Get) else {
            return Ok(None);
        };
        if let Value::Object(object) = value
            && object.fields.borrow().get_str(name).is_some()
            && self.descriptor_member(&descriptor, Protocol::Set).is_none()
        {
            return Ok(None);
        }
        let arguments = vec![descriptor, instance, Value::Class(class)];
        self.call_get(&get, arguments).map(Some)
    }

    /// Calls `get`, the `__get__` a descriptor's class has, with the
    /// descriptor, what it is read through and that one's type, as
    /// Python's type slot calls it: as it is found, unbound. A host
    /// function made to bind to a class (a class method) is only called
    /// bound, so found as it is here it is nothing to call.
    fn call_get(&mut self, get: &Value, arguments: Vec<Value>) -> Result<Value, Exception> {
        if let Value::Native(native) = get
            && native.binds_class
        {
            return Err(self.fault(Fault::Call {
                callee: get.clone(),
            }));
        }
        self.call(get, Arguments::new(arguments))
    }

    /// Calls the member `name` the host gives `receiver`, already bound to
    /// it, with `arguments`; `None` when it gives none.
    fn through_host(
        &mut self,
        receiver: &Value,
        name: Option<&str>,
        arguments: Vec<Value>,
    ) -> Result<Option<Value>, Exception> {
        let Some(member) = name.and_then(|name| self.host().member(receiver, name)) else {
            return Ok(None);
        };
        self.call(&member, Arguments::new(arguments)).map(Some)
    }

    /// `index` as a position in the sequence `of`, which has `length`
    /// elements, for an element to `access`.
    ///
    /// A sequence that can run user code to work out its index passes
    /// `None`: converting the index may itself change the sequence
    /// (an `__index__` that clears the list), so the length to check
    /// against is the one it has once the conversion is done.
    fn position(
        &mut self,
        of: &Value,
        index: &Value,
        length: Option<usize>,
        access: Access,
    ) -> Result<usize, Exception> {
        let whole = match number(index) {
            Some(crate::number::Number::Int(i)) => Some(i),
            Some(crate::number::Number::Float(_)) => None,
            None => self.whole_index(index)?,
        };
        let Some(i) = whole else {
            return Err(self.fault(Fault::NoPosition {
                of: of.clone(),
                index: index.clone(),
            }));
        };
        let length = match length {
            Some(length) => length,
            None => match of {
                Value::List(list) => list.borrow().len(),
                Value::Tuple(tuple) => tuple.len(),
                Value::Str(text) => self.text_indexes.of(text).len(),
                Value::Bytes(bytes) => bytes.len(),
                _ => 0,
            },
        };
        let at = if i < 0 { i + length as i128 } else { i };
        if at < 0 || at >= length as i128 {
            return Err(self.fault(Fault::Position {
                of: of.clone(),
                index: i,
                length,
                access,
            }));
        }
        Ok(at as usize)
    }

    /// The whole number the object `value` stands for as an index: the
    /// integer it extends, or what its class's index member gives
    /// ([`Host::index_method`], Python's `__index__`), which must be an
    /// integer. `None` for anything else.
    ///
    /// [`Host::index_method`]: crate::Host::index_method
    pub fn whole_index(&mut self, value: &Value) -> Result<Option<i128>, Exception> {
        let Value::Object(_) = value else {
            return Ok(None);
        };
        match self.host().unwrap(value) {
            Some(Value::Int(i)) => return Ok(Some(i)),
            Some(Value::Bool(b)) => return Ok(Some(i128::from(b))),
            _ => {}
        }
        let Some(name) = self.host().index_method() else {
            return Ok(None);
        };
        // The member is looked up as Python looks a special method up, which
        // binds it: a plain method takes the instance, a `@classmethod` the
        // class, and a `@property` is read. Passing the instance as an
        // argument instead would reject all but the first.
        let Some(member) = self.special_member(value, name)? else {
            return Ok(None);
        };
        let given = self.call(&member, Arguments::default())?;
        let whole = match &given {
            Value::Int(i) => Some(*i),
            Value::Bool(b) => Some(i128::from(*b)),
            Value::Object(_) => match self.host().unwrap(&given) {
                Some(Value::Int(i)) => Some(i),
                _ => None,
            },
            _ => None,
        };
        match whole {
            Some(whole) => Ok(Some(whole)),
            None => Err(self.fault(Fault::NotWhole {
                method: name.to_string(),
                given,
            })),
        }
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
        let keyed;
        let index = match target {
            Value::Map(map) => {
                keyed = self.key_in(index, map)?;
                &keyed
            }
            _ => index,
        };
        match target {
            Value::List(list) => {
                if let Some(bounds) = index.opaque::<SliceValue>() {
                    return self.store_slice(
                        list,
                        &bounds.start,
                        &bounds.stop,
                        &bounds.step,
                        Some(&value),
                    );
                }
                let at = self.position(target, index, None, Access::Set)?;
                list.borrow_mut()[at] = value;
                Ok(())
            }
            Value::Map(map) => {
                // The key is worked out before the map is borrowed.
                let Some(k) = index.key() else {
                    return Err(self.fault(Fault::NoKey { key: index.clone() }));
                };
                map.borrow_mut().insert_keyed(k, index.clone(), value);
                Ok(())
            }
            other => {
                let arguments = vec![index.clone(), value.clone()];
                if self
                    .protocol(other, Protocol::SetIndex, arguments)?
                    .is_some()
                {
                    return Ok(());
                }
                match self.host().unwrap(other) {
                    Some(inner) => self.set_index(&inner, index, value),
                    None => Err(self.fault(Fault::NoElements {
                        of: other.clone(),
                        access: Access::Set,
                    })),
                }
            }
        }
    }

    /// Removes a map's key or a list's element.
    pub fn remove(&mut self, container: &Value, key: &Value) -> Result<(), Exception> {
        let keyed;
        let key = match container {
            Value::Map(map) => {
                keyed = self.key_in(key, map)?;
                &keyed
            }
            _ => key,
        };
        match container {
            Value::Map(map) => {
                let Some(k) = key.key() else {
                    return Err(self.fault(Fault::NoKey { key: key.clone() }));
                };
                let removed = map.borrow_mut().remove_keyed(&k);
                match removed {
                    Some(_) => Ok(()),
                    None => Err(self.missing_key(key)),
                }
            }
            Value::List(list) => {
                if let Some(bounds) = key.opaque::<SliceValue>() {
                    return self.store_slice(list, &bounds.start, &bounds.stop, &bounds.step, None);
                }
                let at = self.position(container, key, None, Access::Remove)?;
                list.borrow_mut().remove(at);
                Ok(())
            }
            other => {
                if self
                    .protocol(other, Protocol::RemoveIndex, vec![key.clone()])?
                    .is_some()
                {
                    return Ok(());
                }
                match self.host().unwrap(other) {
                    Some(inner) => self.remove(&inner, key),
                    None => Err(self.fault(Fault::NoElements {
                        of: other.clone(),
                        access: Access::Remove,
                    })),
                }
            }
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
            scope.bind(&place.root, value);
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
                Projection::Target => return Err(self.no_memory()),
                Projection::TupleIndex(idx) => match &target {
                    Value::Tuple(els) => els
                        .get(*idx)
                        .cloned()
                        .ok_or_else(|| self.error(ErrorKind::Index, "tuple index out of range"))?,
                    other => {
                        return Err(self.error(
                            ErrorKind::Type,
                            &format!("cannot tuple-index a {}", other.kind_name()),
                        ));
                    }
                },
            };
        }
        match last {
            Projection::Field(name) => self.set_member(&target, name, value),
            Projection::Index(index) => {
                let index = self.expression(code, index, scope)?;
                self.set_index(&target, &index, value)
            }
            Projection::Target => Err(self.no_memory()),
            Projection::TupleIndex(idx) => match &target {
                Value::Tuple(els) if *idx < els.len() => {
                    let mut updated = els.to_vec();
                    updated[*idx] = value;
                    if path.is_empty() {
                        scope.bind(&place.root, Value::tuple(updated));
                        Ok(())
                    } else {
                        Err(self.error(
                            ErrorKind::Type,
                            "nested tuple element mutation requires mutable storage",
                        ))
                    }
                }
                Value::Tuple(_) => Err(self.error(ErrorKind::Index, "tuple index out of range")),
                other => Err(self.error(
                    ErrorKind::Type,
                    &format!("cannot tuple-index a {}", other.kind_name()),
                )),
            },
        }
    }

    /// A reference to a value held in memory was reached: this evaluator
    /// has no memory, and runs such programs through the machine lowering.
    fn no_memory(&mut self) -> Exception {
        self.error(
            ErrorKind::Unsupported,
            "a reference to a value in memory: the evaluator has no memory",
        )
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
            Value::Object(_) | Value::Class(_) => {
                return self.object_elements(value);
            }
            Value::Opaque(any) if any.is::<crate::Generator>() || any.is::<crate::Lazy>() => {
                let mut steps = self.steps(value)?;
                let mut elements = vec![];
                while let Some(element) = self.step(&mut steps)? {
                    elements.push(element);
                }
                elements
            }
            // What an iterator over a list has yet to give.
            Value::Opaque(any) if any.is::<crate::Cursor>() => any
                .downcast_ref::<crate::Cursor>()
                .map(crate::Cursor::rest)
                .unwrap_or_default(),
            // What the host keeps and steps through itself: each element
            // it gives until it has no more.
            Value::Opaque(_) if self.host().steps_itself(value) => {
                let mut steps = crate::Steps::Iterator(value.clone());
                let mut elements = vec![];
                while let Some(element) = self.step(&mut steps)? {
                    elements.push(element);
                }
                elements
            }
            other => match self.host().iterate(other) {
                Some(elements) => elements,
                None => {
                    return Err(self.fault(Fault::Iterate {
                        value: other.clone(),
                    }));
                }
            },
        })
    }

    /// The elements of an object: those of the iterator its class gives,
    /// or, when that is an iterator object, each next one it gives until it
    /// is exhausted.
    fn object_elements(&mut self, value: &Value) -> Result<Vec<Value>, Exception> {
        let iterator = match self.protocol(value, Protocol::Iterate, vec![])? {
            Some(iterator) => iterator,
            None => {
                if let Some(mut steps) = self.sequence_steps(value) {
                    let mut elements = vec![];
                    while let Some(element) = self.step(&mut steps)? {
                        elements.push(element);
                    }
                    return Ok(elements);
                }
                match self.host().unwrap(value) {
                    Some(inner) => return self.elements(&inner),
                    None => match self.host().iterate(value) {
                        Some(elements) => return Ok(elements),
                        None => {
                            return Err(self.fault(Fault::Iterate {
                                value: value.clone(),
                            }));
                        }
                    },
                }
            }
        };
        let Value::Object(_) = &iterator else {
            return self.elements(&iterator);
        };
        let mut elements = vec![];
        loop {
            match self.protocol(&iterator, Protocol::Next, vec![]) {
                Ok(Some(element)) => elements.push(element),
                Ok(None) if iterator.same(value) => {
                    return Err(self.fault(Fault::Iterate {
                        value: value.clone(),
                    }));
                }
                Ok(None) => return self.elements(&iterator),
                Err(e) if self.host().exhausted(&e.value) => return Ok(elements),
                Err(e) => return Err(e),
            }
        }
    }

    /// The number of elements, entries or characters.
    pub fn length(&mut self, value: &Value) -> Result<usize, Exception> {
        Ok(match value {
            Value::List(list) => list.borrow().len(),
            Value::Tuple(tuple) => tuple.len(),
            Value::Str(text) => self.text_indexes.of(text).len(),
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
        // Resolve non-built-in targets before converting bounds: a program
        // class's `__getitem__` receives the bounds as written (even strings
        // or a zero step), and a built-in subclass unwraps once so each
        // bound's `__index__` runs only once.
        match value {
            Value::List(_) | Value::Tuple(_) | Value::Str(_) | Value::Bytes(_) => {}
            other => {
                if matches!(other, Value::Object(_)) {
                    let bounds = Value::Opaque(Rc::new(SliceValue {
                        start: start.clone().unwrap_or(Value::None),
                        stop: stop.clone().unwrap_or(Value::None),
                        step: step.clone().unwrap_or(Value::None),
                    }));
                    if let Some(found) = self.protocol(other, Protocol::Index, vec![bounds])? {
                        return Ok(found);
                    }
                }
                if let Some(inner) = self.host().unwrap(other) {
                    return self.slice(&inner, start, stop, step);
                }
                return Err(self.fault(Fault::NoSlice { of: other.clone() }));
            }
        }
        // The bounds become integers before the sequence's length is read: a
        // bound's `__index__` runs user code, which may change it.
        let integer = |this: &mut Self, v: Option<Value>| -> Result<Option<i128>, Exception> {
            match v {
                None | Some(Value::None) => Ok(None),
                Some(Value::Int(i)) => Ok(Some(i)),
                // A bool is an integer: `s[True:]` starts at 1.
                Some(Value::Bool(b)) => Ok(Some(i128::from(b))),
                Some(other) => match this.whole_index(&other)? {
                    Some(i) => Ok(Some(i)),
                    None => Err(this.fault(Fault::SliceBound { bound: other })),
                },
            }
        };
        let step = integer(self, step)?.unwrap_or(1);
        if step == 0 {
            return Err(self.error(ErrorKind::Value, "a slice step of zero"));
        }
        let (start, stop) = (integer(self, start)?, integer(self, stop)?);
        let length = match value {
            Value::List(list) => list.borrow().len(),
            Value::Tuple(tuple) => tuple.len(),
            Value::Str(text) => self.text_indexes.of(text).len(),
            Value::Bytes(bytes) => bytes.len(),
            _ => unreachable!("non-built-in sequences returned above"),
        } as i128;
        let clamp = |i: i128, low: i128, high: i128| {
            let i = if i < 0 { i + length } else { i };
            i.clamp(low, high)
        };
        // The positions picked, in order.
        let (first, end) = if step > 0 {
            (
                start.map_or(0, |s| clamp(s, 0, length)),
                stop.map_or(length, |s| clamp(s, 0, length)),
            )
        } else {
            (
                start.map_or(length - 1, |s| clamp(s, -1, length - 1)),
                stop.map_or(-1, |s| clamp(s, -1, length - 1)),
            )
        };
        let picked = std::iter::successors(Some(first), |i| Some(i + step))
            .take_while(|&i| if step > 0 { i < end } else { i > end })
            .map(|i| i as usize);
        // A run of neighbours is copied as it is.
        let run = (step == 1).then(|| first as usize..end.max(first) as usize);
        Ok(match value {
            Value::List(list) => {
                let list = list.borrow();
                Value::list(match run {
                    Some(run) => list[run].to_vec(),
                    None => picked.map(|i| list[i].clone()).collect(),
                })
            }
            Value::Tuple(tuple) => Value::tuple(match run {
                Some(run) => tuple[run].to_vec(),
                None => picked.map(|i| tuple[i].clone()).collect(),
            }),
            Value::Bytes(bytes) => Value::Bytes(match run {
                Some(run) => bytes[run].into(),
                None => picked.map(|i| bytes[i]).collect(),
            }),
            Value::Str(text) => {
                let index = self.text_indexes.of(text);
                Value::str(match run {
                    Some(run) => index.run(run).to_string(),
                    None => picked.map(|i| index.char(i)).collect::<String>(),
                })
            }
            _ => unreachable!("only sequences have a length here"),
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
                    None => return Err(self.fault(Fault::Convert { value, to })),
                }
            }
            (ValueType::Float, Value::Float(_)) => value,
            (ValueType::Float, Value::Int(i)) => Value::Float(*i as f64),
            (ValueType::Float, Value::Bool(b)) => Value::Float(f64::from(u8::from(*b))),
            (ValueType::Float, Value::Str(text)) => match text.trim().parse::<f64>() {
                Ok(f) => Value::Float(f),
                Err(_) => return Err(self.fault(Fault::Convert { value, to })),
            },
            // A binary32 float is held as the binary64 of the same value.
            (ValueType::Float32, Value::Float(f)) => Value::Float(f64::from(*f as f32)),
            (ValueType::Float32, Value::Int(i)) => Value::Float(f64::from(*i as f32)),
            (ValueType::Float32, Value::Bool(b)) => Value::Float(f64::from(u8::from(*b))),
            (ValueType::Float32, Value::Str(text)) => match text.trim().parse::<f32>() {
                Ok(f) => Value::Float(f64::from(f)),
                Err(_) => return Err(self.fault(Fault::Convert { value, to })),
            },
            (ValueType::Unit, _) => Value::None,
            (to, _) => return Err(self.fault(Fault::Convert { value, to })),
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
            Value::Opaque(op) => {
                if let Some(d) = op.downcast_ref::<crate::decimal_value::DecimalValue>() {
                    d.to_string()
                } else {
                    format!("{value:?}")
                }
            }
            other => format!("{other:?}"),
        }
    }
}

/// The map a key is readied for: one the program can reach, borrowed only
/// while it is read, or one being built.
#[derive(Clone, Copy)]
enum Among<'m> {
    Shared(&'m std::cell::RefCell<crate::Map>),
    Building(&'m crate::Map),
}

impl Among<'_> {
    fn with<T>(&self, read: impl FnOnce(&crate::Map) -> T) -> T {
        match self {
            Among::Shared(map) => read(&map.borrow()),
            Among::Building(map) => read(map),
        }
    }
}

/// Whether the member `name` that `class` has comes from one of the
/// program's classes naming a host hash for itself (Python's `__hash__ =
/// object.__hash__`), rather than from the root class every class derives
/// from, or from a host type's own hash (`hash`, what a `str` hashes by).
fn names_host_hash(class: &Rc<crate::Class>, name: &str) -> bool {
    let provider = std::iter::once(class.clone())
        .chain(class.ancestors())
        .find(|c| c.members.borrow().get_str(name).is_some());
    let Some(provider) = provider else {
        return false;
    };
    if provider.bases.is_empty() {
        return false;
    }
    matches!(
        provider.members.borrow().get_str(name),
        Some(Value::Native(native)) if &*native.name != "hash"
    )
}
