//! Collecting reference cycles among the values a program made.

use crate::live::Live;
use crate::tracked::Tracked;
use crate::{Interpreter, Scope, Value};
use rustc_hash::FxHashMap as HashMap;
use std::rc::Rc;

impl Interpreter {
    /// Watches `value`, if it can hold references, for [`collect`](Self::collect).
    pub(crate) fn track(&mut self, value: &Value) {
        if let Some(tracked) = Tracked::of(value) {
            self.push_tracked(tracked);
        } else if let Value::Opaque(o) = value
            && self.host().holds(value)
        {
            self.push_tracked(Tracked::Opaque(Rc::downgrade(o)));
        }
    }

    /// Watches `value` for [`collect`](Self::collect) and
    /// [`discard`](Self::discard), as a host that stores a value inside
    /// another (a list's `append`) does for both, so that a cycle it makes
    /// is freed.
    pub fn watch(&mut self, value: &Value) {
        self.track(value);
    }

    /// The namespace map of the module whose code is running now (Python's
    /// `globals()`), kept in step with its variables. It is watched for
    /// [`collect`](Self::collect), since a module that stores it in one of
    /// its own variables makes it hold itself.
    pub fn module_namespace(&mut self) -> Option<Value> {
        let scope = self.current_scope()?.module_scope();
        let map = Value::Map(scope.namespace());
        self.track(&map);
        Some(map)
    }

    pub(crate) fn track_scope(&mut self, scope: &Rc<Scope>) {
        self.push_tracked(Tracked::Scope(Rc::downgrade(scope)));
    }

    /// Watches an allocation once: one already watched and still alive is
    /// not added again, however often the program reads or stores it.
    fn push_tracked(&mut self, tracked: Tracked) {
        let address = tracked.address();
        if let Some(&at) = self.tracked_at.get(&address)
            && self.tracked.get(at).is_some_and(Tracked::alive)
        {
            return;
        }
        self.tracked_at.insert(address, self.tracked.len());
        self.tracked.push(tracked);
        if self.tracked.len() >= self.swept_at {
            self.sweep();
        }
    }

    /// Drops what is no longer alive and reindexes the rest.
    fn sweep(&mut self) {
        self.tracked.retain(Tracked::alive);
        self.tracked_at = self
            .tracked
            .iter()
            .enumerate()
            .map(|(n, t)| (t.address(), n))
            .collect();
        self.swept_at = self.tracked.len().max(32) * 2;
    }

    /// How many allocations the collector watches.
    pub fn watched(&self) -> usize {
        self.tracked.len()
    }

    /// Frees the values the program made that only reach each other: a
    /// closure and the scope holding it, a list holding itself. A value
    /// anything else still refers to (the caller, the host, a value the
    /// evaluator does not watch) is kept, with everything it reaches.
    ///
    /// Each watched value's references are counted against the references
    /// other watched values hold to it; one with more is reachable from
    /// outside. What no such value reaches is garbage and is emptied, which
    /// breaks its cycles.
    pub fn collect(&mut self) {
        let tracked = std::mem::take(&mut self.tracked);
        let mut nodes: Vec<Live> = vec![];
        let mut index: HashMap<usize, usize> = HashMap::default();
        for t in &tracked {
            if let Some(live) = t.upgrade() {
                let address = live.address();
                if index.contains_key(&address) {
                    continue;
                }
                index.insert(address, nodes.len());
                nodes.push(live);
            }
        }
        let host = self.host();
        let mut held = |v: &Value| host.held(v).unwrap_or_default();
        let edges: Vec<Vec<usize>> = nodes
            .iter()
            .map(|n| {
                n.edges(&mut held)
                    .into_iter()
                    .filter_map(|a| index.get(&a).copied())
                    .collect()
            })
            .collect();
        let mut internal = vec![0usize; nodes.len()];
        for targets in &edges {
            for &t in targets {
                internal[t] += 1;
            }
        }
        let mut reached = vec![false; nodes.len()];
        let mut stack: Vec<usize> = (0..nodes.len())
            .filter(|&n| nodes[n].references() > internal[n])
            .collect();
        while let Some(n) = stack.pop() {
            if reached[n] {
                continue;
            }
            reached[n] = true;
            stack.extend(edges[n].iter().copied().filter(|&t| !reached[t]));
        }
        for (n, node) in nodes.iter().enumerate() {
            if !reached[n] {
                node.clear();
            }
        }
        // What survives stays watched.
        self.tracked = tracked;
        drop(nodes);
        self.sweep();
        // A field name no object keys a field by any more is held no more.
        self.names.retain(|name| Rc::strong_count(name) > 1);
    }
}

#[cfg(test)]
mod tests {
    use crate::{BareHost, Interpreter};

    #[test]
    fn collecting_forgets_field_names_no_object_keys_by() {
        let mut i = Interpreter::new(BareHost);
        let kept = i.field_name("kept");
        drop(i.field_name("gone"));
        assert_eq!(i.names.len(), 2);
        i.collect();
        assert_eq!(i.names.len(), 1);
        assert!(std::rc::Rc::ptr_eq(&kept, &i.field_name("kept")));
    }
}
