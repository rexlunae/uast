//! Collecting reference cycles among the values a program made.

use crate::edge::Edge;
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
        } else if let Value::Tuple(t) = value
            && self.host().kept_with(t).is_some()
        {
            // An empty tuple holds nothing of its own, but the host may
            // keep something with it (a Python named tuple's type).
            self.push_tracked(Tracked::Tuple(Rc::downgrade(t)));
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
        let scope = self.calls.last()?.module_scope();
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
        let recent = self.schedule.recent;
        let mut kept_old = 0;
        let mut kept_long = 0;
        let mut n = 0;
        self.tracked.retain(|t| {
            let alive = t.alive();
            if alive && n < young {
                kept_old += 1;
            }
            if alive && n < recent {
                kept_long += 1;
            }
            n += 1;
            alive
        });
        self.schedule.young = kept_old;
        self.schedule.recent = kept_long;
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

    /// Runs the collection due: the values watched since the last one;
    /// or, when enough of those have outlived young collections, the
    /// values watched since the last full collection, which is where
    /// what a program builds and lets go of a piece at a time is; or
    /// every watched value, when enough outlived that too, or as many
    /// outlived young collections as the last full one kept (so that a
    /// cycle among the old values is not kept for good).
    fn collect_due(&mut self) {
        if !self.schedule.recent_due() {
            let young = self.schedule.young;
            let freed = self.collect_from(young);
            self.schedule.collected(0, freed);
            let kept = self.tracked.len() - young;
            self.schedule.promoted += kept;
            self.schedule.outlived += kept;
        } else if self.schedule.recent_pays && !self.schedule.full_overdue() {
            let recent = self.schedule.recent.min(self.tracked.len());
            let looked = self.tracked.len() - recent;
            let freed = self.collect_from(recent);
            self.schedule.collected(1, freed);
            self.schedule.looked_at_recent(looked, freed);
            self.schedule.promoted = 0;
            if self.schedule.full_due(self.tracked.len() - recent) {
                self.collect();
            }
        } else {
            self.collect();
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
        let looked = self.tracked.len() - self.schedule.recent.min(self.tracked.len());
        self.host.forget_dead();
        let freed = self.collect_from(0);
        self.schedule.collected(2, freed);
        self.schedule.looked_at_recent(looked, freed);
        self.schedule.promoted = 0;
        self.schedule.outlived = 0;
        self.schedule.long_lived = self.tracked.len();
        self.schedule.recent = self.tracked.len();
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
        let tracked = &mut self.tracked;
        let tracked_at = &mut self.tracked_at;
        let host: &mut dyn crate::Host = &mut *self.host;
        let mut nodes: Vec<Option<Live>> = tracked[from..].iter().map(Tracked::upgrade).collect();
        // What each node refers to among the nodes, its references from
        // `starts[n]` to `starts[n + 1]` in `targets`. A value whose
        // contents are being read or changed while the collector runs (a
        // list being sorted by a key the program computes) is in use: it
        // is kept, and what it holds counts as held from outside.
        //
        // A value a node refers to that was not watched (a tuple inside
        // the tuple the program stored, the scope of a block a closure was
        // made in) is watched from here on and is a node too: a cycle
        // through it is otherwise held by a reference nothing accounts for.
        let mut targets: Vec<usize> = vec![];
        let mut starts: Vec<usize> = Vec::with_capacity(nodes.len() + 1);
        let mut in_use: Vec<bool> = Vec::with_capacity(nodes.len());
        let mut found: Vec<Option<Live>> = vec![];
        // The nodes that are scopes of a stopped generator's calls: its
        // stack's references to them are its own, not ones from outside.
        let mut frames: Vec<usize> = vec![];
        let mut n = 0;
        while n < nodes.len() {
            starts.push(targets.len());
            in_use.push(false);
            if let Some(node) = &nodes[n] {
                let before = targets.len();
                let frames_before = frames.len();
                let read = node.edges(host, &mut |host, edge| {
                    let Some(address) = edge.address() else {
                        return false;
                    };
                    let frame = matches!(&edge, Edge::Frame(scope) if !scope.lent());
                    match tracked_at.get(&address) {
                        // An older value is no node of this collection.
                        Some(&at) if at < from => {
                            if tracked[at].alive() {
                                return true;
                            }
                        }
                        Some(&at) => {
                            let alive = nodes.get(at - from).is_none_or(Option::is_some);
                            if alive {
                                targets.push(at - from);
                                if frame {
                                    frames.push(at - from);
                                }
                                return true;
                            }
                        }
                        None => {}
                    }
                    // Not watched, or its address was a watched value's
                    // that is gone. A map of fields only its owner holds
                    // stays its owner's.
                    if let Edge::Fields(map) = &edge
                        && Rc::strong_count(map) == 1
                    {
                        return false;
                    }
                    let Some(new) = edge.tracked(host) else {
                        return false;
                    };
                    let Some(live) = new.upgrade() else {
                        return false;
                    };
                    tracked_at.insert(address, tracked.len());
                    targets.push(tracked.len() - from);
                    if frame {
                        frames.push(tracked.len() - from);
                    }
                    tracked.push(new);
                    found.push(Some(live));
                    true
                });
                if read.is_none() {
                    in_use[n] = true;
                    targets.truncate(before);
                    frames.truncate(frames_before);
                }
            }
            nodes.append(&mut found);
            n += 1;
        }
        starts.push(targets.len());
        let mut internal = vec![0usize; nodes.len()];
        for &t in &targets {
            internal[t] += 1;
        }
        let mut owned = vec![false; nodes.len()];
        for f in frames {
            owned[f] = true;
        }
        let mut reached = vec![false; nodes.len()];
        let mut stack: Vec<usize> = (0..nodes.len())
            .filter(|&n| {
                nodes[n]
                    .as_ref()
                    .is_some_and(|node| in_use[n] || (!owned[n] && node.references() > internal[n]))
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
        // The host hears of every host function about to be emptied at
        // once, so that what it keeps for them is let go in one pass.
        let emptied: Vec<Rc<crate::Native>> = nodes
            .iter()
            .enumerate()
            .filter_map(|(n, node)| match node {
                Some(Live::Native(function)) if !reached[n] => Some(function.clone()),
                _ => None,
            })
            .collect();
        if !emptied.is_empty() {
            self.host.emptied(&emptied);
        }
        drop(emptied);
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

    /// How often each generation has been collected and how many values
    /// those collections freed (Python's `gc.get_stats`): the values
    /// watched since the last collection, those watched since the last
    /// full one, and every watched value.
    pub fn collections(&self) -> [(usize, usize); 3] {
        self.schedule.collections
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

    /// A generator stopped in a call whose scope the host took a reference
    /// to, then let go in a cycle: the host's scope keeps its variables.
    #[test]
    fn a_stopped_generators_scope_the_host_holds_keeps_its_variables() {
        use crate::{Native, Resume, Scope, Value};
        use std::cell::RefCell;
        use std::rc::Rc;

        let mut i = Interpreter::new(BareHost);
        let taken: Rc<RefCell<Option<Rc<Scope>>>> = Rc::default();
        let host = taken.clone();
        let body = Native::value("body", move |i, _| {
            // The call's scope, as calling a function of the program's
            // makes it.
            let scope = Scope::call(&Scope::root());
            scope.define("held", Value::Int(7));
            i.calls.push(scope);
            *host.borrow_mut() = i.current_scope();
            i.suspend(Value::None)
        });
        let generator = i.generator(body, "body").unwrap();
        let Value::Opaque(any) = &generator else {
            panic!("a generator is a host value");
        };
        let stopped = any.clone().downcast::<crate::Generator>().unwrap();
        assert!(i.resume(&stopped, Resume::Send(Value::None)).is_ok());
        drop(stopped);
        // The generator is held only by a list that holds itself.
        let ring = Rc::new(RefCell::new(vec![generator]));
        let value = Value::List(ring.clone());
        ring.borrow_mut().push(value.clone());
        i.track(&value);
        drop((value, ring));
        assert!(i.collect() > 0);
        let scope = taken.borrow().clone().unwrap();
        assert!(matches!(scope.lookup("held"), Some(Value::Int(7))));
    }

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
