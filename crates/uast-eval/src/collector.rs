//! Collecting reference cycles among the values a program made.

use crate::live::Live;
use crate::tracked::Tracked;
use crate::{Interpreter, Scope, Value};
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
        self.schedule.allocated += 1;
        if self.schedule.young_due() {
            self.collect_due();
        } else if self.tracked.len() >= self.swept_at {
            self.sweep();
        }
    }

    /// Drops what is no longer alive and reindexes the rest.
    fn sweep(&mut self) {
        let young = self.schedule.young;
        let mut kept_old = 0;
        let mut n = 0;
        self.tracked.retain(|t| {
            let alive = t.alive();
            if alive && n < young {
                kept_old += 1;
            }
            n += 1;
            alive
        });
        self.schedule.young = kept_old;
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

    /// Runs the collection due: the values watched since the last one, or
    /// every watched value when enough have outlived young collections.
    fn collect_due(&mut self) {
        if self.schedule.full_due() {
            self.collect();
        } else {
            let young = self.schedule.young;
            self.collect_from(young);
            let kept = self.tracked.len() - young;
            self.schedule.promoted += kept;
        }
    }

    /// Frees the values the program made that only reach each other: a
    /// closure and the scope holding it, a list holding itself. A value
    /// anything else still refers to (the caller, the host, a value the
    /// evaluator does not watch) is kept, with everything it reaches.
    /// Gives how many values it freed.
    ///
    /// Each watched value's references are counted against the references
    /// other watched values hold to it; one with more is reachable from
    /// outside. What no such value reaches is garbage and is emptied, which
    /// breaks its cycles.
    pub fn collect(&mut self) -> usize {
        let freed = self.collect_from(0);
        self.schedule.promoted = 0;
        self.schedule.long_lived = self.tracked.len();
        // A field name no object keys a field by any more is held no more.
        self.names.retain(|name| Rc::strong_count(name) > 1);
        crate::interned::forget_unused();
        // What each class keeps of where its members are found is begun
        // again, so that it holds no more than the names asked for since.
        crate::resolution::names_changed();
        freed
    }

    /// Collects among the values watched from `from` on, those watched
    /// since a collection when it is the young generation's start: a
    /// reference to one of them from an older value counts as one from
    /// outside, so that whatever an older value reaches is kept. What is
    /// kept is then old.
    fn collect_from(&mut self, from: usize) -> usize {
        self.schedule.allocated = 0;
        // The watched values from `from` on, each at its place there less
        // `from`; one no longer alive is `None`.
        let nodes: Vec<Option<Live>> = self.tracked[from..].iter().map(Tracked::upgrade).collect();
        let tracked_at = &self.tracked_at;
        let node_at = |address: usize| {
            let at = *tracked_at.get(&address)?;
            let n = at.checked_sub(from)?;
            nodes.get(n)?.as_ref().map(|_| n)
        };
        let host: &mut dyn crate::Host = &mut *self.host;
        let mut held = |v: &Value| host.held(v).unwrap_or_default();
        // What each node refers to among the nodes, its references from
        // `starts[n]` to `starts[n + 1]` in `targets`. A value whose
        // contents are being read or changed while the collector runs (a
        // list being sorted by a key the program computes) is in use: it
        // is kept, and what it holds counts as held from outside.
        let mut targets: Vec<usize> = vec![];
        let mut starts: Vec<usize> = Vec::with_capacity(nodes.len() + 1);
        let mut in_use = vec![false; nodes.len()];
        let mut addresses: Vec<usize> = vec![];
        for (n, node) in nodes.iter().enumerate() {
            starts.push(targets.len());
            let Some(node) = node else { continue };
            addresses.clear();
            if node.edges(&mut held, &mut addresses).is_none() {
                in_use[n] = true;
                continue;
            }
            targets.extend(addresses.iter().filter_map(|&a| node_at(a)));
        }
        starts.push(targets.len());
        let mut internal = vec![0usize; nodes.len()];
        for &t in &targets {
            internal[t] += 1;
        }
        let mut reached = vec![false; nodes.len()];
        let mut stack: Vec<usize> = (0..nodes.len())
            .filter(|&n| {
                nodes[n]
                    .as_ref()
                    .is_some_and(|node| in_use[n] || node.references() > internal[n])
            })
            .collect();
        while let Some(n) = stack.pop() {
            if reached[n] {
                continue;
            }
            reached[n] = true;
            let edges = &targets[starts[n]..starts[n + 1]];
            stack.extend(edges.iter().copied().filter(|&t| !reached[t]));
        }
        drop((targets, starts, internal, stack));
        let mut freed = 0;
        for (n, node) in nodes.iter().enumerate() {
            if let Some(node) = node
                && !reached[n]
            {
                node.clear();
                freed += 1;
            }
        }
        drop(nodes);
        // What survives stays watched, as old values.
        let mut at = from;
        let tracked_at = &mut self.tracked_at;
        let mut kept = self.tracked.split_off(from);
        let mut moved = false;
        kept.retain(|t| {
            if t.alive() {
                if moved {
                    tracked_at.insert(t.address(), at);
                }
                at += 1;
                true
            } else {
                tracked_at.remove(&t.address());
                moved = true;
                false
            }
        });
        self.tracked.append(&mut kept);
        self.schedule.young = self.tracked.len();
        self.swept_at = self.swept_at.max(self.tracked.len().max(32) * 2);
        freed
    }

    /// Whether the collector runs on its own as the program goes.
    pub fn collecting(&self) -> bool {
        self.schedule.enabled
    }

    /// Lets the collector run on its own, or stops it (Python's
    /// `gc.enable` and `gc.disable`); [`collect`](Self::collect) still
    /// runs when called.
    pub fn set_collecting(&mut self, enabled: bool) {
        self.schedule.enabled = enabled;
    }

    /// How many values may be watched before the collector runs on its
    /// own, and how many have been since it last ran.
    pub fn collect_threshold(&self) -> (i32, usize) {
        (self.schedule.threshold, self.schedule.allocated)
    }

    /// Sets how many values may be watched before the collector runs on
    /// its own; 0 stops it and one below 0 runs it on every value, as
    /// Python's `gc.set_threshold` does with them.
    pub fn set_collect_threshold(&mut self, threshold: i32) {
        self.schedule.threshold = threshold;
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
