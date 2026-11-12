use super::*;

/// A `HashMap`, `BTreeMap`, `HashSet` or `BTreeSet`: entries found by
/// what their keys hold. A set's entries have no values. Every map lists
/// its entries in key order, which a `BTreeMap` promises and a `HashMap`
/// may give.
pub struct RustMap {
    pub entries: RefCell<Vec<(Value, Value)>>,
    pub(crate) index: RefCell<HashMap<u64, Vec<usize>>>,
    pub set: bool,
    pub ordered: bool,
}

impl RustMap {
    pub(crate) fn find(&self, i: &mut Interpreter, k: &Value) -> Result<Option<usize>, Exception> {
        let h = hash(k);
        let candidates = self.index.borrow().get(&h).cloned().unwrap_or_default();
        for at in candidates {
            let existing = self.entries.borrow()[at].0.clone();
            if equal(i, &existing, k)? {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// The entry for `k` without running the program's own `==`.
    pub(crate) fn find_plain(&self, k: &Value) -> Option<usize> {
        let h = hash(k);
        let candidates = self.index.borrow().get(&h).cloned().unwrap_or_default();
        let kt = text(k);
        for at in candidates {
            let existing = &self.entries.borrow()[at].0;
            if existing.same(k)
                || (kt.is_some() && text(existing) == kt)
                || crate::library::format::debug_plain(existing)
                    == crate::library::format::debug_plain(k)
            {
                return Some(at);
            }
        }
        None
    }

    pub fn get(&self, i: &mut Interpreter, k: &Value) -> Result<Option<Value>, Exception> {
        let k = key(k);
        Ok(self
            .find(i, &k)?
            .map(|at| self.entries.borrow()[at].1.clone()))
    }

    pub fn get_plain(&self, k: &Value) -> Option<Value> {
        let k = key(k);
        self.find_plain(&k)
            .map(|at| self.entries.borrow()[at].1.clone())
    }

    pub fn insert(
        &self,
        i: &mut Interpreter,
        k: Value,
        v: Value,
    ) -> Result<Option<Value>, Exception> {
        let k = key(&k);
        if let Some(at) = self.find(i, &k)? {
            let old = std::mem::replace(&mut self.entries.borrow_mut()[at].1, v);
            return Ok(Some(old));
        }
        let at = self.entries.borrow().len();
        self.index
            .borrow_mut()
            .entry(hash(&k))
            .or_default()
            .push(at);
        self.entries.borrow_mut().push((k, v));
        Ok(None)
    }

    pub fn remove(
        &self,
        i: &mut Interpreter,
        k: &Value,
    ) -> Result<Option<(Value, Value)>, Exception> {
        let k = key(k);
        let Some(at) = self.find(i, &k)? else {
            return Ok(None);
        };
        let removed = self.entries.borrow_mut().remove(at);
        self.reindex();
        Ok(Some(removed))
    }

    pub(crate) fn reindex(&self) {
        let mut index: HashMap<u64, Vec<usize>> = HashMap::new();
        for (at, (k, _)) in self.entries.borrow().iter().enumerate() {
            index.entry(hash(k)).or_default().push(at);
        }
        *self.index.borrow_mut() = index;
    }

    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
        self.index.borrow_mut().clear();
    }

    pub fn len(&self) -> usize {
        self.entries.borrow().len()
    }

    /// The entries, in key order.
    pub fn items(&self, i: &mut Interpreter) -> Result<Vec<(Value, Value)>, Exception> {
        let mut items = self.entries.borrow().clone();
        let mut failed = None;
        items.sort_by(|a, b| match compare(i, &a.0, &b.0) {
            Ok(o) => o,
            Err(e) => {
                failed = Some(e);
                std::cmp::Ordering::Equal
            }
        });
        // Keys that do not order keep the order they were added in.
        if failed.is_some() {
            items = self.entries.borrow().clone();
        }
        Ok(items)
    }

    pub fn equal(&self, i: &mut Interpreter, other: &RustMap) -> Result<bool, Exception> {
        if self.len() != other.len() {
            return Ok(false);
        }
        let entries = self.entries.borrow().clone();
        for (k, v) in entries {
            match other.get(i, &k)? {
                Some(w) if equal(i, &v, &w)? => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    pub fn copy(&self, i: &mut Interpreter) -> Result<Value, Exception> {
        let copy = new_map(self.set, self.ordered);
        let entries = self.entries.borrow().clone();
        if let Some(m) = copy.opaque::<RustMap>() {
            for (k, v) in entries {
                let v = clone_value(i, &v)?;
                m.insert(i, k, v)?;
            }
        }
        Ok(copy)
    }
}
