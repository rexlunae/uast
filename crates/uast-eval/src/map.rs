use crate::key_ref::KeyRef;
use crate::key_view::KeyView;
use crate::positions::{Keyed, Positions};
use crate::{ErrorKind, Key, Object, Scope, Value, value::equal};
use rustc_hash::FxHashMap as HashMap;
use std::rc::{Rc, Weak};

/// One entry: the key as worked out when it was set, the key as given,
/// and the value.
type Entry = (Key, Value, Value);

/// A map that keeps its entries in the order they were first inserted.
#[derive(Default)]
pub struct Map {
    entries: Vec<Option<Entry>>,
    /// Where each key's entry is.
    positions: Positions,
    /// How many entries are set (not removed).
    live: usize,
    /// The entries whose keys hold objects hashed by their class (see
    /// [`Key::Hashed`]), by each such hash: the keys a new one is compared
    /// with when it hashes alike.
    hashed: HashMap<i128, Vec<usize>>,
    /// How many keys are keys by value alone ([`Key::is_plain`]): those an
    /// object hashed alike may equal.
    plain: usize,
    /// Whether it is a module's namespace, the map its code runs in (see
    /// [`Value::module_namespace`](crate::Value::module_namespace)): the
    /// module itself unless its keys are data ([`Map::is_module`]).
    namespace: bool,
    /// The scope a module's code runs in, when it is that module's: what
    /// is set here the module's functions see as variables.
    scope: Option<Weak<Scope>>,
    /// Whether its keys are data only: reading a member of it reads one
    /// of a map's own members, never one of its keys.
    data: bool,
    /// Whether it holds the members of a class that keeps where its
    /// members are found (see [`Resolution`](crate::Resolution)), which a
    /// key added or removed here changes.
    names_watched: crate::names_watch::NamesWatch,
}

/// A copy is a plain map, linked to no scope and standing for no
/// namespace, whatever it was copied from; a map whose keys are data gives a
/// copy whose keys are data.
impl Clone for Map {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            positions: self.positions.clone(),
            live: self.live,
            hashed: self.hashed.clone(),
            plain: self.plain,
            namespace: false,
            scope: None,
            data: self.data,
            names_watched: Default::default(),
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

    /// An empty map whose keys are data only: a dictionary, whose members
    /// are a map's own (`get`, `items`), never its keys.
    pub fn data() -> Self {
        Self {
            data: true,
            ..Self::default()
        }
    }

    /// Makes its keys data only, as [`Map::data`]'s are: for the fields of
    /// an object or function given as a dictionary (Python's `__dict__`),
    /// which its keys must not shadow the members of.
    pub fn make_data(&mut self) {
        self.data = true;
    }

    /// Whether it stands for a namespace.
    pub fn is_namespace(&self) -> bool {
        self.namespace
    }

    /// Whether it is itself a module: a namespace that is no dictionary,
    /// as a module is where the host keeps it as its map
    /// ([`Host::module_value`](crate::Host::module_value)'s default). Such
    /// a module is a key by identity, equal only to itself: it can change,
    /// but it stays the same module. A namespace whose keys are data is a
    /// module's dictionary instead (Python's), keyed and compared as any.
    pub fn is_module(&self) -> bool {
        self.namespace && !self.data
    }

    /// A copy of its entries as a plain map: one whose attributes are a
    /// map's own (`get`, `items`), not its keys, and that is linked to no
    /// scope. What a class's `__dict__` gives.
    pub fn entries_copy(&self) -> Self {
        Self {
            data: true,
            ..self.clone()
        }
    }

    /// Whether its keys are data only, which members never read.
    pub fn is_data(&self) -> bool {
        self.data
    }

    /// Makes it the namespace of the module whose code runs in `scope`.
    pub(crate) fn run_in(&mut self, scope: &std::rc::Rc<Scope>) {
        self.namespace = true;
        self.scope = Some(std::rc::Rc::downgrade(scope));
    }

    /// Links it to `scope`, as a module's namespace is: what is set or
    /// removed here is bound or unbound there.
    /// It stays a plain map otherwise (equal by its entries).
    pub fn link(&mut self, scope: &Rc<Scope>) {
        self.scope = Some(Rc::downgrade(scope));
    }

