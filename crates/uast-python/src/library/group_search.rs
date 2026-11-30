//! Where a pattern's groups are in a match already found: the first way
//! the pattern matches over just that span, found by whichever of
//! regex-automata's engines needs less memory at most.

use crate::library::py_regex::Spans;
use regex_automata::nfa::thompson::backtrack::BoundedBacktracker;
use regex_automata::nfa::thompson::pikevm::{Cache, PikeVM};
use regex_automata::nfa::thompson::{NFA, State};
use regex_automata::util::captures::Captures;
use regex_automata::util::primitives::{NonMaxUsize, StateID};
use regex_automata::{Anchored, Input};
use std::cell::{OnceCell, RefCell};

/// The bytes one entry of the backtracker's stack takes: a state and a
/// place, or a group's slot and what it held.
const FRAME: usize = 2 * size_of::<usize>();

/// The search for a pattern's groups in a match.
pub(crate) struct GroupSearch {
    /// The pattern's automaton, groups and all.
    nfa: NFA,
    /// The entries the backtracker may stack once in a search: the first,
    /// and those of the states on no cycle that takes something, which a
    /// path through the automaton reaches at most once.
    once: usize,
    /// The entries it may stack at each place of the match: those of the
    /// states on a cycle that takes something, which a path reaches at
    /// most once at each place.
    each_place: usize,
    /// The PikeVM over the automaton and its tables, made when first
    /// needed and kept for the searches after.
    vm: OnceCell<(PikeVM, RefCell<Cache>)>,
}

impl GroupSearch {
    /// The search over `nfa`, which has the pattern's groups.
    pub(crate) fn new(nfa: NFA) -> GroupSearch {
        let consuming = on_cycles_taking(&nfa);
        let mut once = 1;
        let mut each_place = 0;
        for (state, &consuming) in nfa.states().iter().zip(&consuming) {
            // What the backtracker stacks when it reaches the state: the
            // ways on it has not taken yet, or a group's place to restore.
            let stacked = match state {
                State::Union { alternates } => alternates.len().saturating_sub(1),
                State::BinaryUnion { .. } | State::Capture { .. } => 1,
                _ => 0,
            };
            match consuming {
                true => each_place += stacked,
                false => once += stacked,
            }
        }
        GroupSearch {
            nfa,
            once,
            each_place,
            vm: OnceCell::new(),
        }
    }

    /// Whether the bounded backtracker needs less memory at most than
    /// the PikeVM over a match with `places` places (its length and one).
    /// The backtracker marks each state at each place once, and stacks
    /// the entries of the states on the path it is on. The PikeVM keeps
    /// each group's place at each state, twice, however long the match.
    fn backtracks(&self, places: usize) -> bool {
        let states = self.nfa.states().len();
        let slots = self.nfa.group_info().slot_len();
        let marks = states.saturating_mul(places).div_ceil(8);
        let stacked = self
            .each_place
            .saturating_mul(places)
            .saturating_add(self.once);
        let backtracking = marks.saturating_add(stacked.saturating_mul(FRAME));
        let tables = states.saturating_mul(
            slots
                .saturating_mul(2 * size_of::<Option<NonMaxUsize>>())
                .saturating_add(4 * FRAME),
        );
        backtracking <= tables
    }

    /// The groups of the first way the pattern matches from byte `start`
    /// of `haystack` to byte `end` exactly. The assertions still see all
    /// the text.
    pub(crate) fn spans(&self, haystack: &str, start: usize, end: usize) -> Result<Spans, String> {
        let input = Input::new(haystack)
            .span(start..end)
            .anchored(Anchored::Yes);
        let mut caps = Captures::all(self.nfa.group_info().clone());
        let places = end.saturating_sub(start).saturating_add(1);
        if self.backtracks(places) {
            let marks = places
                .checked_mul(self.nfa.states().len())
                .map_or(usize::MAX, |bits| bits.div_ceil(8));
            let backtracker = BoundedBacktracker::builder()
                .configure(BoundedBacktracker::config().visited_capacity(marks))
                .build_from_nfa(self.nfa.clone())
                .map_err(|e| e.to_string())?;
            backtracker
                .try_search(&mut backtracker.create_cache(), &input, &mut caps)
                .map_err(|e| e.to_string())?;
        } else {
            let (vm, cache) = match self.vm.get() {
                Some(made) => made,
                None => {
                    let vm = PikeVM::new_from_nfa(self.nfa.clone()).map_err(|e| e.to_string())?;
                    let cache = RefCell::new(vm.create_cache());
                    self.vm.get_or_init(|| (vm, cache))
                }
            };
            vm.search(&mut cache.borrow_mut(), &input, &mut caps);
        }
        if !caps.is_match() {
            return Err("a match was searched again and not found".to_string());
        }
        Ok((0..caps.group_len())
            .map(|n| caps.get_group(n).map(|span| (span.start, span.end)))
            .collect())
    }
}

