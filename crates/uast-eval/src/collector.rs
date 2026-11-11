//! Collecting reference cycles among the values a program made.

use crate::live::Live;
use crate::tracked::Tracked;
use crate::{Interpreter, Scope, Value};
use std::collections::HashMap;
use std::rc::Rc;

impl Interpreter {
    /// Watches `value`, if it can hold references, for [`collect`](Self::collect).
    pub(crate) fn track(&mut self, value: &Value) {
        if let Some(tracked) = Tracked::of(value) {
            self.push_tracked(tracked);
        }
    }

    pub(crate) fn track_scope(&mut self, scope: &Rc<Scope>) {
        self.push_tracked(Tracked::Scope(Rc::downgrade(scope)));
    }

    fn push_tracked(&mut self, tracked: Tracked) {
        self.tracked.push(tracked);
        if self.tracked.len() >= self.swept_at {
            self.tracked.retain(Tracked::alive);
            self.swept_at = self.tracked.len().max(32) * 2;
        }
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
        let mut index: HashMap<usize, usize> = HashMap::new();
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
        let edges: Vec<Vec<usize>> = nodes
            .iter()
            .map(|n| {
                n.edges()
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
        self.tracked.retain(Tracked::alive);
        self.swept_at = self.tracked.len().max(32) * 2;
    }
}
