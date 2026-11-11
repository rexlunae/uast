use crate::{ErrorKind, Key, Scope, Value, value::equal};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

/// A map that keeps its entries in the order they were first inserted.
#[derive(Default)]
pub struct Map {
    entries: Vec<Option<(Value, Value)>>,
    index: HashMap<Key, usize>,
    /// Whether it stands for a namespace (a module), which is itself
    /// whatever it holds: a key by identity, equal only to itself.
    namespace: bool,
    /// The scope a module's code runs in, when it is that module's: what
    /// is set here the module's functions see as variables.
    scope: Option<Weak<Scope>>,
}

/// A copy is a plain map, whatever it was copied from.
impl Clone for Map {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            index: self.index.clone(),
            namespace: false,
            scope: None,
        }
    }
}

impl Map {
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty map standing for a namespace.
    pub fn namespace() -> Self {
        Self {
            namespace: true,
            ..Self::default()
        }
    }

    /// Whether it stands for a namespace.
    pub fn is_namespace(&self) -> bool {
        self.namespace
    }

    /// Makes it the namespace of the module whose code runs in `scope`.
    pub(crate) fn run_in(&mut self, scope: &std::rc::Rc<Scope>) {
        self.namespace = true;
        self.scope = Some(std::rc::Rc::downgrade(scope));
    }

    /// Makes it stand for a namespace.
    pub fn make_namespace(&mut self) {
        self.namespace = true;
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// The value of `key`; a type error when `key` cannot be a key.
    pub fn get(&self, key: &Value) -> Result<Option<Value>, ErrorKind> {
        let key = key.key().ok_or(ErrorKind::Type)?;
        Ok(self.get_key(&key))
    }

    pub fn get_key(&self, key: &Key) -> Option<Value> {
        let at = *self.index.get(key)?;
        self.entries[at].as_ref().map(|(_, v)| v.clone())
    }

    /// The value of the string key `name`.
    pub fn get_str(&self, name: &str) -> Option<Value> {
        self.get_key(&Key::Str(name.into()))
    }

    /// Sets `key` to `value`, keeping the key's place when it was there.
    pub fn insert(&mut self, key: Value, value: Value) -> Result<(), ErrorKind> {
        let k = key.key().ok_or(ErrorKind::Type)?;
        self.insert_keyed(k, key, value);
        Ok(())
    }

    /// Sets the entry for `key`, whose key `k` was worked out before this
    /// map was borrowed (a namespace's key is itself, which a borrow of it
    /// would hide).
    pub fn insert_keyed(&mut self, k: Key, key: Value, value: Value) {
        if let (Some(scope), Value::Str(name)) = (self.linked_scope(), &key) {
            scope.define(name, value.clone());
        }
        match self.index.get(&k) {
            Some(&at) => {
                if let Some(entry) = &mut self.entries[at] {
                    entry.1 = value;
                }
            }
            None => {
                self.index.insert(k, self.entries.len());
                self.entries.push(Some((key, value)));
            }
        }
    }

    pub fn insert_str(&mut self, name: &str, value: Value) {
        let _ = self.insert(Value::str(name), value);
    }

    /// Removes `key`, giving its value; a type error when `key` cannot be a key.
    pub fn remove(&mut self, key: &Value) -> Result<Option<Value>, ErrorKind> {
        let k = key.key().ok_or(ErrorKind::Type)?;
        Ok(self.remove_keyed(&k))
    }

    /// Removes the entry whose key is `k`, worked out before this map was
    /// borrowed, giving its value.
    pub fn remove_keyed(&mut self, k: &Key) -> Option<Value> {
        let at = self.index.remove(k)?;
        let removed = self.entries[at].take().map(|(key, v)| {
            // A module's functions no longer see a name taken out of it.
            if let (Some(scope), Value::Str(name)) = (self.linked_scope(), &key) {
                scope.unbind(name);
            }
            v
        });
        if self.entries.len() > 32 && self.index.len() * 2 < self.entries.len() {
            self.compact();
        }
        removed
    }

    fn compact(&mut self) {
        // Where each entry moves to; the keys stay as they were worked out,
        // since a key that is this map itself cannot be worked out now.
        let mut moved = Vec::with_capacity(self.entries.len());
        let mut kept = 0;
        for entry in &self.entries {
            moved.push(kept);
            kept += usize::from(entry.is_some());
        }
        self.entries.retain(Option::is_some);
        for at in self.index.values_mut() {
            *at = moved[*at];
        }
    }

    pub fn clear(&mut self) {
        if let Some(scope) = self.linked_scope() {
            for (key, _) in self.entries.iter().flatten() {
                if let Value::Str(name) = key {
                    scope.unbind(name);
                }
            }
        }
        self.entries.clear();
        self.index.clear();
    }

    /// The scope of the module this map is the namespace of, while it runs.
    fn linked_scope(&self) -> Option<Rc<Scope>> {
        self.scope.as_ref().and_then(Weak::upgrade)
    }

    /// The entries, in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&Value, &Value)> {
        self.entries.iter().flatten().map(|(k, v)| (k, v))
    }

    pub fn keys(&self) -> Vec<Value> {
        self.iter().map(|(k, _)| k.clone()).collect()
    }

    pub fn values(&self) -> Vec<Value> {
        self.iter().map(|(_, v)| v.clone()).collect()
    }

    /// Whether both have the same keys with equal values.
    pub fn equal(&self, other: &Map) -> bool {
        self.len() == other.len()
            && self.entries.iter().flatten().all(|(k, v)| {
                k.key()
                    .and_then(|k| other.get_key(&k))
                    .is_some_and(|w| equal(v, &w))
            })
    }
}

impl std::fmt::Debug for Map {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}