    /// Has this map, a class's members, say from here on when a key is
    /// added to it or removed from it.
    pub(crate) fn watch_names(&self) {
        self.names_watched.begin();
    }

    /// A key has been added or removed.
    fn names_changed(&self) {
        self.names_watched.changed();
    }

    /// Sets (or, given no value, removes) the string key `name` without
    /// binding or unbinding it in the scope this map is linked to: for the
    /// scope keeping its namespace in step with itself.
    pub(crate) fn set_unlinked(&mut self, name: &str, value: Option<Value>) {
        let scope = self.scope.take();
        match value {
            Some(value) => self.insert_str(name, value),
            None => {
                let _ = self.remove(&Value::str(name));
            }
        }
        self.scope = scope;
    }

    /// Gives the entry set with key `old` the key `new`, keeping its place.
    pub fn rekey(&mut self, old: &Key, new: Key) {
        if self.contains_key(&new) {
            return;
        }
        if let Some(at) = self.positions.find(&self.entries, old.view()) {
            self.names_changed();
            self.positions.removed(at, old);
            if let Some(entry) = &mut self.entries[at] {
                entry.0 = new.clone();
            }
            self.plain = self.plain + usize::from(new.is_plain()) - usize::from(old.is_plain());
            // It is found under the hashes of the objects its key holds
            // now: none, once it is the key of an equal value.
            let (mut before, mut after) = (vec![], vec![]);
            hashes_of(old, &mut before);
            hashes_of(&new, &mut after);
            for h in before {
                if !after.contains(&h)
                    && let Some(same) = self.hashed.get_mut(&h)
                {
                    same.retain(|&p| p != at);
                    if same.is_empty() {
                        self.hashed.remove(&h);
                    }
                }
            }
            for h in after {
                let same = self.hashed.entry(h).or_default();
                if !same.contains(&at) {
                    same.push(at);
                }
            }
            self.positions.added(&self.entries, at, &new);
        }
    }

    /// Removes and gives the first entry (`last`: the last) by the key it
    /// was set with.
    pub fn pop_end(&mut self, last: bool) -> Option<(Value, Value)> {
        let found = if last {
            self.entries.iter().rev().flatten().next()
        } else {
            self.entries.iter().flatten().next()
        };
        let (k, key, _) = found?;
        let (k, key) = (k.clone(), key.clone());
        let value = self.remove_keyed(&k)?;
        Some((key, value))
    }

    /// Whether any key holds an object hashed by its class.
    pub fn has_hashed(&self) -> bool {
        !self.hashed.is_empty()
    }

    /// Whether any key is a key by value alone ([`Key::is_plain`]).
    pub fn has_plain(&self) -> bool {
        self.plain > 0
    }

