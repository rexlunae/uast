//! The search after an empty match for a pattern the engine hands whole
//! to regex-automata: the first way it matches at a place that takes
//! something there, found without going back into the pattern.

use crate::library::group_search::GroupSearch;
use crate::library::py_regex::Spans;
use regex_automata::nfa::thompson::pikevm::{Cache, PikeVM};
use regex_automata::nfa::thompson::{Builder, NFA, State, Transition, WhichCaptures};
use regex_automata::util::primitives::StateID;
use regex_automata::{Anchored, Input};
use std::cell::RefCell;

/// A pattern's ways of matching at a place, ordered as Python orders
/// them, kept only where they take something. The automaton is the
/// pattern's own with each state twice, before and after anything is
/// taken, and the match only after: it runs as far as the pattern's own
/// search does, over any length of text.
pub(crate) struct Taking {
    /// The automaton without the pattern's groups, which finds where the
    /// match ends keeping two places for each state.
    ends: PikeVM,
    cache: RefCell<Cache>,
    /// The search for the groups in that match, over the automaton with
    /// them, when the pattern has any.
    groups: Option<GroupSearch>,
}

impl Taking {
    /// The search for `cooked`, a pattern in regex-automata's syntax.
    pub(crate) fn new(cooked: &str) -> Result<Taking, String> {
        let compiled = |which: WhichCaptures| {
            NFA::compiler()
                .configure(NFA::config().which_captures(which))
                .build(cooked)
                .map_err(|e| e.to_string())
        };
        let ends = PikeVM::new_from_nfa(doubled(&compiled(WhichCaptures::Implicit)?)?)
            .map_err(|e| e.to_string())?;
        let cache = RefCell::new(ends.create_cache());
        let all = compiled(WhichCaptures::All)?;
        let groups = match all.group_info().all_group_len() > 1 {
            true => Some(GroupSearch::new(doubled(&all)?)),
            false => None,
        };
        Ok(Taking {
            ends,
            cache,
            groups,
        })
    }

    /// The first way the pattern matches at byte `pos` of `haystack`
    /// that takes something there.
    pub(crate) fn at(&self, haystack: &str, pos: usize) -> Result<Option<Spans>, String> {
        let input = Input::new(haystack)
            .span(pos..haystack.len())
            .anchored(Anchored::Yes);
        let Some(found) = self.ends.find(&mut self.cache.borrow_mut(), input) else {
            return Ok(None);
        };
        // The first way that takes something is the first of those that
        // end where it ends: searched for in that match alone, groups and
        // all.
        match &self.groups {
            Some(groups) => groups.spans(haystack, pos, found.end()).map(Some),
            None => Ok(Some(vec![Some((found.start(), found.end()))])),
        }
    }
}

/// `nfa` matching only where it took something: each state twice, at
/// `2 * id` before anything is taken and at `2 * id + 1` after, a byte
/// leading to the second, and the match only there. Its states keep their
/// order, so its ways of matching keep theirs.
fn doubled(nfa: &NFA) -> Result<NFA, String> {
    let at = |sid: StateID, taken: bool| {
        StateID::new(2 * sid.as_usize() + usize::from(taken)).map_err(|e| e.to_string())
    };
    let moved = |trans: &Transition| -> Result<Transition, String> {
        Ok(Transition {
            next: at(trans.next, true)?,
            ..*trans
        })
    };
    let mut builder = Builder::new();
    builder.set_utf8(nfa.is_utf8());
    builder.set_look_matcher(nfa.look_matcher().clone());
    builder.start_pattern().map_err(|e| e.to_string())?;
    for (n, state) in nfa.states().iter().enumerate() {
        for taken in [false, true] {
            let added = match state {
                State::ByteRange { trans } => builder.add_range(moved(trans)?),
                State::Sparse(sparse) => {
                    let transitions = sparse
                        .transitions
                        .iter()
                        .map(moved)
                        .collect::<Result<_, _>>()?;
                    builder.add_sparse(transitions)
                }
                State::Dense(dense) => {
                    let mut transitions: Vec<Transition> = Vec::new();
                    for (byte, &next) in (0..=u8::MAX).zip(dense.transitions.iter()) {
                        if next == StateID::ZERO {
                            continue;
                        }
                        match transitions.last_mut() {
                            Some(last) if last.next == next && last.end + 1 == byte => {
                                last.end = byte;
                            }
                            _ => transitions.push(Transition {
                                start: byte,
                                end: byte,
                                next,
                            }),
                        }
                    }
                    let transitions = transitions.iter().map(moved).collect::<Result<_, _>>()?;
                    builder.add_sparse(transitions)
                }
                State::Look { look, next } => builder.add_look(at(*next, taken)?, *look),
                State::Union { alternates } => {
                    let alternates = alternates
                        .iter()
                        .map(|&alt| at(alt, taken))
                        .collect::<Result<_, _>>()?;
                    builder.add_union(alternates)
                }
                State::BinaryUnion { alt1, alt2 } => {
                    builder.add_union(vec![at(*alt1, taken)?, at(*alt2, taken)?])
                }
                State::Capture {
                    next,
                    pattern_id,
                    group_index,
                    slot,
                } => {
                    let next = at(*next, taken)?;
                    let opens = nfa
                        .group_info()
                        .slots(*pattern_id, group_index.as_usize())
                        .is_some_and(|(start, _)| start == slot.as_usize());
                    if opens {
                        builder.add_capture_start(next, group_index.as_u32(), None)
                    } else {
                        builder.add_capture_end(next, group_index.as_u32())
                    }
                }
                State::Match { .. } if taken => builder.add_match(),
                State::Match { .. } | State::Fail => builder.add_fail(),
            }
            .map_err(|e| e.to_string())?;
            if added != at(StateID::new(n).map_err(|e| e.to_string())?, taken)? {
                return Err("the automaton's states were not numbered in order".to_string());
            }
        }
    }
    let start = at(nfa.start_anchored(), false)?;
    builder.finish_pattern(start).map_err(|e| e.to_string())?;
    builder.build(start, start).map_err(|e| e.to_string())
}