/// Which of `nfa`'s states are on a cycle that takes something. A path
/// through the automaton reaches any other state at most once. A state is
/// on such a cycle when its strongly connected component holds a
/// transition on a byte (Tarjan's algorithm, without recursion).
fn on_cycles_taking(nfa: &NFA) -> Vec<bool> {
    let states = nfa.states();
    // Each state's ways on, and whether they take a byte.
    let ways: Vec<(Vec<usize>, bool)> = states
        .iter()
        .map(|state| match state {
            State::ByteRange { trans } => (vec![trans.next.as_usize()], true),
            State::Sparse(sparse) => (
                sparse
                    .transitions
                    .iter()
                    .map(|trans| trans.next.as_usize())
                    .collect(),
                true,
            ),
            State::Dense(dense) => (
                dense
                    .transitions
                    .iter()
                    .filter(|&&next| next != StateID::ZERO)
                    .map(|next| next.as_usize())
                    .collect(),
                true,
            ),
            State::Look { next, .. } | State::Capture { next, .. } => {
                (vec![next.as_usize()], false)
            }
            State::Union { alternates } => {
                (alternates.iter().map(|alt| alt.as_usize()).collect(), false)
            }
            State::BinaryUnion { alt1, alt2 } => (vec![alt1.as_usize(), alt2.as_usize()], false),
            State::Fail | State::Match { .. } => (vec![], false),
        })
        .collect();
    let count = states.len();
    // The order each state was reached in, the least of those it reaches
    // back to, and its component once that is known.
    let mut order: Vec<Option<usize>> = vec![None; count];
    let mut low = vec![0; count];
    let mut component: Vec<Option<usize>> = vec![None; count];
    let mut open: Vec<usize> = vec![];
    let mut components = 0;
    let mut reached = 0;
    for root in 0..count {
        if order[root].is_some() {
            continue;
        }
        // The path being walked: each state and how many of its ways on
        // are done.
        let mut path = vec![(root, 0)];
        order[root] = Some(reached);
        low[root] = reached;
        reached += 1;
        open.push(root);
        while let Some(&(at, done)) = path.last() {
            if let Some(&next) = ways[at].0.get(done) {
                if let Some(last) = path.last_mut() {
                    last.1 += 1;
                }
                match (order[next], component[next]) {
                    (None, _) => {
                        order[next] = Some(reached);
                        low[next] = reached;
                        reached += 1;
                        open.push(next);
                        path.push((next, 0));
                    }
                    (Some(found), None) => low[at] = low[at].min(found),
                    (Some(_), Some(_)) => {}
                }
                continue;
            }
            path.pop();
            if let Some(&(from, _)) = path.last() {
                low[from] = low[from].min(low[at]);
            }
            if order[at] == Some(low[at]) {
                while let Some(member) = open.pop() {
                    component[member] = Some(components);
                    if member == at {
                        break;
                    }
                }
                components += 1;
            }
        }
    }
    let mut taking = vec![false; components];
    for (from, (next, bytes)) in ways.iter().enumerate() {
        for &to in next {
            if *bytes
                && component[from] == component[to]
                && let Some(c) = component[from]
            {
                taking[c] = true;
            }
        }
    }
    component
        .iter()
        .map(|c| c.is_some_and(|c| taking[c]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex_automata::nfa::thompson::WhichCaptures;

    fn search(pattern: &str) -> GroupSearch {
        let nfa = NFA::compiler()
            .configure(NFA::config().which_captures(WhichCaptures::All))
            .build(pattern)
            .expect("the pattern compiles");
        GroupSearch::new(nfa)
    }

    #[test]
    fn only_states_on_cycles_that_take_something_are_counted_at_each_place() {
        // Each group is passed once, whatever the match's length.
        let single = search(&format!("{}b+", "(a)".repeat(100)));
        assert!(single.once >= 200);
        assert!(single.each_place <= 2, "{}", single.each_place);
        // A group in a repeat may be passed at every place.
        let repeated = search(&format!("(?:{})+", "(a)".repeat(100)));
        assert!(repeated.each_place >= 200, "{}", repeated.each_place);
    }

    #[test]
    fn groups_passed_once_are_found_by_the_backtracker_over_a_long_match() {
        let groups = 2500;
        let search = search(&format!("{}b+", "(a)".repeat(groups)));
        let haystack = format!("{}{}", "a".repeat(groups), "b".repeat(3500));
        assert!(search.backtracks(haystack.len() + 1));
        let spans = search
            .spans(&haystack, 0, haystack.len())
            .expect("the match is found again");
        assert_eq!(spans[0], Some((0, haystack.len())));
        assert_eq!(spans[1], Some((0, 1)));
        assert_eq!(spans[groups], Some((groups - 1, groups)));
    }

    #[test]
    fn groups_repeated_over_a_long_match_are_found_by_the_pikevm() {
        let search = search(&format!("(?:{}x)+", "(a?)".repeat(50)));
        let haystack = "x".repeat(3000);
        assert!(!search.backtracks(haystack.len() + 1));
        let spans = search
            .spans(&haystack, 0, haystack.len())
            .expect("the match is found again");
        assert_eq!(spans[0], Some((0, 3000)));
        assert_eq!(spans[1], Some((2999, 2999)));
        assert_eq!(spans[50], Some((2999, 2999)));
    }
}