    /// Makes it stand for a namespace.
    pub fn make_namespace(&mut self) {
        self.namespace = true;
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// The value of `key`; a type error when `key` cannot be a key.
    pub fn get(&self, key: &Value) -> Result<Option<Value>, ErrorKind> {
        let key = key.key().ok_or(ErrorKind::Type)?;
        Ok(self.get_key(&key))
    }

    pub fn get_key(&self, key: &Key) -> Option<Value> {
        let at = self.positions.find(&self.entries, key.view())?;
        self.entries[at].as_ref().map(|(_, _, v)| v.clone())
    }

    /// The value of the string key `name`.
    pub fn get_str(&self, name: &str) -> Option<Value> {
        let at = self.positions.find(&self.entries, KeyRef::Str(name))?;
        self.entries[at].as_ref().map(|(_, _, v)| v.clone())
    }

    /// Whether there is an entry for the string key `name`.
    pub fn has_str(&self, name: &str) -> bool {
        self.positions
            .find(&self.entries, KeyRef::Str(name))
            .is_some_and(|at| self.entries[at].is_some())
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
        match self.positions.find(&self.entries, k.view()) {
            Some(at) => {
                if let Some(entry) = &mut self.entries[at] {
                    entry.2 = value;
                }
            }
            None => {
                self.names_changed();
                let at = self.entries.len();
                let mut hashes = vec![];
                hashes_of(&k, &mut hashes);
                for h in hashes {
                    let same = self.hashed.entry(h).or_default();
                    if same.last() != Some(&at) {
                        same.push(at);
                    }
                }
                self.plain += usize::from(k.is_plain());
                self.live += 1;
                self.entries.push(Some((k, key, value)));
                let Some((k, _, _)) = &self.entries[at] else {
                    unreachable!("the entry was just set")
                };
                let k = k.clone();
                self.positions.added(&self.entries, at, &k);
            }
        }
    }

    /// Sets the string key `name` to `value` when it is set already, with
    /// no string made for it; gives `value` back when it is not.
    pub fn set_existing_str(&mut self, name: &str, value: Value) -> Result<(), Value> {
        let Some(at) = self.positions.find(&self.entries, KeyRef::Str(name)) else {
            return Err(value);
        };
        if let Some(scope) = self.linked_scope() {
            scope.define(name, value.clone());
        }
        if let Some(entry) = &mut self.entries[at] {
            entry.2 = value;
        }
        Ok(())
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
        let at = self.positions.find(&self.entries, k.view())?;
        self.names_changed();
        self.positions.removed(at, k);
        self.live -= 1;
        self.plain -= usize::from(k.is_plain());
        let mut hashes = vec![];
        hashes_of(k, &mut hashes);
        for h in hashes {
            if let Some(same) = self.hashed.get_mut(&h) {
                same.retain(|&p| p != at);
                if same.is_empty() {
                    self.hashed.remove(&h);
                }
            }
        }
        let removed = self.entries[at].take().map(|(_, key, v)| {
            // A module's functions no longer see a name taken out of it.
            if let (Some(scope), Value::Str(name)) = (self.linked_scope(), &key) {
                scope.unbind(name);
            }
            v
        });
        if self.entries.len() > 32 && self.live * 2 < self.entries.len() {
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
        self.positions.rebuild(&self.entries);
        for same in self.hashed.values_mut() {
            for at in same.iter_mut() {
                *at = moved[*at];
            }
        }
    }

    /// Gives back the room kept for entries not set: for an object's
    /// fields once its constructor has set them, which most objects keep.
    pub fn shrink_to_fit(&mut self) {
        if self.entries.len() > self.live {
            self.compact();
        }
        self.entries.shrink_to_fit();
        self.positions.shrink_to_fit(&self.entries);
    }

    pub fn clear(&mut self) {
        if let Some(scope) = self.linked_scope() {
            for (_, key, _) in self.entries.iter().flatten() {
                if let Value::Str(name) = key {
                    scope.unbind(name);
                }
            }
        }
        self.names_changed();
        self.entries.clear();
        self.positions.clear();
        self.live = 0;
        self.hashed.clear();
        self.plain = 0;
    }

    /// The objects hashed by their class to `hash` in this map's keys
    /// (inside tuples too), each with the number it is a key by here.
    pub fn hashed_like(&self, hash: i128) -> Vec<(Rc<Object>, usize)> {
        let mut out = vec![];
        for &at in self.hashed.get(&hash).into_iter().flatten() {
            if let Some((k, key, _)) = &self.entries[at] {
                objects_hashed(k, key, hash, &mut out);
            }
        }
        out
    }

    /// The objects hashed by their class to `hash` that are keys here
    /// themselves (not inside a tuple), or (`nested`) the elements of
    /// tuple keys.
    pub fn objects_hashed_like(&self, hash: i128, nested: bool) -> Vec<Rc<Object>> {
        if nested {
            // Only those inside tuple keys: a key itself is not an element.
            let mut found = vec![];
            for &at in self.hashed.get(&hash).into_iter().flatten() {
                if let Some((Key::Tuple(parts), Value::Tuple(values), _)) = &self.entries[at] {
                    for (k, v) in parts.iter().zip(values.iter()) {
                        objects_hashed(k, v, hash, &mut found);
                    }
                }
            }
            return found.into_iter().map(|(o, _)| o).collect();
        }
        let mut out = vec![];
        for &at in self.hashed.get(&hash).into_iter().flatten() {
            if let Some((Key::Hashed(h, _), Value::Object(o), _)) = &self.entries[at]
                && *h == hash
            {
                out.push(o.clone());
            }
        }
        out
    }

    /// The keys by value alone whose [`digest`](Key::digest) is `hash`:
    /// those an object its class hashes to `hash` may equal; or (`nested`)
    /// such values among the elements of tuple keys. Each is given as the
    /// value of the key it is here, which is what finds its entry (an
    /// object key matched to an equal value, `reconcile_maps`, is that
    /// value's key). Keys themselves are looked through only when the map
    /// has such keys.
    pub fn values_hashed_like(&self, hash: i128, nested: bool) -> Vec<Value> {
        let mut out = vec![];
        if nested {
            for (k, key, _) in self.entries.iter().flatten() {
                if let (Key::Tuple(parts), Value::Tuple(values)) = (k, key) {
                    for (part, value) in parts.iter().zip(values.iter()) {
                        plain_parts_hashed(part, value, hash, &mut out);
                    }
                }
            }
            return out;
        }
        if self.plain == 0 {
            return out;
        }
        self.entries
            .iter()
            .flatten()
            .filter(|(k, _, _)| k.is_plain() && k.digest() == hash)
            .filter_map(|(k, key, _)| held_value(k, key))
            .collect()
    }

    /// The entries with their keys as worked out when set, in insertion
    /// order.
    pub fn iter_keyed(&self) -> impl Iterator<Item = (&Key, &Value, &Value)> {
        self.entries.iter().flatten().map(|(k, key, v)| (k, key, v))
    }

    /// Sets the entries of `other` here, by the keys they were set with.
    pub fn extend_keyed(&mut self, other: &Map) {
        for (k, key, value) in other.iter_keyed() {
            self.insert_keyed(k.clone(), key.clone(), value.clone());
        }
    }

    /// Whether the key `k` is set.
    pub fn contains_key(&self, k: &Key) -> bool {
        self.positions.find(&self.entries, k.view()).is_some()
    }

    /// The scope of the module this map is the namespace of, while it runs.
    fn linked_scope(&self) -> Option<Rc<Scope>> {
        self.scope.as_ref().and_then(Weak::upgrade)
    }

    /// The entries, in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&Value, &Value)> {
        self.entries.iter().flatten().map(|(_, k, v)| (k, v))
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
            && self
                .entries
                .iter()
                .flatten()
                .all(|(k, _, v)| other.get_key(k).is_some_and(|w| equal(v, &w)))
    }
}

/// The hashes of the class-hashed objects in `k`.
fn hashes_of(k: &Key, out: &mut Vec<i128>) {
    match k {
        Key::Hashed(h, _) => out.push(*h),
        Key::Tuple(ks) => ks.iter().for_each(|k| hashes_of(k, out)),
        _ => {}
    }
}

/// The objects in `key` (worked out as `k`) hashed to `hash`, with their
/// numbers in `k`.
/// The value a key by value `k` is compared as: the value it was set
/// with (`1.0`, not `1`), unless the entry has since been given the key of
/// an equal value (`reconcile_maps`), whose value then finds it.
fn held_value(k: &Key, key: &Value) -> Option<Value> {
    if key.key().as_ref() == Some(k) {
        Some(key.clone())
    } else {
        k.value()
    }
}

/// The values of the keys by value in `k` (itself, or inside it), as
/// [`held_value`] gives them, whose digest is `hash`.
fn plain_parts_hashed(k: &Key, key: &Value, hash: i128, out: &mut Vec<Value>) {
    if k.is_plain()
        && k.digest() == hash
        && let Some(v) = held_value(k, key)
    {
        out.push(v);
    }
    if let (Key::Tuple(parts), Value::Tuple(values)) = (k, key) {
        for (part, value) in parts.iter().zip(values.iter()) {
            plain_parts_hashed(part, value, hash, out);
        }
    }
}

fn objects_hashed(k: &Key, key: &Value, hash: i128, out: &mut Vec<(Rc<Object>, usize)>) {
    match (k, key) {
        (Key::Hashed(h, n), Value::Object(o)) if *h == hash => out.push((o.clone(), *n)),
        (Key::Tuple(ks), Value::Tuple(vs)) => {
            for (k, v) in ks.iter().zip(vs.iter()) {
                objects_hashed(k, v, hash, out);
            }
        }
        _ => {}
    }
}

impl std::fmt::Debug for Map {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl Keyed for Vec<Option<Entry>> {
    fn key_at(&self, at: usize) -> Option<&Key> {
        self[at].as_ref().map(|(k, _, _)| k)
    }

    fn count(&self) -> usize {
        self.len()
    }
}
